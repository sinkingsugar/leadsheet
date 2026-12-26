// leadsheet playground: edit source, see and hear what it compiles to.
// All conversion runs in leadsheet-wasm (same core as the CLI); audio is
// SpessaSynth + GeneralUser GS.

import init, { analyze, compress_midi, compress_jsonl, render, fmt } from "./pkg/leadsheet_wasm.js";
import { EditorView, EditorState, basicSetup, keymap, linter, lintGutter } from "./vendor/codemirror.js";
import { lsLanguage, lsHighlight, lsTheme } from "./ls-mode.js";
import { Player } from "./player.js";
import { Views, PITCH, LINE } from "./views.js";
import { encodeFragment, decodeFragment, loadDraft, saveDraft } from "./share.js";

const DEFAULT_EXAMPLE = "lantern";
// Only for a checkout served without web/build.sh having copied examples/.
const FALLBACK_LS = `song: demo  tempo: 96.00  meter: 4/4  key: Am  grid: 1/16
instruments: bass:33 drums:kit

walk bass | A,,4 A,,4 G,,4 E,,4 |
groove drums
  K |x... .... x.x. ....|
  S |.... x... .... x...|

arrangement:
  verse: [walk+groove] x4
`;

const $ = (id) => document.getElementById(id);
const playBtn = $("play-btn");
const pauseBtn = $("pause-btn");
const seekBar = $("seek");
const timeEl = $("time");
const sfChip = $("sf-chip");
const checkEl = $("check-status");
const extraEl = $("extra-status");
const phone = matchMedia("(max-width: 760px)");

const player = new Player();
let songName = DEFAULT_EXAMPLE;
let model = null; // last successful analyze()
let analyzed = null; // {text, result} of the last compile
let valid = false;
let playing = null; // {text, bpm} of the audio that's loaded
let cursor = 0; // tick to start from while nothing is loaded
let shared = false; // showing a shared link over an existing draft
let sharedEdited = false;
let previous = null; // {text, name} replaced by the last load
let replacing = false;
let fromLink = false; // the URL fragment still describes the editor

// ---------- what to open ----------

await init();

async function fetchExample(name) {
  const resp = await fetch(`examples/${name}.ls`);
  if (!resp.ok) throw new Error(`HTTP ${resp.status} (local dev: run web/build.sh first)`);
  return resp.text();
}

const draft = loadDraft();
let linkError = null;
let linked = null;
try {
  linked = await decodeFragment(location.hash);
} catch (e) {
  linkError = e.message;
}

let initialDoc;
if (linked !== null) {
  initialDoc = linked;
  songName = songNameFromText(linked, "shared");
  fromLink = true;
  shared = draft !== null && draft.text !== linked;
} else if (draft) {
  initialDoc = draft.text;
  songName = draft.name ?? songName;
} else {
  initialDoc = await fetchExample(DEFAULT_EXAMPLE).catch(() => FALLBACK_LS);
}

// ---------- editor ----------

const views = new Views({
  onSection(item) {
    seekTick(model.barTicks[item.startBar]);
    views.reveal(model.barTicks[item.startBar]);
    if (!phone.matches) jumpTo(item.line);
  },
  onSeek: (tick) => seekTick(tick),
  onNote(hit, text) {
    const line = sourceLine(hit);
    $("note-info").textContent = text;
    const button = $("note-source");
    button.hidden = false;
    button.onclick = () => {
      showPlayer(false);
      jumpTo(line, true);
    };
    if (!phone.matches) jumpTo(line);
  },
  onMix: applyMix,
});

// A drum hit points at its lane, which a `~` variant may inherit.
function sourceLine({ track, note }) {
  const t = model.tracks[track];
  const doc = view.state.doc;
  if (!t.drums) return note[LINE];
  const lane = t.lanes[note[PITCH]];
  let header = note[LINE];
  for (let depth = 0; depth < 64 && header >= 1 && header <= doc.lines; depth++) {
    for (let n = header + 1; n <= doc.lines; n++) {
      const text = doc.line(n).text;
      if (text.trim().startsWith("//")) continue;
      const match = text.match(/^\s*([A-Za-z0-9]+)\s*\|/);
      if (!match) break;
      if (match[1] === lane) return n;
    }
    const base = doc.line(header).text.match(/~([\w-]+)/)?.[1];
    if (!base) break;
    header = 0;
    for (let n = 1; n <= doc.lines; n++) {
      if (doc.line(n).text.trimStart().split(/\s+/)[0] === base) header = n;
    }
  }
  return note[LINE];
}

function runCheck(text) {
  if (text === analyzed?.text) return analyzed.result;
  const result = JSON.parse(analyze(text));
  analyzed = { text, result };
  valid = result.ok;
  if (valid) {
    model = result;
    views.setModel(model);
    applyMix();
    cursor = Math.min(cursor, views.totalTicks);
    $("note-info").textContent = "Click a note to find its source";
    $("note-source").hidden = true;
  }
  renderStatus(result);
  updateTransport();
  drawPosition(true);
  return result;
}

function renderStatus(result) {
  const stale = $("stale");
  stale.hidden = result.ok;
  stale.textContent = model
    ? "The source has errors. Showing the last version that compiled."
    : "The source has errors. Fix them to see it here.";
  if (result.ok) {
    const warnings = result.warnings;
    const summary =
      `${result.bars} bars · ${model.tracks.length} tracks · ${result.noteCount} notes · ` +
      `${result.bpm.toFixed(2)} BPM ${result.meter[0]}/${result.meter[1]}`;
    if (warnings.length) {
      const w = warnings[0];
      checkEl.className = "warn";
      checkEl.textContent = `⚠ ${warnings.length} warning${warnings.length > 1 ? "s" : ""} · line ${w.line}: ${w.message}`;
      checkEl.title = `${summary}\n${warnings.map((d) => `line ${d.line}: ${d.message}`).join("\n")}`;
      checkEl.onclick = () => openLine(w.line, w.col);
    } else {
      checkEl.className = "ok";
      checkEl.textContent = `✓ ${summary}`;
      checkEl.title = "";
      checkEl.onclick = null;
    }
    return;
  }
  checkEl.className = "err";
  const d = result.diagnostics?.[0];
  if (d) {
    checkEl.textContent =
      `✗ line ${d.line}${d.col ? ":" + d.col : ""} ${d.message} [${d.code}]` +
      (d.suggestion ? ` — ${d.suggestion}` : "");
    checkEl.onclick = () => openLine(d.line, d.col);
  } else {
    checkEl.textContent = `✗ ${result.error}`;
    checkEl.onclick = null;
  }
  checkEl.title = checkEl.textContent;
}

function openLine(line, col) {
  showPlayer(false);
  jumpTo(line, true, col);
}

// Select a source line. `focus` also takes the keyboard (not wanted while
// someone is clicking around the player).
function jumpTo(line, focus = false, col = 0) {
  const doc = view.state.doc;
  if (line < 1 || line > doc.lines) return;
  const l = doc.line(line);
  view.dispatch({
    selection: col
      ? { anchor: Math.min(l.from + col - 1, l.to) }
      : { anchor: l.from, head: l.to },
    effects: EditorView.scrollIntoView(l.from, { y: "center", x: "start" }),
  });
  if (focus) view.focus();
}

function toDiagnostic(doc, d, severity) {
  const line = d.line >= 1 && d.line <= doc.lines ? doc.line(d.line) : doc.line(1);
  const from = Math.min(line.from + Math.max(0, (d.col || 1) - 1), line.to);
  return {
    from,
    to: line.to > from ? line.to : Math.min(from + 1, doc.length),
    severity,
    message: d.message + (d.suggestion ? `\nhelp: ${d.suggestion}` : ""),
    source: d.code,
  };
}

const lsLinter = linter(
  (v) => {
    const result = runCheck(v.state.doc.toString());
    const list = result.ok ? result.warnings : (result.diagnostics ?? []);
    return list.map((d) => toDiagnostic(v.state.doc, d, result.ok ? "warning" : "error"));
  },
  { delay: 250 },
);

let saveTimer = 0;
const onChange = EditorView.updateListener.of((update) => {
  if (update.geometryChanged) requestAnimationFrame(drawPlayingLines);
  if (!update.docChanged) return;
  playingLines = "";
  requestAnimationFrame(drawPlayingLines);
  if (fromLink && !shared) stripFragment();
  if (shared) {
    if (!replacing) sharedEdited = true;
    return;
  }
  $("draft-status").textContent = "saving…";
  clearTimeout(saveTimer);
  saveTimer = setTimeout(persist, 400);
});

function persist() {
  clearTimeout(saveTimer);
  saveTimer = 0;
  if (shared) return;
  $("draft-status").textContent = saveDraft(editorText(), songName) ? "draft saved" : "draft not saved";
}

const view = new EditorView({
  state: EditorState.create({
    doc: initialDoc,
    extensions: [
      // ahead of basicSetup so that Mod-Enter is ours
      keymap.of([{ key: "Mod-Enter", run: () => (playCurrent(), true) }]),
      basicSetup,
      lsLanguage,
      lsHighlight,
      lsTheme,
      lintGutter(),
      lsLinter,
      onChange,
      EditorView.contentAttributes.of({
        "aria-label": "leadsheet source",
        autocapitalize: "off",
        autocorrect: "off",
        spellcheck: "false",
      }),
    ],
  }),
  parent: $("editor"),
});

function editorText() {
  return view.state.doc.toString();
}

function songNameFromText(text, fallback = songName) {
  return text.match(/^\s*song:\s*([\w-]+)/m)?.[1] ?? fallback;
}

// ---------- playing position in the source ----------

let playingLines = "";
const lineLayer = [];

// The rows playing now and the patterns they use, with their lane and
// automation lines.
function activeLines(tick) {
  const doc = view.state.doc;
  const lines = new Set();
  const bar = model.barTicks.findLastIndex((t) => t <= tick);
  for (const item of model.items) {
    if (bar < item.startBar || bar >= item.startBar + item.bars) continue;
    for (const start of [item.line, ...item.parts.map((p) => p.line)]) {
      if (!start || start > doc.lines) continue;
      lines.add(start);
      for (let n = start + 1; n <= doc.lines && /^\s+([A-Za-z0-9]+\s*\||@)/.test(doc.line(n).text); n++) {
        lines.add(n);
      }
    }
  }
  return [...lines].sort((a, b) => a - b);
}

let activeNow = [];

function drawPlayingLines() {
  const key = `${activeNow}:${view.contentHeight}:${view.scrollDOM.scrollWidth}`;
  if (key === playingLines) return;
  playingLines = key;
  for (const node of lineLayer.splice(0)) node.remove();
  for (const n of activeNow) {
    if (n > view.state.doc.lines) continue;
    const block = view.lineBlockAt(view.state.doc.line(n).from);
    const node = document.createElement("div");
    node.className = "playing-line";
    node.style.top = `${block.top + view.documentPadding.top}px`;
    node.style.height = `${block.height}px`;
    node.style.width = `${view.scrollDOM.scrollWidth}px`;
    view.scrollDOM.append(node);
    lineLayer.push(node);
  }
}

// ---------- layout ----------

function showPlayer(on) {
  document.body.classList.toggle("show-player", on);
  $("tab-source").setAttribute("aria-pressed", !on);
  $("tab-player").setAttribute("aria-pressed", on);
  if (on) return views.layout();
  view.requestMeasure();
  // line positions were unmeasurable while the editor was hidden
  playingLines = "";
  requestAnimationFrame(drawPlayingLines);
}
$("tab-source").onclick = () => showPlayer(false);
$("tab-player").onclick = () => showPlayer(true);

function setSplit(on) {
  document.body.classList.toggle("split", on);
  $("split-btn").setAttribute("aria-pressed", on);
  views.layout();
  view.requestMeasure();
}

function remembered(key) {
  try {
    return localStorage.getItem(key);
  } catch {
    return null;
  }
}

function remember(key, value) {
  try {
    localStorage.setItem(key, value);
  } catch {
    // private mode: the choice lasts for this page
  }
}

setSplit((remembered("leadsheet.split") ?? (matchMedia("(min-width: 1000px)").matches ? "1" : "0")) === "1");
$("split-btn").onclick = () => {
  const on = !document.body.classList.contains("split");
  setSplit(on);
  remember("leadsheet.split", on ? "1" : "0");
};

$("intro").hidden = remembered("leadsheet.intro") === "0";
$("intro-close").onclick = () => {
  $("intro").hidden = true;
  remember("leadsheet.intro", "0");
};

// ---------- loading a document ----------

function replaceText(text) {
  replacing = true;
  view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text }, selection: { anchor: 0 } });
  replacing = false;
  view.scrollDOM.scrollTo(0, 0);
}

// Swap in another song: stop the old one and offer a way back.
function load(text, name) {
  // While a shared sheet is up, what a load must not destroy is the draft.
  const before = shared ? loadDraft() : { text: editorText(), name: songName };
  endShared();
  stopPlayback();
  views.resetMix();
  songName = name;
  replaceText(text);
  runCheck(text);
  persist();
  previous = before && before.text !== text ? before : null;
  $("restore-btn").hidden = !previous;
}

$("restore-btn").onclick = () => {
  if (!previous) return;
  const { text, name } = previous;
  load(text, name ?? songName);
  extraEl.textContent = "restored";
};

function endShared() {
  shared = false;
  sharedEdited = false;
  $("shared-banner").hidden = true;
  stripFragment();
}

function stripFragment() {
  fromLink = false;
  if (location.hash.startsWith("#ls=")) history.replaceState(null, "", location.pathname + location.search);
}

$("shared-keep").onclick = () => {
  const before = loadDraft();
  endShared();
  persist();
  previous = before;
  $("restore-btn").hidden = !previous;
  extraEl.textContent = "saved as your draft";
};

$("shared-back").onclick = () => {
  if (sharedEdited && !confirm("Discard your edits to the shared sheet?")) return;
  const mine = loadDraft();
  endShared();
  if (mine) load(mine.text, mine.name ?? songName);
  previous = null;
  $("restore-btn").hidden = true;
};

window.addEventListener("hashchange", async () => {
  let text;
  try {
    text = await decodeFragment(location.hash);
  } catch (e) {
    extraEl.textContent = e.message;
    return;
  }
  if (text === null || text === editorText()) return;
  if (shared && sharedEdited && !confirm("Discard your edits to the shared sheet?")) return;
  if (saveTimer) persist();
  const mine = shared ? loadDraft() : { text: editorText(), name: songName };
  stopPlayback();
  views.resetMix();
  shared = mine !== null && mine.text !== text;
  sharedEdited = false;
  if (shared) saveDraft(mine.text, mine.name);
  $("shared-banner").hidden = !shared;
  fromLink = false; // not an edit: keep the fragment through the swap
  songName = songNameFromText(text, "shared");
  replaceText(text);
  fromLink = true;
  runCheck(text);
});

window.addEventListener("pagehide", () => saveTimer && persist());
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState === "hidden" && saveTimer) persist();
});
window.addEventListener("beforeunload", (e) => {
  if (shared && sharedEdited) e.preventDefault();
});

// ---------- files ----------

function compressStatus(res, fileName) {
  const kb = (res.lsBytes / 1024).toFixed(1);
  const ratio = res.naiveBytes / Math.max(1, res.lsBytes);
  let msg = `${fileName}: ${res.notes} notes → ${kb} KB text (${ratio.toFixed(1)}× vs naive)`;
  if (res.tempoSource.kind === "auto-inferred") {
    msg += ` · declared ${res.tempoSource.declaredBpm.toFixed(2)} BPM fit poorly, using inferred ${res.bpm.toFixed(2)}`;
  }
  extraEl.textContent = msg;
}

async function openFile(file) {
  const name = file.name;
  const stem = name.replace(/\.[^.]+$/, "");
  const ext = (name.match(/\.([^.]+)$/)?.[1] ?? "").toLowerCase();
  try {
    if (ext === "mid" || ext === "midi" || ext === "jsonl") {
      const res = JSON.parse(
        ext === "jsonl"
          ? compress_jsonl(await file.text(), stem, undefined, false, false)
          : compress_midi(new Uint8Array(await file.arrayBuffer()), stem, undefined, false, false),
      );
      if (!res.ok) throw new Error(res.error ?? res.diagnostics?.[0]?.message);
      load(res.text, stem);
      compressStatus(res, name);
    } else if (ext === "ls" || ext === "txt") {
      load(await file.text(), stem);
      extraEl.textContent = `opened ${name}`;
    } else if (ext === "sf2" || ext === "sf3" || ext === "dls") {
      sfChip.className = "chip loading";
      sfChip.textContent = `loading ${name}…`;
      player.unlock();
      await player.loadSoundFont(await file.arrayBuffer(), name);
      applyMix();
      sfChip.className = "chip loaded";
      sfChip.textContent = `soundfont: ${name}`;
      extraEl.textContent = `soundfont swapped to ${name}`;
    } else {
      extraEl.textContent = `unsupported file: ${name}`;
    }
  } catch (e) {
    extraEl.textContent = `${name}: ${e.message ?? e}`;
  }
}

$("open-btn").onclick = () => $("file-input").click();
$("file-input").onchange = (e) => {
  if (e.target.files[0]) openFile(e.target.files[0]);
  e.target.value = "";
};

const dropzone = $("dropzone");
const hasFiles = (e) => e.dataTransfer?.types.includes("Files");
let dragDepth = 0;
window.addEventListener("dragenter", (e) => {
  if (!hasFiles(e)) return;
  e.preventDefault();
  dragDepth++;
  dropzone.hidden = false;
});
window.addEventListener("dragleave", (e) => {
  if (!hasFiles(e)) return;
  if (--dragDepth <= 0) {
    dragDepth = 0;
    dropzone.hidden = true;
  }
});
window.addEventListener("dragover", (e) => hasFiles(e) && e.preventDefault());
window.addEventListener(
  "drop",
  (e) => {
    if (!hasFiles(e)) return; // dragging text inside the editor
    e.preventDefault();
    e.stopPropagation();
    dragDepth = 0;
    dropzone.hidden = true;
    const file = e.dataTransfer.files[0];
    if (file) openFile(file);
  },
  true,
);

$("example-sel").onchange = async (e) => {
  const name = e.target.value;
  e.target.selectedIndex = 0;
  try {
    load(await fetchExample(name), name);
    extraEl.textContent = `example: ${name}`;
  } catch (err) {
    extraEl.textContent = `example ${name}: ${err.message}`;
  }
};

// ---------- export / fmt ----------

function download(bytes, filename, type) {
  const url = URL.createObjectURL(new Blob([bytes], { type }));
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

$("dl-ls-btn").onclick = () => {
  const text = editorText();
  download(text, `${songNameFromText(text)}.ls`, "text/plain");
};

$("dl-mid-btn").onclick = () => {
  const text = editorText();
  try {
    download(render(text), `${songNameFromText(text)}.mid`, "audio/midi");
  } catch {
    extraEl.textContent = "render: fix the errors first";
  }
};

$("fmt-btn").onclick = () => {
  try {
    const text = fmt(editorText());
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    runCheck(text);
    extraEl.textContent = "formatted (canonical form)";
  } catch {
    extraEl.textContent = "fmt: fix the errors first";
  }
};

// ---------- share / AI guide ----------

for (const button of document.querySelectorAll("dialog [data-close]")) {
  button.onclick = () => button.closest("dialog").close();
}

async function copy(field, button) {
  const label = button.textContent;
  try {
    await navigator.clipboard.writeText(field.value);
    button.textContent = "Copied ✓";
  } catch {
    field.focus();
    field.select();
    button.textContent = "Select and copy";
  }
  setTimeout(() => (button.textContent = label), 1800);
}

$("share-btn").onclick = async () => {
  try {
    const url = location.origin + location.pathname + location.search + (await encodeFragment(editorText()));
    $("share-url").value = url;
    $("share-note").textContent =
      `${url.length.toLocaleString("en")} characters` +
      (url.length > 8000 ? ". Some apps cut long links; send the .ls file if this one arrives broken." : "");
    $("share-dialog").showModal();
  } catch (e) {
    extraEl.textContent = `share: ${e.message}`;
  }
};
$("share-copy").onclick = () => copy($("share-url"), $("share-copy"));

let formatSpec = null;

async function fillGuide() {
  const field = $("ai-text");
  if (formatSpec === null) {
    field.value = "Loading the format spec…";
    try {
      const resp = await fetch("FORMAT.md");
      if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
      formatSpec = await resp.text();
    } catch (e) {
      field.value = `Could not load the format spec (${e.message}).`;
      return;
    }
  }
  let text =
    "You are writing music in the leadsheet (.ls) format, a compositional text language that compiles to MIDI. " +
    "The full specification follows.\n\n" +
    "When you answer:\n" +
    "- Return one complete .ls file in a single code block, unless asked for a patch.\n" +
    "- Name musical ideas once and reuse them; use `~` drum variants and `:tN` / `:sN` on arrangement entries instead of copying notes, within the limits the spec gives.\n" +
    "- Accidentals are always explicit. Every bar and voice must sum to its meter.\n" +
    "- Keep existing names, comments and structure unless asked to change them.\n" +
    "- If I paste diagnostics, fix those and nothing else.\n\n" +
    "---\n\n" +
    formatSpec;
  if ($("ai-sheet").checked) text += `\n---\n\nThe current sheet:\n\n\`\`\`\n${editorText().trimEnd()}\n\`\`\`\n`;
  field.value = text;
  field.scrollTop = 0;
}

$("ai-btn").onclick = () => {
  $("ai-dialog").showModal();
  fillGuide();
};
$("ai-sheet").onchange = fillGuide;
$("ai-copy").onclick = () => copy($("ai-text"), $("ai-copy"));

// ---------- playback ----------

function fmtTime(s) {
  s = Math.max(0, Math.round(s));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}`;
}

// Loaded audio keeps its own tempo while the source moves on.
const bpmNow = () => playing?.bpm ?? model?.bpm ?? 120;
// Whole ticks: a seek to a bar line must not read back a hair before it.
const toTick = (seconds) => Math.round((seconds * bpmNow() * (model?.ticksPerBeat ?? 960)) / 60);
const toSeconds = (tick) => (tick * 60) / (bpmNow() * (model?.ticksPerBeat ?? 960));
const duration = () => (playing ? player.duration : toSeconds(views.totalTicks));

function updateTransport() {
  const stale = playing && playing.text !== editorText();
  playBtn.textContent = stale ? "▶ update" : "▶ play";
}

function applyMix() {
  if (!model) return;
  const audible = new Map();
  for (const t of model.tracks) {
    audible.set(t.channel, audible.get(t.channel) || views.audible(t.name));
  }
  for (const [channel, on] of audible) player.setMuted(channel, !on);
}

function seekTick(tick) {
  tick = Math.max(0, Math.min(tick, views.totalTicks));
  if (playing) player.seek(Math.min(toSeconds(tick), player.duration));
  else cursor = tick;
  drawPosition(true, playing ? tick : undefined);
}

let drawn = -1;

// `known` covers the moment after a seek, before the sequencer reports it.
function drawPosition(force, known) {
  if (!model || seeking) return;
  const seconds = playing ? player.currentTime : toSeconds(cursor);
  const tick = known ?? (playing ? toTick(seconds) : cursor);
  const live = !!playing && !player.paused && !player.finished;
  const total = duration();
  if (!force && tick === drawn) return;
  drawn = tick;
  seekBar.value = total ? Math.round((1000 * toSeconds(tick)) / total) : 0;
  timeEl.textContent = `${fmtTime(toSeconds(tick))} / ${fmtTime(total)}`;
  views.setPlayhead(tick, live);
  activeNow = playing ? activeLines(tick) : [];
  drawPlayingLines();
}

async function ensureSoundFont() {
  if (player.hasSoundFont) return;
  sfChip.className = "chip loading";
  await player.loadDefaultSoundFont((got, total) => {
    const pct = total ? Math.round((100 * got) / total) : 0;
    sfChip.textContent = total
      ? `GeneralUser GS ${pct}% of ${(total / 1048576).toFixed(0)} MB`
      : `GeneralUser GS ${(got / 1048576).toFixed(1)} MB…`;
  });
  sfChip.className = "chip loaded";
  sfChip.textContent = "soundfont: GeneralUser GS";
}

let loading = 0; // bumped to abandon a play() that a load overtook

async function playCurrent() {
  player.unlock(); // synchronously, while the user gesture is still live (Safari)
  const text = editorText();
  runCheck(text);
  if (!valid) {
    extraEl.textContent = "can't play: fix the errors first";
    return;
  }
  const bytes = render(text);
  const from = playing ? 0 : cursor;
  const ticket = ++loading;
  playBtn.disabled = true;
  try {
    await ensureSoundFont();
    if (ticket !== loading) return;
    await player.play(bytes, `${songNameFromText(text)}.mid`);
    if (ticket !== loading) return player.pause();
    applyMix();
    playing = { text, bpm: model.bpm };
    cursor = 0;
    if (from > 0 && from < views.totalTicks) player.seek(toSeconds(from));
    pauseBtn.disabled = false;
    pauseBtn.textContent = "⏸";
    updateTransport();
  } catch (e) {
    extraEl.textContent = `audio: ${e.message ?? e}`;
    sfChip.className = "chip";
    sfChip.textContent = "soundfont: failed — drop a .sf2";
  } finally {
    playBtn.disabled = false;
  }
}

function stopPlayback() {
  loading++;
  player.pause();
  player.stopNotes();
  playing = null;
  cursor = 0;
  pauseBtn.disabled = true;
  pauseBtn.textContent = "⏸";
  views.roll.scrollLeft = 0;
  views.arrangement.scrollLeft = 0;
  updateTransport();
}

playBtn.onclick = playCurrent;

pauseBtn.onclick = () => {
  if (player.paused || player.finished) player.resume();
  else player.pause();
};

let seeking = false;
seekBar.oninput = () => {
  seeking = true;
  const seconds = (seekBar.value / 1000) * duration();
  timeEl.textContent = `${fmtTime(seconds)} / ${fmtTime(duration())}`;
};
seekBar.onchange = () => {
  seeking = false;
  seekTick(toTick((seekBar.value / 1000) * duration()));
  views.reveal(views.tick);
};

// ---------- start ----------

$("shared-banner").hidden = !shared;
if (linkError) extraEl.textContent = `share link: ${linkError}`;
runCheck(initialDoc);

// console debugging handle
window.__ls = { view: () => view, player, views, model: () => model };

let wasLive = false;
let transportDoc = null;
(function frame() {
  if (playing) {
    const live = !player.paused && !player.finished;
    pauseBtn.textContent = live ? "⏸" : "▶";
    drawPosition(live !== wasLive);
    wasLive = live;
    if (view.state.doc !== transportDoc) {
      transportDoc = view.state.doc;
      updateTransport();
    }
  }
  requestAnimationFrame(frame);
})();
