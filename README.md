# OMA-MiniPlayer

A small music player for Linux, split out of BuffloALL's MP3 (mini) module.
OneMoreApp (OMA) series, built with Rust + Tauri.

**One list only.** The play list (재생목록 — the tracks in play order) is
also the Queue: same tracks, same order. Saved playlists (플레이리스트 —
named lists) and the music library deliberately live in **OMA-MP3**, not
here, so the two apps do not overlap. This is the small player you keep
open next to your work.

## Features

- Add audio files (picker, drag & drop, or "Open With") or add a folder —
  folders are scanned recursively **only when you add them or press
  Rescan**. No auto-scan, no folder watching, no auto-play on startup:
  the play list is restored as a selection and waits for Play.
- Play list / Queue: double-click to play, Ctrl/Shift multi-select,
  search filter, remove selected / clear all with preview + confirm.
  Removing tracks never deletes the audio files.
- Play/pause, previous (restart if more than 5 s in), next, stop,
  shuffle, seek bar, volume. Playback advances through the list and
  stops at the end.
- Engine: **mpv** first (IPC socket: pause/seek/volume/position),
  **ffplay** second (pause via SIGSTOP/SIGCONT, seek/volume by restart;
  total time unknown). If neither is installed, the app shows install
  guidance instead of crashing.
- Manual scan is capped at 20,000 tracks per folder so a huge disk
  cannot fill memory; anything past the cap is reported, not hidden.
- 10 themes (Cafe Caramel pastel default, Black, Dark Green, Navy,
  Dark Gray, Light Gray, Slate Blue, Beige Pink, Lavender, Clean White),
  English by default, Korean in the language selector. App name lives
  in the title bar only; version `omaminiplayer-v3 · v0.3.0` sits in the
  bottom corner.
- Keys: Space play/pause, ←/→ seek 10 s, ↑/↓ volume, Delete remove
  selected.
- State: `~/.local/share/omaminiplayer/state.json` (settings, remembered
  folders for manual Rescan, play list, last selected track).
  No account, no password/token, no network.

Supported audio: mp3, flac, ogg, oga, m4a, aac, wav, opus.

## Build

```sh
./build-appimage.sh --install-deps --install
```

`--install-deps` installs the Tauri/WebKit build packages plus
mpv/ffmpeg/kdialog (apt on Ubuntu, pacman on Arch). Installing does not
change your default music app.

---

# OMA-MiniPlayer (한국어)

BuffloALL의 MP3(미니) 모듈만 떼어 만든 작은 리눅스 음악 플레이어입니다.
OneMoreApp(OMA) 시리즈, Rust + Tauri로 만들었습니다.

**목록은 하나뿐입니다.** 재생목록(재생 순서대로의 곡들)이 곧 Queue이며,
같은 곡·같은 순서입니다. 저장된 플레이리스트(이름 있는 목록)와 음악
라이브러리는 일부러 **OMA-MP3** 몫으로 두어 두 앱이 겹치지 않습니다.

## 기능

- 파일 추가(선택창·끌어다 놓기·연결 프로그램으로 열기), 폴더 추가 —
  폴더 스캔은 추가할 때와 **다시 스캔** 버튼을 누를 때만 합니다.
  자동 스캔·폴더 감시·시작 시 자동 재생은 없습니다. 재생목록은
  선택 상태로만 복원되고 재생 버튼을 기다립니다.
- 재생목록/Queue: 두 번 눌러 재생, Ctrl/Shift 다중 선택, 검색,
  선택 제거/전부 비우기는 미리보기+확인 후 실행. 곡을 제거해도
  오디오 파일은 지우지 않습니다.
- 재생/일시정지, 이전(5초 넘게 들었으면 처음부터), 다음, 정지,
  셔플, 진행바, 볼륨. 목록 끝에서는 멈춥니다.
- 엔진: **mpv** 우선(IPC 소켓으로 일시정지/이동/볼륨/위치),
  **ffplay** 다음(일시정지는 SIGSTOP/SIGCONT, 이동/볼륨은 재시작;
  전체 길이는 표시 못 함). 둘 다 없으면 죽지 않고 설치 안내를 띄웁니다.
- 수동 스캔은 폴더당 20,000곡 상한이라 큰 디스크에서도 메모리를
  채우지 않고, 초과분은 숨기지 않고 알려줍니다.
- 테마 10종(기본 파스텔 카라멜), 영어 기본/한국어 전환. 앱 이름은
  타이틀바에만, 버전 `omaminiplayer-v3 · v0.3.0`은 하단 구석에 표시.
- 단축키: Space 재생/일시정지, ←/→ 10초 이동, ↑/↓ 볼륨,
  Delete 선택 제거.
- 상태 파일: `~/.local/share/omaminiplayer/state.json`
  (설정, 다시 스캔용 폴더, 재생목록, 마지막 선택 곡).
  계정·비밀번호/토큰·네트워크 없음.

지원 형식: mp3, flac, ogg, oga, m4a, aac, wav, opus.

## 빌드

```sh
./build-appimage.sh --install-deps --install
```

`--install-deps`는 Tauri/WebKit 빌드 패키지와 mpv/ffmpeg/kdialog를
설치합니다(Ubuntu apt, Arch pacman). 설치해도 기본 음악 앱은 바꾸지
않습니다.
