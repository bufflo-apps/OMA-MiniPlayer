use omaminiplayer_core::*;
use std::path::{Path, PathBuf};

fn track(p: &str) -> Track {
    track_of(Path::new(p))
}

#[test]
fn version_label_is_v1() {
    assert_eq!(VERSION_LABEL, "omaminiplayer-v1 · v0.1.0");
    assert_eq!(VERSION, "0.1.0");
}

#[test]
fn audio_extensions_case_insensitive() {
    assert!(is_audio_file(Path::new("/m/a.MP3")));
    assert!(is_audio_file(Path::new("/m/a.flac")));
    assert!(is_audio_file(Path::new("/m/a.opus")));
    assert!(!is_audio_file(Path::new("/m/a.txt")));
    assert!(!is_audio_file(Path::new("/m/noext")));
}

#[test]
fn title_is_file_stem() {
    assert_eq!(title_from_path(Path::new("/m/01 - Song.mp3")), "01 - Song");
    assert_eq!(track("/m/x.ogg").title, "x");
}

#[test]
fn scan_folder_recursive_sorted_skips_non_audio() {
    let base = std::env::temp_dir().join(format!("omamini-scan-{}", std::process::id()));
    let sub = base.join("album");
    std::fs::create_dir_all(&sub).unwrap();
    for name in ["b.mp3", "a.flac", "cover.jpg", "notes.txt"] {
        std::fs::write(base.join(name), b"x").unwrap();
    }
    std::fs::write(sub.join("c.ogg"), b"x").unwrap();
    let mut progress = Vec::new();
    let result = scan_folder(&base, |n| progress.push(n));
    let titles: Vec<&str> = result.tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles, vec!["a", "c", "b"]); // path order: a, album/c, b
    assert_eq!(result.truncated, 0);
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn scan_missing_folder_is_empty_not_error() {
    let result = scan_folder(Path::new("/nonexistent-omamini-dir"), |_| {});
    assert!(result.tracks.is_empty());
    assert_eq!(result.truncated, 0);
}

#[test]
fn add_tracks_dedupes_and_keeps_order() {
    let mut queue = vec![track("/m/a.mp3")];
    let report = add_tracks(
        &mut queue,
        vec![track("/m/b.mp3"), track("/m/a.mp3"), track("/m/b.mp3")],
    );
    assert_eq!(report.added, 1);
    assert_eq!(report.duplicates, 2);
    let paths: Vec<&str> = queue.iter().map(|t| t.path.as_str()).collect();
    assert_eq!(paths, vec!["/m/a.mp3", "/m/b.mp3"]);
}

#[test]
fn remove_tracks_keeps_current_on_same_track() {
    let mut queue = vec![track("/m/a.mp3"), track("/m/b.mp3"), track("/m/c.mp3")];
    let mut current = Some(2);
    let removed = remove_tracks(&mut queue, &mut current, &["/m/a.mp3".to_string()]);
    assert_eq!(removed, 1);
    assert_eq!(current, Some(1)); // still c.mp3
    let removed = remove_tracks(&mut queue, &mut current, &["/m/c.mp3".to_string()]);
    assert_eq!(removed, 1);
    assert_eq!(current, None);
}

#[test]
fn next_sequential_stops_at_end() {
    assert_eq!(next_index(0, 3, false, 1), Some(1));
    assert_eq!(next_index(2, 3, false, 1), None);
    assert_eq!(next_index(0, 0, false, 1), None);
}

#[test]
fn next_shuffle_never_repeats_current() {
    for seed in 0..200u64 {
        let pick = next_index(2, 5, true, seed).unwrap();
        assert!(pick < 5 && pick != 2, "seed {} pick {}", seed, pick);
    }
    assert_eq!(next_index(0, 1, true, 7), Some(0));
}

#[test]
fn prev_clamps_at_zero() {
    assert_eq!(prev_index(2, 3), Some(1));
    assert_eq!(prev_index(0, 3), Some(0));
    assert_eq!(prev_index(0, 0), None);
}

#[test]
fn player_choice_mpv_first() {
    assert_eq!(choose_player(true, true), PlayerKind::Mpv);
    assert_eq!(choose_player(false, true), PlayerKind::Ffplay);
    assert_eq!(choose_player(false, false), PlayerKind::None);
}

#[test]
fn mpv_and_ffplay_args() {
    let args = mpv_args("/tmp/s.sock", 250, 12.34, "/m/a b.mp3");
    assert!(args.contains(&"--no-video".to_string()));
    assert!(args.contains(&"--volume=100".to_string())); // clamped
    assert!(args.contains(&"--start=12.3".to_string()));
    assert_eq!(args.last().unwrap(), "/m/a b.mp3");
    assert_eq!(args[args.len() - 2], "--");

    let args = ffplay_args(80, 0.0, "/m/a.mp3");
    assert!(args.contains(&"-nodisp".to_string()));
    assert!(args.contains(&"-autoexit".to_string()));
    assert!(!args.contains(&"-ss".to_string()));
    assert_eq!(args.last().unwrap(), "/m/a.mp3");
}

#[test]
fn mpv_ipc_command_and_parse() {
    let line = mpv_command(&[serde_json::json!("cycle"), serde_json::json!("pause")], 3);
    let v: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(v["request_id"], 3);
    assert_eq!(v["command"][0], "cycle");

    let (rid, data) = parse_mpv_line(r#"{"data":12.5,"request_id":1,"error":"success"}"#).unwrap();
    assert_eq!(rid, Some(1));
    assert_eq!(data.as_f64(), Some(12.5));
    assert!(parse_mpv_line(r#"{"event":"end-file"}"#).is_none());
    assert!(parse_mpv_line("not json").is_none());
}

#[test]
fn format_time_and_volume() {
    assert_eq!(format_time(0.0), "0:00");
    assert_eq!(format_time(65.0), "1:05");
    assert_eq!(format_time(3661.0), "1:01:01");
    assert_eq!(format_time(-3.0), "0:00");
    assert_eq!(clamp_volume(101), 100);
    assert_eq!(clamp_volume(42), 42);
}

#[test]
fn state_defaults_no_autoplay_no_autoscan_fields() {
    // The persisted shape has no auto-play/auto-scan switch at all:
    // startup restores the 재생목록 selection only, folders wait for the
    // manual Rescan button.
    let state = MiniState::default();
    assert_eq!(state.settings.lang, "en");
    assert_eq!(state.settings.theme, "caramel");
    assert!(!state.settings.shuffle);
    assert!(state.queue.is_empty() && state.folders.is_empty());
    assert_eq!(state.current, None);
    let json = serde_json::to_string(&state).unwrap();
    assert!(!json.contains("auto"));
    let back: MiniState = serde_json::from_str(&json).unwrap();
    assert_eq!(back, state);
    // Old/partial state files still load (serde defaults).
    let partial: MiniState = serde_json::from_str("{}").unwrap();
    assert_eq!(partial.settings.volume, 80);
    let _ = PathBuf::from("/m");
}
