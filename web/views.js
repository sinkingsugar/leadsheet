// The player pane: arrangement strip, piano roll and mixer, all drawn from
// one `analyze()` model of the compiled sheet.

const PALETTE = ["#6fa8dc", "#d99a6c", "#7fc97f", "#d47fa6", "#c3a6e8", "#e0c36c", "#5fc4bd", "#e08585"];
const DRUM_COLOR = "#aab4c5";

// Note tuple indices (see leadsheet-wasm `analyze`).
export const [PITCH, ONSET, DUR, VEL, ITEM, LINE, STROKES, MASK] = [0, 1, 2, 3, 4, 5, 6, 7];

const GUTTER = 38;
const RULER = 18;
const DRUM_ROW = 9;
const NAMES = ["C", "C♯", "D", "D♯", "E", "F", "F♯", "G", "G♯", "A", "A♯", "B"];

export const pitchName = (p) => `${NAMES[p % 12]}${Math.floor(p / 12) - 1}`;

export function trackColor(model, index) {
  if (model.tracks[index].drums) return DRUM_COLOR;
  const melodicBefore = model.tracks.slice(0, index).filter((t) => !t.drums).length;
  return PALETTE[melodicBefore % PALETTE.length];
}

const el = (tag, props = {}, ...children) => {
  const node = Object.assign(document.createElement(tag), props);
  node.append(...children);
  return node;
};

export class Views {
  model = null;
  tick = 0;
  zoom = 1;
  muted = new Set();
  soloed = new Set();
  selected = null; // {track, note}

  constructor({ onSection, onSeek, onNote, onMix }) {
    Object.assign(this, { onSection, onSeek, onNote, onMix });
    this.arrangement = document.getElementById("arrangement");
    this.arrInfo = document.getElementById("arr-info");
    this.roll = document.getElementById("roll");
    this.spacer = document.getElementById("roll-spacer");
    this.canvas = document.getElementById("roll-canvas");
    this.mixer = document.getElementById("mixer");
    this.roll.addEventListener("scroll", () => this.draw(), { passive: true });
    new ResizeObserver(() => this.layout()).observe(this.roll);
    this.canvas.addEventListener("click", (e) => this.click(e));
    this.canvas.addEventListener("mousemove", (e) => {
      const hit = this.hit(e);
      this.canvas.title = hit ? this.describe(hit) : "";
    });
    document.getElementById("zoom-in").onclick = () => this.setZoom(this.zoom * 1.5);
    document.getElementById("zoom-out").onclick = () => this.setZoom(this.zoom / 1.5);
  }

  // Solo wins over mute.
  audible(name) {
    const soloActive = this.model?.tracks.some((t) => this.soloed.has(t.name));
    return soloActive ? this.soloed.has(name) : !this.muted.has(name);
  }

  setModel(model) {
    this.model = model;
    this.selected = null;
    this.currentSection = null;
    this.buildArrangement();
    this.buildMixer();
    this.layout();
  }

  // Mute and solo belong to a song, not to the page.
  resetMix() {
    this.muted.clear();
    this.soloed.clear();
    if (this.model) this.buildMixer();
  }

  buildArrangement() {
    const { items, bars } = this.model;
    this.arrInfo.textContent = `${bars} bars`;
    this.arrangement.replaceChildren(
      ...items.map((item) => {
        const parts = item.parts.map((p) => p.label).join(" + ") || "rest";
        const title = `${item.label ?? "row"}: ${parts}${item.reps > 1 ? ` ×${item.reps}` : ""}, bar ${item.startBar + 1}`;
        const button = el(
          "button",
          { className: "section", title },
          el("b", { textContent: `${item.label ?? "·"}${item.reps > 1 ? ` ×${item.reps}` : ""}` }),
          el("small", { textContent: parts }),
        );
        button.style.width = `${Math.min(260, Math.max(104, item.bars * 46))}px`;
        button.onclick = () => this.onSection(item);
        return button;
      }),
    );
  }

  buildMixer() {
    this.mixer.replaceChildren(
      ...this.model.tracks.map((track, i) => {
        const swatch = el("span", { className: "swatch" });
        swatch.style.background = trackColor(this.model, i);
        const who = el(
          "span",
          { className: "who" },
          el("span", { textContent: track.name }),
          el("small", { textContent: track.drums ? "drum kit" : track.programName.replaceAll("_", " ") }),
        );
        const toggle = (kind, letter, set) => {
          const button = el("button", { className: kind, textContent: letter });
          button.setAttribute("aria-label", `${kind} ${track.name}`);
          button.setAttribute("aria-pressed", set.has(track.name));
          button.onclick = () => {
            if (!set.delete(track.name)) set.add(track.name);
            button.setAttribute("aria-pressed", set.has(track.name));
            this.shade();
            this.draw();
            this.onMix();
          };
          return button;
        };
        return el("li", {}, swatch, who, toggle("mute", "M", this.muted), toggle("solo", "S", this.soloed));
      }),
    );
    this.shade();
  }

  shade() {
    [...this.mixer.children].forEach((li, i) =>
      li.classList.toggle("silent", !this.audible(this.model.tracks[i].name)),
    );
  }

  get totalTicks() {
    return this.model?.barTicks.at(-1) ?? 0;
  }

  setZoom(zoom) {
    this.zoom = Math.min(6, Math.max(0.25, zoom));
    this.layout();
  }

  layout() {
    const { clientWidth: width, clientHeight: height } = this.roll;
    if (!this.model || !width || !height) return;
    const beats = this.totalTicks / this.model.ticksPerBeat || 1;
    // Fit the song when its beats stay readable, else scroll.
    const fit = (width - GUTTER) / beats;
    this.pxPerTick = (Math.max(fit, 16) * this.zoom) / this.model.ticksPerBeat;
    this.spacer.style.width = `${Math.max(width, GUTTER + this.totalTicks * this.pxPerTick)}px`;

    const drumPitches = new Set();
    let lo = 127;
    let hi = 0;
    for (const track of this.model.tracks) {
      for (const note of track.notes) {
        if (track.drums) drumPitches.add(note[PITCH]);
        else {
          lo = Math.min(lo, note[PITCH]);
          hi = Math.max(hi, note[PITCH]);
        }
      }
    }
    if (lo > hi) [lo, hi] = [60, 72];
    this.lo = lo - 1;
    this.hi = hi + 1;
    this.drumRows = [...drumPitches].sort((a, b) => b - a);
    const drumHeight = this.drumRows.length ? this.drumRows.length * DRUM_ROW + 6 : 0;
    this.drumTop = height - drumHeight;
    this.rowHeight = (this.drumTop - RULER) / (this.hi - this.lo + 1);

    const ratio = window.devicePixelRatio || 1;
    this.width = width;
    this.height = height;
    this.canvas.width = width * ratio;
    this.canvas.height = height * ratio;
    this.canvas.style.width = `${width}px`;
    this.canvas.style.height = `${height}px`;
    this.draw();
  }

  x(tick) {
    return GUTTER + tick * this.pxPerTick - this.roll.scrollLeft;
  }

  noteRect(track, note) {
    const x = this.x(note[ONSET]);
    const w = Math.max(2, note[DUR] * this.pxPerTick - 1);
    if (track.drums) {
      const row = this.drumRows.indexOf(note[PITCH]);
      return { x, y: this.drumTop + 3 + row * DRUM_ROW, w, h: DRUM_ROW - 2 };
    }
    const y = RULER + (this.hi - note[PITCH]) * this.rowHeight;
    return { x, y, w, h: Math.max(2, this.rowHeight - 1) };
  }

  draw() {
    if (!this.model || !this.width) return;
    const ctx = this.canvas.getContext("2d");
    const ratio = window.devicePixelRatio || 1;
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, this.width, this.height);
    const { barTicks, ticksPerBeat, tracks, items } = this.model;

    // black-key rows
    ctx.fillStyle = "#0a1422";
    for (let p = this.lo; p <= this.hi; p++) {
      if ([1, 3, 6, 8, 10].includes(p % 12)) {
        ctx.fillRect(GUTTER, RULER + (this.hi - p) * this.rowHeight, this.width, this.rowHeight);
      }
    }
    // beats and bars
    ctx.font = "10px ui-monospace, Menlo, monospace";
    ctx.textBaseline = "middle";
    let lastLabel = -100;
    for (let bar = 0; bar < barTicks.length; bar++) {
      const x = this.x(barTicks[bar]);
      if (bar + 1 < barTicks.length) {
        ctx.fillStyle = "#16243a";
        for (let t = barTicks[bar] + ticksPerBeat; t < barTicks[bar + 1]; t += ticksPerBeat) {
          const bx = this.x(t);
          if (bx >= GUTTER && bx <= this.width) ctx.fillRect(bx, RULER, 1, this.height);
        }
      }
      if (x < GUTTER || x > this.width) continue;
      ctx.fillStyle = "#2b3e5e";
      ctx.fillRect(x, 0, 1, this.height);
      if (bar + 1 < barTicks.length && x - lastLabel > 26) {
        ctx.fillStyle = "#8b96a6";
        ctx.fillText(String(bar + 1), x + 4, RULER / 2);
        lastLabel = x;
      }
    }
    ctx.fillStyle = "#d99a6c";
    for (const item of items) {
      const x = this.x(barTicks[item.startBar] ?? 0);
      if (x >= GUTTER && x <= this.width) ctx.fillRect(x, 0, 2, RULER);
    }
    if (this.drumRows.length) {
      ctx.fillStyle = "#24344f";
      ctx.fillRect(0, this.drumTop, this.width, 1);
    }

    // notes
    tracks.forEach((track, i) => {
      const color = trackColor(this.model, i);
      const dim = this.audible(track.name) ? 1 : 0.14;
      for (const note of track.notes) {
        const r = this.noteRect(track, note);
        if (r.x + r.w < GUTTER || r.x > this.width) continue;
        const sounding = note[ONSET] <= this.tick && this.tick < note[ONSET] + note[DUR] && this.live;
        ctx.globalAlpha = dim * (sounding ? 1 : 0.35 + (0.6 * note[VEL]) / 127);
        ctx.fillStyle = sounding ? "#fff6e6" : color;
        if (track.drums && note[STROKES] > 1) {
          const step = note[DUR] / note[STROKES];
          for (let k = 0; k < note[STROKES]; k++) {
            if (!(note[MASK] & (1 << k))) continue;
            ctx.fillRect(r.x + k * step * this.pxPerTick, r.y, Math.max(1, step * this.pxPerTick - 1), r.h);
          }
        } else {
          ctx.fillRect(r.x, r.y, r.w, r.h);
        }
        if (this.selected?.note === note) {
          ctx.globalAlpha = 1;
          ctx.strokeStyle = "#ffffff";
          ctx.strokeRect(r.x - 1, r.y - 1, r.w + 2, r.h + 2);
        }
      }
    });
    ctx.globalAlpha = 1;

    // playhead
    const px = this.x(this.tick);
    if (px >= GUTTER && px <= this.width) {
      ctx.fillStyle = "#fff6e6";
      ctx.fillRect(px, 0, 1.5, this.height);
    }

    // gutter
    ctx.fillStyle = "#101d31";
    ctx.fillRect(0, 0, GUTTER, this.height);
    ctx.fillStyle = "#8b96a6";
    for (let p = this.lo; p <= this.hi; p++) {
      if (p % 12 === 0) ctx.fillText(pitchName(p), 6, RULER + (this.hi - p + 0.5) * this.rowHeight);
    }
    if (this.drumRows.length) ctx.fillText("kit", 6, this.drumTop + (this.height - this.drumTop) / 2);
  }

  // Move the playhead. `live` = audio is running: light sounding notes and
  // keep the playhead on screen.
  setPlayhead(tick, live) {
    if (!this.model) return;
    this.tick = tick;
    this.live = live;
    let bar = 0;
    while (bar + 2 < this.model.barTicks.length && this.model.barTicks[bar + 1] <= tick) bar++;
    const section = this.model.items.findLastIndex((i) => bar >= i.startBar && bar < i.startBar + i.bars);
    if (section !== this.currentSection) {
      this.currentSection = section;
      [...this.arrangement.children].forEach((b, i) => b.classList.toggle("current", i === section));
      const button = this.arrangement.children[section];
      if (live && button) {
        this.arrangement.scrollLeft =
          button.offsetLeft - this.arrangement.offsetLeft - this.arrangement.clientWidth / 3;
      }
    }
    if (live && this.width) {
      const x = this.x(tick);
      if (x < GUTTER || x > this.width - 24) this.roll.scrollLeft += x - GUTTER - 8;
    }
    this.draw();
  }

  // Bring a tick into view (after a seek from outside the roll).
  reveal(tick) {
    if (!this.width) return;
    const x = this.x(tick);
    if (x < GUTTER || x > this.width - 24) this.roll.scrollLeft += x - GUTTER - 8;
  }

  hit(event) {
    if (!this.model) return null;
    const box = this.canvas.getBoundingClientRect();
    const px = event.clientX - box.left;
    const py = event.clientY - box.top;
    if (px < GUTTER || py < RULER) return null;
    // Fingers need slack; the nearest note within it wins.
    const slack = matchMedia("(pointer: coarse)").matches ? 9 : 2;
    let best = null;
    let bestDistance = slack;
    this.model.tracks.forEach((track, i) => {
      if (!this.audible(track.name)) return;
      for (const note of track.notes) {
        const r = this.noteRect(track, note);
        const distance = Math.hypot(Math.max(r.x - px, 0, px - r.x - r.w), Math.max(r.y - py, 0, py - r.y - r.h));
        if (distance <= bestDistance) {
          best = { track: i, note };
          bestDistance = distance;
        }
      }
    });
    return best;
  }

  describe({ track, note }) {
    const t = this.model.tracks[track];
    const what = t.drums ? (t.lanes[note[PITCH]] ?? `d${note[PITCH]}`) : pitchName(note[PITCH]);
    const bar = this.model.barTicks.findLastIndex((b) => b <= note[ONSET]) + 1;
    return `${what} · ${t.name} · bar ${bar} · line ${note[LINE]}`;
  }

  click(event) {
    const hit = this.hit(event);
    this.selected = hit;
    this.draw();
    if (hit) {
      this.onNote(hit, this.describe(hit));
    } else {
      const px = event.clientX - this.canvas.getBoundingClientRect().left;
      if (px >= GUTTER) this.onSeek((px - GUTTER + this.roll.scrollLeft) / this.pxPerTick);
    }
  }
}
