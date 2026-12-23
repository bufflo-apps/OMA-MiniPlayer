//! OMA-MiniPlayer backend: the small player split out of BuffloALL
//! v11's MP3 (mini) module. One list only — the 재생목록, which is also
//! the Queue (same tracks, same order). No saved 플레이리스트, no
//! library/explorer (that is OMA-MP3's job), no folder watching.
//! - Folders/files are added and scanned ONLY when the user presses a
//!   button, drops files, or opens files with the app. Startup restores
//!   the 재생목록 selection only: no auto-scan, no auto-play.
//! - Playback: mpv first (IPC socket for pause/seek/volume/position),
//!   ffplay second (SIGSTOP/SIGCONT pause, restart for seek/volume).
//!   Neither found -> the UI shows install guidance, nothing crashes.
//! - State lives in ~/.local/share/omaminiplayer/state.json.
//!   No account, no token, no network.

use omaminiplayer_core::*;
use serde_json::{json, Value};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

/// AppImage runtime variables that must not leak into the mpv/ffplay
/// child (same fix as BuffloALL's mini player): a child inheriting the
/// mount's LD_LIBRARY_PATH/WEBKIT paths can fail to start.
const CHILD_ENV_REMOVE: &[&str] = &[
    "APPDIR",
    "APPIMAGE",
    "ARGV0",
    "OWD",
    "LD_PRELOAD",
    "WEBKIT_EXEC_PATH",
    "GTK_PATH",
    "GTK_EXE_PREFIX",
    "GDK_PIXBUF_MODULEDIR",
    "GDK_PIXBUF_MODULE_FILE",
    "GIO_MODULE_DIR",
    "GSETTINGS_SCHEMA_DIR",
    "GST_PLUGIN_PATH",
    "GST_PLUGIN_SYSTEM_PATH",
];

fn clean_child_env(cmd: &mut Command) {
    for key in CHILD_ENV_REMOVE {
        cmd.env_remove(key);
    }
    // Drop /tmp/.mount_* entries from colon lists, keep the rest.
    for key in ["LD_LIBRARY_PATH", "PATH", "XDG_DATA_DIRS"] {
        if let Ok(value) = std::env::var(key) {
            let kept: Vec<&str> = value
                .split(':')
                .filter(|e| !e.is_empty() && !e.starts_with("/tmp/.mount_"))
                .collect();
            if kept.is_empty() {
                if key == "PATH" {
                    cmd.env(key, "/usr/local/bin:/usr/bin:/bin");
                } else {
                    cmd.env_remove(key);
                }
            } else {
                cmd.env(key, kept.join(":"));
            }
        }
    }
}

struct Player {
    kind: PlayerKind,
    child: Option<Child>,
    socket: String,
    paused: bool,
    /// ffplay position bookkeeping (mpv reports its own position).
    started: Option<Instant>,
    start_offset: f64,
    paused_total: Duration,
    pause_began: Option<Instant>,
    stopped_by_user: bool,
    last_error: String,
}

impl Player {
    fn new(kind: PlayerKind) -> Self {
        Player {
            kind,
            child: None,
            socket: String::new(),
            paused: false,
            started: None,
            start_offset: 0.0,
            paused_total: Duration::ZERO,
            pause_began: None,
            stopped_by_user: false,
            last_error: String::new(),
        }
    }
    fn ffplay_position(&self) -> f64 {
        match self.started {
            None => self.start_offset,
            Some(t) => {
                let mut elapsed = t.elapsed();
                elapsed = elapsed.saturating_sub(self.paused_total);
                if let Some(p) = self.pause_began {
                    elapsed = elapsed.saturating_sub(p.elapsed());
                }
                self.start_offset + elapsed.as_secs_f64()
            }
        }
    }
}

struct Inner {
    state: MiniState,
    player: Player,
    pending_files: Vec<String>,
}

struct AppState(Mutex<Inner>);

fn state_path() -> PathBuf {
    let base = std::env::var("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
            PathBuf::from(home).join(".local/share")
        });
    base.join("omaminiplayer").join("state.json")
}

fn load_state() -> MiniState {
    if let Ok(text) = std::fs::read_to_string(state_path()) {
        if let Ok(mut state) = serde_json::from_str::<MiniState>(&text) {
            // Selection must stay inside the restored 재생목록.
            if let Some(i) = state.current {
                if i >= state.queue.len() {
                    state.current = None;
                }
            }
            return state;
        }
    }
    MiniState::default()
}

fn save_state(state: &MiniState) {
    let path = state_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(text) = serde_json::to_string_pretty(state) {
        let _ = std::fs::write(&path, text);
    }
}

fn which(prog: &str) -> bool {
    if let Ok(paths) = std::env::var("PATH") {
        for dir in paths.split(':') {
            if Path::new(dir).join(prog).is_file() {
                return true;
            }
        }
    }
    false
}

fn is_arch() -> bool {
    Path::new("/etc/arch-release").exists() || (which("pacman") && !which("apt"))
}

fn expand_tilde(path: &str) -> String {
    let p = path.trim();
    if p == "~" {
        std::env::var("HOME").unwrap_or_else(|_| p.to_string())
    } else if let Some(rest) = p.strip_prefix("~/") {
        let home = std::env::var("HOME").unwrap_or_default();
        format!("{}/{}", home.trim_end_matches('/'), rest)
    } else {
        p.to_string()
    }
}

fn seed_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos() as u64)
        .unwrap_or(1)
}

// ------------------------------------------------------------ mpv IPC

fn mpv_send(socket: &str, command: Vec<Value>) {
    if socket.is_empty() {
        return;
    }
    if let Ok(mut stream) = UnixStream::connect(socket) {
        let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
        let _ = writeln!(stream, "{}", mpv_command(&command, 1));
    }
}

/// Query several mpv properties in one connection.
/// Returns request_id -> data for the replies that arrived in time.
fn mpv_query(socket: &str, props: &[&str]) -> std::collections::HashMap<u64, Value> {
    let mut out = std::collections::HashMap::new();
    if socket.is_empty() {
        return out;
    }
    let stream = match UnixStream::connect(socket) {
        Ok(s) => s,
        Err(_) => return out,
    };
    let _ = stream.set_read_timeout(Some(Duration::from_millis(400)));
    let _ = stream.set_write_timeout(Some(Duration::from_millis(300)));
    let mut writer = match stream.try_clone() {
        Ok(w) => w,
        Err(_) => return out,
    };
    for (i, prop) in props.iter().enumerate() {
        let line = mpv_command(&[json!("get_property"), json!(prop)], (i + 1) as u64);
        if writeln!(writer, "{}", line).is_err() {
            return out;
        }
    }
    let reader = BufReader::new(stream);
    for line in reader.lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if let Some((Some(rid), data)) = parse_mpv_line(&line) {
            out.insert(rid, data);
            if out.len() >= props.len() {
                break;
            }
        }
    }
    out
}

// ------------------------------------------------------------ playback

fn stop_child(player: &mut Player) {
    if let Some(mut child) = player.child.take() {
        // ffplay paused with SIGSTOP must be continued before kill,
        // otherwise the kill stays pending.
        if player.kind == PlayerKind::Ffplay && player.paused {
            let _ = Command::new("kill")
                .args(["-CONT", &child.id().to_string()])
                .status();
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    if !player.socket.is_empty() {
        let _ = std::fs::remove_file(&player.socket);
        player.socket.clear();
    }
    player.paused = false;
    player.pause_began = None;
    player.started = None;
}

/// Start 재생목록[index] from `start_secs`. Caller holds the state lock.
fn start_track(inner: &mut Inner, index: usize, start_secs: f64) -> Result<(), String> {
    let volume = inner.state.settings.volume;
    let file = inner
        .state
        .queue
        .get(index)
        .map(|t| t.path.clone())
        .ok_or_else(|| "play list is empty".to_string())?;
    if inner.player.kind == PlayerKind::None {
        return Err("no-player".to_string());
    }
    stop_child(&mut inner.player);
    inner.state.current = Some(index);
    inner.player.stopped_by_user = false;
    inner.player.last_error.clear();
    inner.player.start_offset = start_secs;
    inner.player.paused_total = Duration::ZERO;
    inner.player.pause_began = None;
    inner.player.paused = false;

    let mut cmd = match inner.player.kind {
        PlayerKind::Mpv => {
            let socket = format!(
                "/tmp/omaminiplayer-mpv-{}-{}.sock",
                std::process::id(),
                index
            );
            let _ = std::fs::remove_file(&socket);
            inner.player.socket = socket.clone();
            let mut c = Command::new("mpv");
            c.args(mpv_args(&socket, volume, start_secs, &file));
            c
        }
        PlayerKind::Ffplay => {
            let mut c = Command::new("ffplay");
            c.args(ffplay_args(volume, start_secs, &file));
            c
        }
        PlayerKind::None => unreachable!(),
    };
    clean_child_env(&mut cmd);
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    match cmd.spawn() {
        Ok(child) => {
            inner.player.child = Some(child);
            inner.player.started = Some(Instant::now());
            save_state(&inner.state);
            Ok(())
        }
        Err(e) => {
            inner.player.last_error = format!("failed to start player: {}", e);
            Err(inner.player.last_error.clone())
        }
    }
}

fn current_position(inner: &Inner) -> f64 {
    if inner.player.child.is_none() {
        return 0.0;
    }
    if inner.player.kind == PlayerKind::Mpv {
        let q = mpv_query(&inner.player.socket, &["time-pos"]);
        q.get(&1).and_then(|v| v.as_f64()).unwrap_or(0.0)
    } else {
        inner.player.ffplay_position()
    }
}

fn status_value(inner: &mut Inner) -> Value {
    // Auto-advance: if the player process ended on its own (EOF), move
    // to the next 재생목록/Queue item. A fast non-zero exit is an error
    // (missing/corrupt file): stop instead of skipping the whole list.
    let mut ended = false;
    let mut fast_error = false;
    if let Some(child) = inner.player.child.as_mut() {
        if let Ok(Some(status)) = child.try_wait() {
            ended = true;
            let ran = inner
                .player
                .started
                .map(|t| t.elapsed().as_secs_f64())
                .unwrap_or(0.0);
            if !status.success() && ran < 2.0 && !inner.player.stopped_by_user {
                fast_error = true;
            }
        }
    }
    if ended {
        inner.player.child = None;
        inner.player.started = None;
        if fast_error {
            inner.player.last_error =
                "player could not play this file (missing or unsupported)".to_string();
            inner.player.stopped_by_user = true;
        } else if !inner.player.stopped_by_user {
            let current = inner.state.current.unwrap_or(0);
            let next = next_index(
                current,
                inner.state.queue.len(),
                inner.state.settings.shuffle,
                seed_now(),
            );
            if let Some(n) = next {
                let _ = start_track(inner, n, 0.0);
            }
        }
    }

    let player = &inner.player;
    let playing = player.child.is_some();
    let (position, duration, paused) = if playing && player.kind == PlayerKind::Mpv {
        let q = mpv_query(&player.socket, &["time-pos", "duration", "pause"]);
        let pos = q.get(&1).and_then(|v| v.as_f64()).unwrap_or(0.0);
        let dur = q.get(&2).and_then(|v| v.as_f64());
        let paused = q.get(&3).and_then(|v| v.as_bool()).unwrap_or(player.paused);
        (pos, dur, paused)
    } else if playing {
        // ffplay reports no duration here; position is bookkeeping.
        (player.ffplay_position(), None, player.paused)
    } else {
        (0.0, None, false)
    };
    json!({
        "kind": player.kind,
        "playing": playing,
        "paused": paused,
        "position": position,
        "duration": duration,
        "current": inner.state.current,
        "queue_len": inner.state.queue.len(),
        "error": player.last_error,
    })
}

// ------------------------------------------------------------ commands

#[tauri::command]
fn get_state(state: State<AppState>) -> Value {
    let inner = state.0.lock().unwrap();
    json!({
        "settings": inner.state.settings,
        "folders": inner.state.folders,
        "queue": inner.state.queue,
        "current": inner.state.current,
        "kind": inner.player.kind,
        "arch": is_arch(),
        "pending_files": inner.pending_files,
    })
}

#[tauri::command]
fn save_settings(state: State<AppState>, settings: Settings) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    inner.state.settings = Settings {
        volume: clamp_volume(settings.volume),
        ..settings
    };
    save_state(&inner.state);
    Ok(())
}

/// Scan the given paths (files and/or folders) off the UI thread, then
/// append new tracks to the 재생목록/Queue. Manual only — called from
/// Add files / Add folder / drag & drop / Open-With, never on a timer.
/// `remember_folders` stores folder paths for the manual Rescan button.
/// `play_first` plays the first newly added track (Open files intent).
#[tauri::command]
async fn add_paths(
    app: AppHandle,
    state: State<'_, AppState>,
    paths: Vec<String>,
    remember_folders: bool,
    play_first: bool,
) -> Result<Value, String> {
    let app_scan = app.clone();
    let (tracks, truncated, folders) = tauri::async_runtime::spawn_blocking(move || {
        let mut tracks: Vec<Track> = Vec::new();
        let mut truncated = 0usize;
        let mut folders: Vec<String> = Vec::new();
        for raw in &paths {
            let path = PathBuf::from(expand_tilde(raw));
            if path.is_dir() {
                folders.push(path.to_string_lossy().to_string());
                let app_progress = app_scan.clone();
                let current = path.to_string_lossy().to_string();
                let result = scan_folder(&path, |found| {
                    let _ = app_progress.emit(
                        "scan-progress",
                        json!({ "found": found, "current": current }),
                    );
                });
                truncated += result.truncated;
                tracks.extend(result.tracks);
            } else if path.is_file() && is_audio_file(&path) {
                tracks.push(track_of(&path));
            }
        }
        (tracks, truncated, folders)
    })
    .await
    .map_err(|e| e.to_string())?;

    let mut inner = state.0.lock().unwrap();
    let first_new_path = tracks
        .iter()
        .find(|t| !inner.state.queue.iter().any(|q| q.path == t.path))
        .map(|t| t.path.clone());
    let report = add_tracks(&mut inner.state.queue, tracks);
    if remember_folders {
        for folder in folders {
            if !inner.state.folders.contains(&folder) {
                inner.state.folders.push(folder);
            }
        }
    }
    let first_index = first_new_path
        .as_ref()
        .and_then(|p| inner.state.queue.iter().position(|t| &t.path == p));
    if inner.state.current.is_none() && !inner.state.queue.is_empty() {
        inner.state.current = Some(first_index.unwrap_or(0));
    }
    save_state(&inner.state);
    let mut play_error = String::new();
    if play_first {
        if let Some(index) = first_index {
            if let Err(e) = start_track(&mut inner, index, 0.0) {
                play_error = e;
            }
        }
    }
    Ok(json!({
        "added": report.added,
        "duplicates": report.duplicates,
        "truncated": truncated,
        "first_index": first_index,
        "queue_len": inner.state.queue.len(),
        "play_error": play_error,
    }))
}

/// Manual rescan of the remembered folders (button only, never timed).
/// New files are appended; existing 재생목록 order is untouched and
/// nothing is removed or played automatically.
#[tauri::command]
async fn rescan_folders(app: AppHandle, state: State<'_, AppState>) -> Result<Value, String> {
    let folders = {
        let inner = state.0.lock().unwrap();
        inner.state.folders.clone()
    };
    if folders.is_empty() {
        return Ok(json!({ "added": 0, "duplicates": 0, "truncated": 0, "folders": 0 }));
    }
    let count = folders.len();
    let result = add_paths(app, state, folders, false, false).await?;
    let mut result = result;
    result["folders"] = json!(count);
    Ok(result)
}

#[tauri::command]
fn remove_folder(state: State<AppState>, path: String) -> Result<(), String> {
    let mut inner = state.0.lock().unwrap();
    inner.state.folders.retain(|f| f != &path);
    save_state(&inner.state);
    Ok(())
}

/// Remove tracks from the 재생목록 only — files are never deleted.
#[tauri::command]
fn remove_tracks_cmd(state: State<AppState>, paths: Vec<String>) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    let playing_path = if inner.player.child.is_some() {
        inner
            .state
            .current
            .and_then(|i| inner.state.queue.get(i))
            .map(|t| t.path.clone())
    } else {
        None
    };
    // Split the two fields first: borrowing inner.state.queue and
    // inner.state.current in one call is a double mutable borrow (E0499).
    let MiniState { queue, current, .. } = &mut inner.state;
    let removed = remove_tracks(queue, current, &paths);
    if let Some(p) = playing_path {
        if paths.contains(&p) {
            inner.player.stopped_by_user = true;
            stop_child(&mut inner.player);
        }
    }
    save_state(&inner.state);
    Ok(json!({ "removed": removed, "queue_len": inner.state.queue.len() }))
}

#[tauri::command]
fn clear_queue(state: State<AppState>) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    let removed = inner.state.queue.len();
    inner.player.stopped_by_user = true;
    stop_child(&mut inner.player);
    inner.state.queue.clear();
    inner.state.current = None;
    save_state(&inner.state);
    Ok(json!({ "removed": removed, "queue_len": 0 }))
}

#[tauri::command]
fn play_index(state: State<AppState>, index: usize) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    start_track(&mut inner, index, 0.0)?;
    Ok(status_value(&mut inner))
}

#[tauri::command]
fn player_toggle(state: State<AppState>) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    if inner.player.child.is_none() {
        // Nothing loaded: play the selected 재생목록 track (or the first).
        let index = inner.state.current.unwrap_or(0);
        if inner.state.queue.is_empty() {
            return Err("play list is empty".to_string());
        }
        start_track(&mut inner, index, 0.0)?;
        return Ok(status_value(&mut inner));
    }
    match inner.player.kind {
        PlayerKind::Mpv => {
            let socket = inner.player.socket.clone();
            mpv_send(&socket, vec![json!("cycle"), json!("pause")]);
            inner.player.paused = !inner.player.paused;
        }
        PlayerKind::Ffplay => {
            if let Some(child) = inner.player.child.as_ref() {
                let pid = child.id().to_string();
                if inner.player.paused {
                    let _ = Command::new("kill").args(["-CONT", &pid]).status();
                    if let Some(began) = inner.player.pause_began.take() {
                        inner.player.paused_total += began.elapsed();
                    }
                    inner.player.paused = false;
                } else {
                    let _ = Command::new("kill").args(["-STOP", &pid]).status();
                    inner.player.pause_began = Some(Instant::now());
                    inner.player.paused = true;
                }
            }
        }
        PlayerKind::None => return Err("no-player".to_string()),
    }
    Ok(status_value(&mut inner))
}

#[tauri::command]
fn player_stop(state: State<AppState>) -> Value {
    let mut inner = state.0.lock().unwrap();
    inner.player.stopped_by_user = true;
    stop_child(&mut inner.player);
    status_value(&mut inner)
}

#[tauri::command]
fn player_next(state: State<AppState>) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    let current = inner.state.current.unwrap_or(0);
    match next_index(
        current,
        inner.state.queue.len(),
        inner.state.settings.shuffle,
        seed_now(),
    ) {
        Some(n) => {
            start_track(&mut inner, n, 0.0)?;
            Ok(status_value(&mut inner))
        }
        None => {
            inner.player.stopped_by_user = true;
            stop_child(&mut inner.player);
            Ok(status_value(&mut inner))
        }
    }
}

#[tauri::command]
fn player_prev(state: State<AppState>) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    let current = inner.state.current.unwrap_or(0);
    // More than 5s in: restart the current track. Otherwise go back.
    let target = if inner.player.child.is_some() && current_position(&inner) > 5.0 {
        Some(current)
    } else {
        prev_index(current, inner.state.queue.len())
    };
    match target {
        Some(n) => {
            start_track(&mut inner, n, 0.0)?;
            Ok(status_value(&mut inner))
        }
        None => Err("play list is empty".to_string()),
    }
}

#[tauri::command]
fn player_seek(state: State<AppState>, secs: f64) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    if inner.player.child.is_none() {
        return Ok(status_value(&mut inner));
    }
    let secs = secs.max(0.0);
    match inner.player.kind {
        PlayerKind::Mpv => {
            let socket = inner.player.socket.clone();
            mpv_send(&socket, vec![json!("seek"), json!(secs), json!("absolute")]);
        }
        PlayerKind::Ffplay => {
            // ffplay has no seek IPC: restart the same track at secs.
            let index = inner.state.current.unwrap_or(0);
            let was_paused = inner.player.paused;
            start_track(&mut inner, index, secs)?;
            if was_paused {
                if let Some(child) = inner.player.child.as_ref() {
                    let _ = Command::new("kill")
                        .args(["-STOP", &child.id().to_string()])
                        .status();
                }
                inner.player.paused = true;
                inner.player.pause_began = Some(Instant::now());
            }
        }
        PlayerKind::None => return Err("no-player".to_string()),
    }
    Ok(status_value(&mut inner))
}

#[tauri::command]
fn player_volume(state: State<AppState>, volume: u32) -> Result<Value, String> {
    let mut inner = state.0.lock().unwrap();
    inner.state.settings.volume = clamp_volume(volume);
    save_state(&inner.state);
    if inner.player.child.is_some() {
        match inner.player.kind {
            PlayerKind::Mpv => {
                let socket = inner.player.socket.clone();
                mpv_send(
                    &socket,
                    vec![json!("set_property"), json!("volume"), json!(volume)],
                );
            }
            PlayerKind::Ffplay => {
                // ffplay volume is a start option: restart at position.
                let pos = inner.player.ffplay_position();
                let index = inner.state.current.unwrap_or(0);
                let was_paused = inner.player.paused;
                start_track(&mut inner, index, pos)?;
                if was_paused {
                    if let Some(child) = inner.player.child.as_ref() {
                        let _ = Command::new("kill")
                            .args(["-STOP", &child.id().to_string()])
                            .status();
                    }
                    inner.player.paused = true;
                    inner.player.pause_began = Some(Instant::now());
                }
            }
            PlayerKind::None => {}
        }
    }
    Ok(status_value(&mut inner))
}

#[tauri::command]
fn player_status(state: State<AppState>) -> Value {
    let mut inner = state.0.lock().unwrap();
    status_value(&mut inner)
}

// ------------------------------------------------------------ pickers

fn run_cmd(argv: &[String]) -> Result<String, String> {
    if argv.is_empty() {
        return Err("empty command".into());
    }
    match Command::new(&argv[0]).args(&argv[1..]).output() {
        Ok(out) if out.status.success() => Ok(String::from_utf8_lossy(&out.stdout).to_string()),
        Ok(out) => {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
            Err(if err.is_empty() {
                format!("{} exited with {}", argv[0], out.status)
            } else {
                format!("{}: {}", argv[0], err)
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            Err(format!("{} is not installed", argv[0]))
        }
        Err(e) => Err(format!("{}: {}", argv[0], e)),
    }
}

fn picker_missing_error() -> String {
    format!(
        "No file picker found (kdialog/zenity). Install one: {}",
        if is_arch() {
            "sudo pacman -S kdialog"
        } else {
            "sudo apt install kdialog"
        }
    )
}

fn home_dir() -> String {
    std::env::var("HOME").unwrap_or_else(|_| ".".into())
}

/// Multi audio-file picker. Empty = cancelled.
#[tauri::command]
async fn pick_files_cmd() -> Result<Vec<String>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let filter = "*.mp3 *.flac *.ogg *.oga *.m4a *.aac *.wav *.opus|Audio files";
        if which("kdialog") {
            let argv = vec![
                "kdialog".to_string(),
                "--getopenfilename".to_string(),
                home_dir(),
                filter.to_string(),
                "--multiple".to_string(),
                "--separate-output".to_string(),
            ];
            return match run_cmd(&argv) {
                Ok(out) => Ok(out
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()),
                Err(_) => Ok(Vec::new()),
            };
        }
        if which("zenity") {
            let argv = vec![
                "zenity".to_string(),
                "--file-selection".to_string(),
                format!("--filename={}/", home_dir()),
                "--multiple".to_string(),
                "--separator=\n".to_string(),
            ];
            return match run_cmd(&argv) {
                Ok(out) => Ok(out
                    .lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()),
                Err(_) => Ok(Vec::new()),
            };
        }
        Err(picker_missing_error())
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Empty string = cancelled.
#[tauri::command]
async fn pick_folder_cmd() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if which("kdialog") {
            return match run_cmd(&[
                "kdialog".into(),
                "--getexistingdirectory".into(),
                home_dir(),
            ]) {
                Ok(out) => Ok(out.trim().to_string()),
                Err(_) => Ok(String::new()),
            };
        }
        if which("zenity") {
            return match run_cmd(&[
                "zenity".into(),
                "--file-selection".into(),
                "--directory".into(),
                format!("--filename={}/", home_dir()),
            ]) {
                Ok(out) => Ok(out.trim().to_string()),
                Err(_) => Ok(String::new()),
            };
        }
        Err(picker_missing_error())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    app.exit(0);
}

pub fn run() {
    let state = load_state();
    // Files from the command line (file manager "Open With"): added to
    // the 재생목록 and the first one plays, once, at startup. Without
    // arguments nothing is scanned and nothing plays.
    let pending_files: Vec<String> = std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-'))
        .filter(|a| Path::new(a).is_file())
        .collect();
    let kind = choose_player(which("mpv"), which("ffplay"));

    tauri::Builder::default()
        .manage(AppState(Mutex::new(Inner {
            state,
            player: Player::new(kind),
            pending_files,
        })))
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { .. } = event {
                let state = window.state::<AppState>();
                let mut inner = state.0.lock().unwrap();
                inner.player.stopped_by_user = true;
                stop_child(&mut inner.player);
                save_state(&inner.state);
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            save_settings,
            add_paths,
            rescan_folders,
            remove_folder,
            remove_tracks_cmd,
            clear_queue,
            play_index,
            player_toggle,
            player_stop,
            player_next,
            player_prev,
            player_seek,
            player_volume,
            player_status,
            pick_files_cmd,
            pick_folder_cmd,
            quit_app
        ])
        .run(tauri::generate_context!())
        .expect("error while running OMA-MiniPlayer");
}
