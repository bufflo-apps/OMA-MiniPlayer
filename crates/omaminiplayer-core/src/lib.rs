//! OMA-MiniPlayer core: the small player split out of BuffloALL v11's
//! MP3 (mini) module. Deliberately NOT a second OMA-MP3: there is no
//! library, no explorer and no saved 플레이리스트 (playlist names) here.
//! There is exactly one list — the 재생목록 (the tracks in play order),
//! and the Queue is that same list in the same order.
//! Folder scanning happens only when the user presses a button
//! (no auto-scan, no folder watching, no auto-play on startup).
//! Playback command building for mpv (first) / ffplay (second).
//! No GUI, no network, no account.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const VERSION: &str = "0.1.0";
pub const VERSION_LABEL: &str = "omaminiplayer-v1 · v0.1.0";

/// Audio extensions collected by a manual folder scan / file add.
pub const AUDIO_EXTS: [&str; 8] = ["mp3", "flac", "ogg", "oga", "m4a", "aac", "wav", "opus"];

/// Hard cap for one manual scan so a huge disk cannot fill memory.
/// Tracks past the cap are counted as truncated, never silently kept.
pub const SCAN_CAP: usize = 20_000;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: String,
    pub title: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub theme: String,
    pub lang: String,
    pub volume: u32,
    pub shuffle: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            theme: "caramel".to_string(),
            lang: "en".to_string(),
            volume: 80,
            shuffle: false,
        }
    }
}

/// Everything persisted to ~/.local/share/omaminiplayer/state.json.
/// `queue` is the 재생목록 itself (same tracks, same order as the Queue
/// shown in the window) — there is no separate playlist storage.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MiniState {
    #[serde(default)]
    pub settings: Settings,
    /// Folders the user added. Remembered for the manual Rescan button
    /// only; they are never scanned or watched automatically.
    #[serde(default)]
    pub folders: Vec<String>,
    #[serde(default)]
    pub queue: Vec<Track>,
    /// Index into `queue` of the last selected track, restored as a
    /// selection only — startup never plays anything by itself.
    #[serde(default)]
    pub current: Option<usize>,
}

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .map(|e| {
            let e = e.to_string_lossy().to_ascii_lowercase();
            AUDIO_EXTS.contains(&e.as_str())
        })
        .unwrap_or(false)
}

/// Display title: file name without extension.
pub fn title_from_path(path: &Path) -> String {
    path.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| path.to_string_lossy().to_string())
}

pub fn track_of(path: &Path) -> Track {
    Track {
        path: path.to_string_lossy().to_string(),
        title: title_from_path(path),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ScanResult {
    pub tracks: Vec<Track>,
    /// Audio files seen past SCAN_CAP (not collected).
    pub truncated: usize,
}

/// Recursive manual scan of one folder. `on_progress(found)` is called
/// every 100 tracks so the UI status card can show 진행 중 count.
/// Sorted by path (case-insensitive) so album folders stay in order.
/// Symlinked directories are not followed (loop safety on big disks).
pub fn scan_folder<F: FnMut(usize)>(root: &Path, mut on_progress: F) -> ScanResult {
    let mut out = ScanResult::default();
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match std::fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let ft = match entry.file_type() {
                Ok(f) => f,
                Err(_) => continue,
            };
            if ft.is_dir() {
                stack.push(path);
            } else if ft.is_file() && is_audio_file(&path) {
                if out.tracks.len() >= SCAN_CAP {
                    out.truncated += 1;
                    continue;
                }
                out.tracks.push(track_of(&path));
                if out.tracks.len() % 100 == 0 {
                    on_progress(out.tracks.len());
                }
            }
        }
    }
    out.tracks
        .sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    out
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct AddReport {
    pub added: usize,
    /// Already in the 재생목록 (same path), skipped.
    pub duplicates: usize,
}

/// Append tracks to the 재생목록/Queue, skipping paths already present.
/// Order of existing tracks never changes; new ones go to the end.
pub fn add_tracks(queue: &mut Vec<Track>, incoming: Vec<Track>) -> AddReport {
    let mut known: HashSet<String> = queue.iter().map(|t| t.path.clone()).collect();
    let mut report = AddReport::default();
    for track in incoming {
        if known.contains(&track.path) {
            report.duplicates += 1;
        } else {
            known.insert(track.path.clone());
            queue.push(track);
            report.added += 1;
        }
    }
    report
}

/// Remove tracks by path from the 재생목록. Returns how many were removed
/// and keeps `current` pointing at the same track when it survives.
pub fn remove_tracks(
    queue: &mut Vec<Track>,
    current: &mut Option<usize>,
    paths: &[String],
) -> usize {
    let drop: HashSet<&str> = paths.iter().map(|s| s.as_str()).collect();
    let current_path = current.and_then(|i| queue.get(i)).map(|t| t.path.clone());
    let before = queue.len();
    queue.retain(|t| !drop.contains(t.path.as_str()));
    *current = current_path.and_then(|p| queue.iter().position(|t| t.path == p));
    before - queue.len()
}

// ------------------------------------------------------------ queue order

/// Tiny deterministic RNG for shuffle (seeded from the clock by caller).
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed ^ 0x9E37_79B9_7F4A_7C15)
    }
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// Next index in the 재생목록/Queue. Sequential: current+1, or None at
/// the end (playback stops — no repeat-all in the mini player).
/// Shuffle: a random other index (same index only when len == 1).
pub fn next_index(current: usize, len: usize, shuffle: bool, seed: u64) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if shuffle {
        if len == 1 {
            return Some(0);
        }
        let mut rng = Rng::new(seed);
        loop {
            let pick = (rng.next_u64() % len as u64) as usize;
            if pick != current {
                return Some(pick);
            }
        }
    } else if current + 1 < len {
        Some(current + 1)
    } else {
        None
    }
}

/// Previous index: current-1, clamped at 0. None only for an empty list.
pub fn prev_index(current: usize, len: usize) -> Option<usize> {
    if len == 0 {
        None
    } else {
        Some(current.saturating_sub(1).min(len - 1))
    }
}

pub fn clamp_volume(volume: u32) -> u32 {
    volume.min(100)
}

/// Seconds -> "m:ss" (or "h:mm:ss" past an hour).
pub fn format_time(secs: f64) -> String {
    if !secs.is_finite() || secs < 0.0 {
        return "0:00".to_string();
    }
    let total = secs as u64;
    let (h, m, s) = (total / 3600, (total % 3600) / 60, total % 60);
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, s)
    } else {
        format!("{}:{:02}", m, s)
    }
}

// ------------------------------------------------------------ player engine

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PlayerKind {
    Mpv,
    Ffplay,
    None,
}

/// mpv first (IPC: pause/seek/volume/position), ffplay second.
pub fn choose_player(mpv_found: bool, ffplay_found: bool) -> PlayerKind {
    if mpv_found {
        PlayerKind::Mpv
    } else if ffplay_found {
        PlayerKind::Ffplay
    } else {
        PlayerKind::None
    }
}

pub fn mpv_args(socket_path: &str, volume: u32, start_secs: f64, file: &str) -> Vec<String> {
    let mut args = vec![
        "--no-video".to_string(),
        "--idle=no".to_string(),
        "--really-quiet".to_string(),
        format!("--input-ipc-server={}", socket_path),
        format!("--volume={}", clamp_volume(volume)),
    ];
    if start_secs > 0.5 {
        args.push(format!("--start={:.1}", start_secs));
    }
    args.push("--".to_string());
    args.push(file.to_string());
    args
}

pub fn ffplay_args(volume: u32, start_secs: f64, file: &str) -> Vec<String> {
    let mut args = vec![
        "-nodisp".to_string(),
        "-autoexit".to_string(),
        "-loglevel".to_string(),
        "error".to_string(),
        "-volume".to_string(),
        clamp_volume(volume).to_string(),
    ];
    if start_secs > 0.5 {
        args.push("-ss".to_string());
        args.push(format!("{:.1}", start_secs));
    }
    args.push(file.to_string());
    args
}

/// One mpv IPC request line (JSON; caller adds the newline).
pub fn mpv_command(command: &[serde_json::Value], request_id: u64) -> String {
    serde_json::json!({ "command": command, "request_id": request_id }).to_string()
}

/// Parse one mpv IPC reply line -> (request_id, data). Event lines and
/// malformed lines return None.
pub fn parse_mpv_line(line: &str) -> Option<(Option<u64>, serde_json::Value)> {
    let value: serde_json::Value = serde_json::from_str(line.trim()).ok()?;
    if value.get("event").is_some() {
        return None;
    }
    let rid = value.get("request_id").and_then(|v| v.as_u64());
    let data = value
        .get("data")
        .cloned()
        .unwrap_or(serde_json::Value::Null);
    Some((rid, data))
}
