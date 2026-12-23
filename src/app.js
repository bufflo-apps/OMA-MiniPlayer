"use strict";
/* OMA-MiniPlayer frontend.
   One list only: 재생목록 (tracks in play order) = Queue (same order).
   Saved 플레이리스트 (playlist names) are OMA-MP3's job, not this app's.
   Nothing scans or plays by itself on startup. */
const $ = (id) => document.getElementById(id);
const TAURI = window.__TAURI__ || null;
const DEMO = !TAURI;
const invoke = TAURI ? TAURI.core.invoke : async () => { throw new Error("demo"); };
const listen = TAURI ? TAURI.event.listen : async () => () => {};

const THEMES = [["black","Black"],["dark-green","Dark Green"],["navy","Navy"],
  ["dark-gray","Dark Gray"],["caramel","Cafe Caramel"],["light-gray","Light Gray"],
  ["slate","Slate Blue"],["beige-pink","Beige Pink"],["lavender","Lavender"],
  ["clean-white","Clean White"]];

const I18N = {
  en: { mFile:"File", mEdit:"Edit", mTools:"Tools", mHelp:"Help",
    addFiles:"Add files…", addFolder:"Add folder…", rescan:"Rescan folders",
    quit:"Quit", removeSelected:"Remove selected from play list",
    clearQueue:"Clear play list…", about:"About / keys",
    playerHelp:"mpv/ffplay install guidance",
    addFilesBtn:"＋ Files", addFolderBtn:"＋ Folder", rescanBtn:"↻ Rescan",
    playList:"Play List", remove:"Remove", clear:"Clear…",
    searchPh:"Search play list…",
    empty:"Play list is empty.\nAdd files or a folder, or drop audio files here.\nNothing is scanned or played automatically.",
    noMatch:"No tracks match the search.",
    folders:"Folders (manual rescan only)", noFolders:"No folders remembered. Add a folder to enable Rescan.",
    shuffle:"Shuffle", on:"On", off:"Off",
    scanning:"Scanning folder…", adding:"Adding to play list…",
    added:(a,d,t)=>`Added ${a} track(s)`+(d?`, ${d} duplicate(s) skipped`:"")+(t?`, ${t} past the 20,000 cap skipped`:"")+".",
    rescanned:(a,d)=>`Rescan done: ${a} new track(s)`+(d?`, ${d} already in the list`:"")+".",
    noFoldersMsg:"No folders remembered yet. Use Add folder first.",
    removed:(n)=>`Removed ${n} track(s) from the play list. Files were not deleted.`,
    clearTitle:"Clear play list?", clearBody:(n)=>`Remove all ${n} track(s) from the play list (Queue)?\nAudio files themselves are never deleted.`,
    removeTitle:"Remove from play list?", removeBody:(n)=>`Remove ${n} selected track(s) from the play list (Queue)?\nAudio files themselves are never deleted.`,
    cancel:"Cancel", ok:"OK",
    noPlayer:(arch)=>"mpv and ffplay were not found, so playback is unavailable. Install one: "+
      (arch?"sudo pacman -S mpv ffmpeg":"sudo apt install mpv ffmpeg")+
      " — the play list still works.",
    playError:(e)=>"Playback failed: "+e,
    aboutTitle:"OMA-MiniPlayer v2 · v0.3.0",
    aboutBody:"A small player: one play list (재생목록), which is also the Queue — same tracks, same order.\n"+
      "Saved playlists (플레이리스트, named lists) and the music library live in OMA-MP3; this mini player deliberately has neither.\n\n"+
      "Add files/folder or drop audio files. Folders are scanned only when you add them or press Rescan — never automatically, and nothing plays on startup.\n"+
      "Double-click a track to play. Space: play/pause · ←/→: seek 10s · ↑/↓: volume · Delete: remove selected.\n"+
      "Engine: mpv first, ffplay second. State: ~/.local/share/omaminiplayer/state.json",
    helpTitle:"mpv / ffplay install guidance",
    helpBody:(arch)=>"Playback uses mpv first (pause/seek/volume/position via IPC), ffplay second.\nInstall: "+
      (arch?"sudo pacman -S mpv ffmpeg":"sudo apt install mpv ffmpeg")+
      "\nWith ffplay the total time is unknown, so the progress bar shows position only.",
    statusReady:"Ready. Add files or a folder — scanning and playback are manual only.",
    tracks:(n)=>`${n} track(s)`,
  },
  ko: { mFile:"파일", mEdit:"편집", mTools:"도구", mHelp:"도움말",
    addFiles:"파일 추가…", addFolder:"폴더 추가…", rescan:"폴더 다시 스캔",
    quit:"종료", removeSelected:"선택한 곡 재생목록에서 제거",
    clearQueue:"재생목록 비우기…", about:"정보 / 단축키",
    playerHelp:"mpv/ffplay 설치 안내",
    addFilesBtn:"＋ 파일", addFolderBtn:"＋ 폴더", rescanBtn:"↻ 다시 스캔",
    playList:"재생목록", remove:"제거", clear:"비우기…",
    searchPh:"재생목록 검색…",
    empty:"재생목록이 비어 있습니다.\n파일이나 폴더를 추가하거나 오디오 파일을 끌어다 놓으세요.\n자동 스캔·자동 재생은 하지 않습니다.",
    noMatch:"검색과 맞는 곡이 없습니다.",
    folders:"폴더 (수동 다시 스캔 전용)", noFolders:"기억한 폴더가 없습니다. 폴더를 추가하면 다시 스캔을 쓸 수 있습니다.",
    shuffle:"셔플", on:"켬", off:"끔",
    scanning:"폴더 스캔 중…", adding:"재생목록에 추가 중…",
    added:(a,d,t)=>`${a}곡 추가`+(d?`, 중복 ${d}곡 건너뜀`:"")+(t?`, 상한 20,000곡 초과 ${t}곡 건너뜀`:"")+".",
    rescanned:(a,d)=>`다시 스캔 완료: 새 곡 ${a}곡`+(d?`, 이미 있는 곡 ${d}곡`:"")+".",
    noFoldersMsg:"아직 기억한 폴더가 없습니다. 먼저 폴더를 추가하세요.",
    removed:(n)=>`재생목록에서 ${n}곡을 제거했습니다. 파일은 지우지 않았습니다.`,
    clearTitle:"재생목록을 비울까요?", clearBody:(n)=>`재생목록(Queue)의 ${n}곡을 전부 제거할까요?\n오디오 파일 자체는 절대 지우지 않습니다.`,
    removeTitle:"재생목록에서 제거할까요?", removeBody:(n)=>`선택한 ${n}곡을 재생목록(Queue)에서 제거할까요?\n오디오 파일 자체는 절대 지우지 않습니다.`,
    cancel:"취소", ok:"확인",
    noPlayer:(arch)=>"mpv와 ffplay를 찾지 못해 재생할 수 없습니다. 하나를 설치하세요: "+
      (arch?"sudo pacman -S mpv ffmpeg":"sudo apt install mpv ffmpeg")+
      " — 재생목록은 그대로 쓸 수 있습니다.",
    playError:(e)=>"재생 실패: "+e,
    aboutTitle:"OMA-MiniPlayer v2 · v0.3.0",
    aboutBody:"작은 플레이어입니다. 목록은 재생목록 하나뿐이고, Queue는 그 재생목록과 같은 곡·같은 순서입니다.\n"+
      "저장된 플레이리스트(이름 있는 목록)와 음악 라이브러리는 OMA-MP3 몫이라 이 미니 플레이어에는 일부러 없습니다.\n\n"+
      "파일/폴더를 추가하거나 오디오 파일을 끌어다 놓으세요. 폴더 스캔은 추가할 때와 다시 스캔 버튼을 누를 때만 하며, 시작할 때 자동 스캔·자동 재생은 하지 않습니다.\n"+
      "곡을 두 번 누르면 재생합니다. Space: 재생/일시정지 · ←/→: 10초 이동 · ↑/↓: 볼륨 · Delete: 선택 제거.\n"+
      "엔진: mpv 우선, ffplay 다음. 상태 파일: ~/.local/share/omaminiplayer/state.json",
    helpTitle:"mpv / ffplay 설치 안내",
    helpBody:(arch)=>"재생은 mpv를 먼저 쓰고(IPC로 일시정지/이동/볼륨/위치), 없으면 ffplay를 씁니다.\n설치: "+
      (arch?"sudo pacman -S mpv ffmpeg":"sudo apt install mpv ffmpeg")+
      "\nffplay에서는 전체 길이를 몰라 진행바에 현재 위치만 표시합니다.",
    statusReady:"준비됨. 파일이나 폴더를 추가하세요 — 스캔과 재생은 수동으로만 합니다.",
    tracks:(n)=>`${n}곡`,
  },
};

let lang = "en";
let settings = { theme:"caramel", lang:"en", volume:80, shuffle:false };
let folders = [];
let queue = [];            // 재생목록 = Queue (same tracks, same order)
let current = null;        // index into queue
let kind = "mpv";
let arch = false;
let status = { playing:false, paused:false, position:0, duration:null, current:null, error:"" };
let selected = new Set();  // paths
let anchorIndex = null;
let draggingProgress = false;
let lastErrorShown = "";

const t = () => I18N[lang] || I18N.en;

function fmt(secs){
  if (!isFinite(secs) || secs == null || secs < 0) return "-:--";
  const total = Math.floor(secs), h = Math.floor(total/3600),
        m = Math.floor(total%3600/60), s = total%60;
  const ss = String(s).padStart(2,"0");
  return h > 0 ? `${h}:${String(m).padStart(2,"0")}:${ss}` : `${m}:${ss}`;
}

function setStatus(msg){ $("statusMsg").textContent = msg || ""; }

async function saveSettings(){
  settings.lang = lang;
  if (DEMO) return;
  try { await invoke("save_settings", { settings }); } catch(e){ /* keep UI */ }
}

function applyLang(){
  document.documentElement.lang = lang;
  document.querySelectorAll("[data-i18n]").forEach((el)=>{
    const v = t()[el.dataset.i18n];
    if (typeof v === "string") el.textContent = v;
  });
  $("search").placeholder = t().searchPh;
  $("menuShuffle").textContent = `${t().shuffle}: ${settings.shuffle ? t().on : t().off}`;
  $("shuffleBtn").classList.toggle("on", !!settings.shuffle);
  $("shuffleBtn").title = `${t().shuffle}: ${settings.shuffle ? t().on : t().off}`;
  renderList(); renderFolders(); renderNow(); renderEngine();
}

function renderEngine(){
  $("engineBadge").textContent = kind === "none" ? "—" : kind;
  const box = $("noPlayer");
  if (kind === "none"){ box.hidden = false; box.textContent = t().noPlayer(arch); }
  else box.hidden = true;
}

function visibleTracks(){
  const q = $("search").value.trim().toLowerCase();
  return queue.map((track, index)=>({ track, index }))
    .filter(({track})=>!q || track.title.toLowerCase().includes(q)
                        || track.path.toLowerCase().includes(q));
}

function renderList(){
  const list = $("playList");
  list.innerHTML = "";
  const rows = visibleTracks();
  for (const { track, index } of rows){
    const li = document.createElement("li");
    if (selected.has(track.path)) li.className = "selected";
    if (index === current) li.classList.add("current");
    li.title = track.path;
    const mark = document.createElement("span"); mark.className = "mark";
    mark.textContent = index === current && status.playing ? (status.paused ? "❚❚" : "▶") : "";
    const num = document.createElement("span"); num.className = "num";
    num.textContent = String(index + 1);
    const title = document.createElement("span"); title.className = "title";
    title.textContent = track.title;
    li.append(mark, num, title);
    li.addEventListener("click", (e)=>{
      if (e.shiftKey && anchorIndex != null){
        const [a,b] = [Math.min(anchorIndex,index), Math.max(anchorIndex,index)];
        if (!e.ctrlKey && !e.metaKey) selected.clear();
        for (let i=a;i<=b;i++) selected.add(queue[i].path);
      } else if (e.ctrlKey || e.metaKey){
        selected.has(track.path) ? selected.delete(track.path) : selected.add(track.path);
        anchorIndex = index;
      } else {
        selected.clear(); selected.add(track.path); anchorIndex = index;
      }
      renderList();
    });
    li.addEventListener("dblclick", ()=>playIndex(index));
    list.appendChild(li);
  }
  $("listCount").textContent = queue.length ? "· " + t().tracks(queue.length) : "";
  const empty = $("emptyMsg");
  if (!queue.length){ empty.hidden = false; empty.textContent = t().empty; }
  else if (!rows.length){ empty.hidden = false; empty.textContent = t().noMatch; }
  else empty.hidden = true;
}

function renderFolders(){
  const line = $("folderLine");
  line.innerHTML = "";
  if (!folders.length){ line.textContent = t().noFolders; return; }
  const label = document.createElement("span");
  label.textContent = t().folders + ": " + folders.join(" · ");
  line.appendChild(label);
  for (const folder of folders){
    const btn = document.createElement("button");
    btn.textContent = "✕ " + folder.split("/").filter(Boolean).pop();
    btn.title = folder;
    btn.addEventListener("click", async ()=>{
      if (!DEMO) await invoke("remove_folder", { path: folder }).catch(()=>{});
      folders = folders.filter((f)=>f !== folder);
      renderFolders();
    });
    line.appendChild(btn);
  }
}

function renderNow(){
  const track = current != null ? queue[current] : null;
  $("nowTitle").textContent = track ? track.title : "—";
  $("nowPath").textContent = track ? track.path : "";
  $("playBtn").textContent = status.playing && !status.paused ? "❚❚" : "▶";
}

function renderStatus(){
  if (status.current !== undefined && status.current !== null) current = status.current;
  $("posTime").textContent = fmt(status.position || 0);
  $("durTime").textContent = status.duration ? fmt(status.duration) : "-:--";
  if (!draggingProgress){
    $("progress").value = status.duration
      ? Math.round(1000 * Math.min(1, (status.position||0) / status.duration)) : 0;
  }
  renderNow();
  // Refresh the ▶ marker only when playback state flips, not every poll.
  const key = `${current}|${status.playing}|${status.paused}`;
  if (renderStatus._key !== key){ renderStatus._key = key; renderList(); }
  if (status.error && status.error !== lastErrorShown){
    lastErrorShown = status.error;
    setStatus(t().playError(status.error));
    if (window.OMAProgress) OMAProgress.toast(t().playError(status.error), "fail");
  }
  if (!status.error) lastErrorShown = "";
}

async function refreshState(){
  if (DEMO) return;
  const st = await invoke("get_state");
  settings = st.settings; folders = st.folders; queue = st.queue;
  current = st.current; kind = st.kind; arch = !!st.arch;
  lang = settings.lang === "ko" ? "ko" : "en";
  $("langSel").value = lang;
  $("themeSel").value = settings.theme || "caramel";
  document.documentElement.dataset.theme = settings.theme || "caramel";
  $("volume").value = settings.volume; $("volNum").textContent = settings.volume;
  selected = new Set([...selected].filter((p)=>queue.some((q)=>q.path === p)));
  applyLang();
}

async function poll(){
  if (DEMO) return;
  try { status = await invoke("player_status"); renderStatus(); } catch(e){ /* transient */ }
}

async function playIndex(index){
  if (DEMO){ current = index; status.playing = true; status.paused = false; renderStatus(); return; }
  try {
    status = await invoke("play_index", { index });
    current = index; renderStatus();
  } catch(e){
    setStatus(t().playError(String(e)));
    if (window.OMAProgress) OMAProgress.toast(t().playError(String(e)), "fail");
  }
}

async function addPaths(paths, rememberFolders, playFirst){
  if (!paths.length) return;
  const job = window.OMAProgress ? OMAProgress.start(t().adding, paths[0]) : null;
  try {
    const r = await invoke("add_paths", {
      paths, rememberFolders: !!rememberFolders, playFirst: !!playFirst,
    });
    await refreshState(); await poll();
    const msg = t().added(r.added, r.duplicates, r.truncated);
    setStatus(msg);
    if (job) job.done(msg);
    if (r.play_error){
      setStatus(t().playError(r.play_error));
      if (window.OMAProgress) OMAProgress.toast(t().playError(r.play_error), "fail");
    }
  } catch(e){
    setStatus(String(e));
    if (job) job.fail(String(e));
  }
}

async function addFilesFlow(){
  if (DEMO) return;
  try {
    const paths = await invoke("pick_files_cmd");
    if (paths.length) await addPaths(paths, false, true);
  } catch(e){
    setStatus(String(e));
    if (window.OMAProgress) OMAProgress.toast(String(e), "fail");
  }
}

async function addFolderFlow(){
  if (DEMO) return;
  try {
    const folder = await invoke("pick_folder_cmd");
    // Folder add = manual scan now, remembered for Rescan. No auto-play.
    if (folder) await addPaths([folder], true, false);
  } catch(e){
    setStatus(String(e));
    if (window.OMAProgress) OMAProgress.toast(String(e), "fail");
  }
}

async function rescanFlow(){
  if (DEMO) return;
  if (!folders.length){
    setStatus(t().noFoldersMsg);
    if (window.OMAProgress) OMAProgress.toast(t().noFoldersMsg, "info");
    return;
  }
  const job = window.OMAProgress ? OMAProgress.start(t().scanning, folders[0]) : null;
  try {
    const r = await invoke("rescan_folders");
    await refreshState();
    const msg = t().rescanned(r.added, r.duplicates);
    setStatus(msg);
    if (job) job.done(msg);
  } catch(e){
    setStatus(String(e));
    if (job) job.fail(String(e));
  }
}

function confirmModal(title, body){
  return new Promise((resolve)=>{
    $("modalTitle").textContent = title;
    $("modalBody").textContent = body;
    $("modalCancel").textContent = t().cancel;
    $("modalOk").textContent = t().ok;
    $("modalBack").hidden = false;
    const done = (v)=>{ $("modalBack").hidden = true; resolve(v); };
    $("modalCancel").onclick = ()=>done(false);
    $("modalOk").onclick = ()=>done(true);
    $("modalBack").onclick = (e)=>{ if (e.target === $("modalBack")) done(false); };
  });
}

function infoModal(title, body){
  $("modalTitle").textContent = title;
  $("modalBody").textContent = body;
  $("modalCancel").textContent = t().ok;
  $("modalOk").hidden = true;
  $("modalBack").hidden = false;
  const done = ()=>{ $("modalBack").hidden = true; $("modalOk").hidden = false; };
  $("modalCancel").onclick = done;
  $("modalBack").onclick = (e)=>{ if (e.target === $("modalBack")) done(); };
}

async function removeSelectedFlow(){
  const paths = [...selected];
  if (!paths.length) return;
  if (!await confirmModal(t().removeTitle, t().removeBody(paths.length))) return;
  if (!DEMO){
    const r = await invoke("remove_tracks_cmd", { paths }).catch((e)=>{ setStatus(String(e)); return null; });
    if (!r) return;
    selected.clear();
    await refreshState(); await poll();
    setStatus(t().removed(r.removed));
    if (window.OMAProgress) OMAProgress.toast(t().removed(r.removed), "done");
  }
}

async function clearFlow(){
  if (!queue.length) return;
  if (!await confirmModal(t().clearTitle, t().clearBody(queue.length))) return;
  if (!DEMO){
    const r = await invoke("clear_queue").catch((e)=>{ setStatus(String(e)); return null; });
    if (!r) return;
    selected.clear();
    await refreshState(); await poll();
    setStatus(t().removed(r.removed));
    if (window.OMAProgress) OMAProgress.toast(t().removed(r.removed), "done");
  }
}

async function transport(cmd){
  if (DEMO){
    if (cmd === "player_toggle"){ status.playing = true; status.paused = !status.paused; }
    if (cmd === "player_stop"){ status.playing = false; status.paused = false; status.position = 0; }
    renderStatus(); return;
  }
  try { status = await invoke(cmd); renderStatus(); }
  catch(e){
    setStatus(t().playError(String(e)));
    if (window.OMAProgress) OMAProgress.toast(t().playError(String(e)), "fail");
  }
}

// ------------------------------------------------------------ wiring
function closeMenus(){
  document.querySelectorAll(".menuPop").forEach((p)=>{ p.hidden = true; });
}
document.querySelectorAll(".menu").forEach((menu)=>{
  const btn = menu.querySelector(".menuBtn");
  const pop = menu.querySelector(".menuPop");
  btn.addEventListener("click", (e)=>{
    e.stopPropagation();
    const was = pop.hidden;
    closeMenus();
    pop.hidden = !was;
  });
  pop.addEventListener("click", (e)=>e.stopPropagation());
});
document.addEventListener("click", closeMenus);

const ACTIONS = {
  addFiles: addFilesFlow,
  addFolder: addFolderFlow,
  rescan: rescanFlow,
  removeSelected: removeSelectedFlow,
  clearQueue: clearFlow,
  toggleShuffle: async ()=>{
    settings.shuffle = !settings.shuffle;
    await saveSettings(); applyLang();
  },
  about: ()=>infoModal(t().aboutTitle, t().aboutBody),
  playerHelp: ()=>infoModal(t().helpTitle, t().helpBody(arch)),
  quit: ()=>{ if (!DEMO) invoke("quit_app").catch(()=>{}); },
};
document.querySelectorAll("[data-action]").forEach((el)=>{
  el.addEventListener("click", ()=>{ closeMenus(); ACTIONS[el.dataset.action]?.(); });
});

$("addFilesBtn").addEventListener("click", addFilesFlow);
$("addFolderBtn").addEventListener("click", addFolderFlow);
$("rescanBtn").addEventListener("click", rescanFlow);
$("removeBtn").addEventListener("click", removeSelectedFlow);
$("clearBtn").addEventListener("click", clearFlow);
$("search").addEventListener("input", renderList);
$("playBtn").addEventListener("click", ()=>transport("player_toggle"));
$("stopBtn").addEventListener("click", ()=>transport("player_stop"));
$("nextBtn").addEventListener("click", ()=>transport("player_next"));
$("prevBtn").addEventListener("click", ()=>transport("player_prev"));
$("shuffleBtn").addEventListener("click", ()=>ACTIONS.toggleShuffle());

$("progress").addEventListener("pointerdown", ()=>{ draggingProgress = true; });
$("progress").addEventListener("pointerup", ()=>{ draggingProgress = false; });
$("progress").addEventListener("change", async ()=>{
  draggingProgress = false;
  if (!status.duration || DEMO) return;
  const secs = status.duration * Number($("progress").value) / 1000;
  try { status = await invoke("player_seek", { secs }); renderStatus(); }
  catch(e){ setStatus(t().playError(String(e))); }
});

$("volume").addEventListener("input", ()=>{
  $("volNum").textContent = $("volume").value;
});
$("volume").addEventListener("change", async ()=>{
  settings.volume = Number($("volume").value);
  if (DEMO) return;
  try { status = await invoke("player_volume", { volume: settings.volume }); renderStatus(); }
  catch(e){ setStatus(t().playError(String(e))); }
});

$("themeSel").addEventListener("change", async ()=>{
  settings.theme = $("themeSel").value;
  document.documentElement.dataset.theme = settings.theme;
  await saveSettings();
});
$("langSel").addEventListener("change", async ()=>{
  lang = $("langSel").value;
  await saveSettings(); applyLang(); setStatus(t().statusReady);
});

document.addEventListener("keydown", async (e)=>{
  const tag = (e.target.tagName || "").toLowerCase();
  if (tag === "input" || tag === "select" || tag === "textarea") return;
  if (e.code === "Space"){ e.preventDefault(); transport("player_toggle"); }
  else if (e.key === "Delete" || e.key === "Backspace"){ removeSelectedFlow(); }
  else if ((e.key === "ArrowRight" || e.key === "ArrowLeft") && status.duration && !DEMO){
    e.preventDefault();
    const secs = Math.max(0, (status.position||0) + (e.key === "ArrowRight" ? 10 : -10));
    try { status = await invoke("player_seek", { secs }); renderStatus(); } catch(_){}
  }
  else if (e.key === "ArrowUp" || e.key === "ArrowDown"){
    e.preventDefault();
    settings.volume = Math.max(0, Math.min(100,
      settings.volume + (e.key === "ArrowUp" ? 5 : -5)));
    $("volume").value = settings.volume; $("volNum").textContent = settings.volume;
    if (!DEMO){
      try { status = await invoke("player_volume", { volume: settings.volume }); renderStatus(); }
      catch(_){}
    }
  }
});

async function init(){
  $("themeSel").innerHTML = THEMES.map(([v,label])=>`<option value="${v}">${label}</option>`).join("");
  if (DEMO){
    $("demoBadge").hidden = false;
    queue = [
      { path:"/home/z/Music/demo-morning.mp3", title:"demo-morning" },
      { path:"/home/z/Music/demo-river.flac", title:"demo-river" },
      { path:"/home/z/Music/demo-road.ogg", title:"demo-road" },
    ];
    current = 0;
    applyLang(); setStatus(t().statusReady);
    return;
  }
  await refreshState();
  setStatus(t().statusReady);
  await listen("scan-progress", (e)=>{
    const { found, current: cur } = e.payload || {};
    setStatus(`${t().scanning} ${found ?? ""} · ${cur ?? ""}`);
  }).catch(()=>{});
  await listen("tauri://drag-drop", async (e)=>{
    const paths = (e.payload && e.payload.paths) || [];
    if (paths.length) await addPaths(paths, true, true);
  }).catch(()=>{});
  // Open-With files only: added and first plays. Plain startup does
  // neither — the restored 재생목록 just sits there until Play is pressed.
  const st = await invoke("get_state").catch(()=>null);
  if (st && st.pending_files && st.pending_files.length){
    await addPaths(st.pending_files, false, true);
  }
  await poll();
  setInterval(poll, 500);
}
init();
