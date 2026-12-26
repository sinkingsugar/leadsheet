<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="logo/leadsheet-mark-dark.svg">
    <img src="logo/leadsheet-mark.svg" alt="leadsheet" width="260">
  </picture>
</p>

# leadsheet

**A compositional language for music, written and edited by humans and AI agents.**

Name a musical idea once, schedule it, vary it, transpose it, stretch it.
`.ls` is the source; MIDI is a compile target. The compiler also goes the
other way, turning multitrack MIDI into `.ls`, but that is one way in, not
the point of the language.

**[Try it in your browser →](https://sinkingsugar.github.io/leadsheet/)**

## One motif, nine bars

```
song: lantern  tempo: 104.00  meter: 4/4  key: Am  grid: 1/16
instruments: lead:73 bass:33 drums:kit

// most of the tune grows from this bar
motif  lead | A2 c2 e4 d2 c2 A4 |
root   bass | A,,8 E,,8 |
groove drums
  K |X... .... x.x. ....|
  S |.... x... .... x...|
  h |x.x. x.x. x.x. x.x.|
fill   drums ~groove
  S |.... x... ..o. x.xx|

arrangement:
  intro: [motif+root]
  verse: [motif+root+groove] x3
  turn: [motif+root+fill]
  lift: [motif:t12+root+groove] x2
  outro: [motif:t-12:s2+root:s2]
```

Save it as `lantern.ls`, then:

```sh
cargo install --locked --path leadsheet-cli    # from a checkout; installs `leadsheet`
leadsheet check  lantern.ls
leadsheet render lantern.ls -o lantern.mid
```

- **Named patterns** (`motif`, `root`, `groove`) are the vocabulary;
  `arrangement:` is the form. Each row stacks parts with `+` and repeats
  with `xN`.
- **Variant:** `fill ~groove` inherits the kick and hat and rewrites only
  the snare lane.
- **`:t12`** plays this one use of `motif` an octave up. **`:t-12:s2`**
  plays it an octave down at half speed, over two bars. Neither changes the
  definition.

### Small edits, explicit scope

- **Change it everywhere:** edit the `motif` line. All five rows that use
  it follow, transformed uses included.
- **Change one place:** add a part above `arrangement:` and point one row
  at it.

  ```
  answer lead | A2 c2 e4 g2 e2 A4 |
  ```

  ```
    turn: [answer+root+fill]
  ```

  `leadsheet diff before.ls after.ls` then reports the new definition and
  the changed row.

Transforms are **provisional and opt-in**: integer semitones (`:t`) and
integer time stretch 2–16 (`:s`), on arrangement entries, melodic notation
only (no drums, `*` chord patterns, automation or ties). Older compilers
reject named patterns and suffixes. The exact rules are in
[FORMAT.md](FORMAT.md#pattern-transformations-provisional-opt-in).

## What the language has

- **Melody** with explicit accidentals (nothing is inherited from the key),
  voices, chords, fractional durations and tuplets.
- **Chord patterns** (`keys*`), one column per beat, and **drum lanes** with
  accents, ghosts, rolls and tuplet groups.
- **Form:** named or numbered patterns, drum variants, arrangement rows,
  direct bars (`b9 lead | ... |`), per-bar meter overrides.
- **Expression:** dynamics, accents, swing, and
  [keyframed automation](FORMAT.md#automation) (CCs, pitch bend, NRPN and
  more). Microtiming is not represented.
- **Durable `//` comments** that survive formatting.

[FORMAT.md](FORMAT.md) is the full specification, written to be pasted into
a model's context next to a song.

## Quickstart

**No install:** the [playground](https://sinkingsugar.github.io/leadsheet/)
runs the compiler as WASM in your browser. Edit the source with diagnostics in
the editor, and hear it with a GM soundfont alongside its arrangement, piano
roll and mixer. Drop a `.mid` to bring one in, share a sheet as a link (it
travels in the URL fragment), or copy the authoring instructions for a model.
Your draft is saved in the browser.

**CLI** (Rust, installed as above):

```sh
# Bring in existing music (MIDI or MuScriptor jsonl); optional
leadsheet compress  song.mid -o song.ls

# Write or edit, by hand or with an agent given FORMAT.md + the file
cp song.ls original.ls
leadsheet check     song.ls --json        # structured diagnostics to repair from
leadsheet fmt       song.ls               # canonical form, in place
leadsheet diff      original.ls song.ls   # musical changes; exits 1 if any

# Listen
leadsheet render    song.ls -o back.mid
fluidsynth -ni -F out.wav -r 44100 your_soundfont.sf2 back.mid
```

Also `leadsheet roundtrip song.mid` (note F1 and size report) and
`leadsheet inspect song.mid [--harmony]` (inferred tempo, key, meter,
roman-numeral view).

A valid file can still contain the wrong note, so check what changed, not
only that it compiles.

## Using it from Stitch

Stitch, a local-first agent orchestrator, ships a `leadsheet` skill: the
agent writes `.ls`, validates it, and shows an app with the WASM compiler, a
MIDI player and a bundled GM soundfont, all working offline.

Three things are separate, and can be at different versions:

| | What it is |
|---|---|
| [FORMAT.md](FORMAT.md) | This repository's spec, including named patterns and provisional transforms |
| Stitch's shipped skill and compiler | Bundled with the Stitch build. The skill checked on 2026-12-26 does not document named patterns or transforms; do not assume the bundled compiler accepts them |
| [Candidate authoring guide](bench/authoring/v1.md) | A shorter, experimental replacement for part of the shipped skill. Not shipped, and it does not cover named patterns or transforms |

For vNext features, use this repository's CLI or the playground.

## What has been measured

Small local experiments on one model, Muse Glimmer 1.5 30B INT4, one sample
per cell. They support token savings on these tasks, not general accuracy,
efficiency or musical quality.

| Experiment | Result | Scope |
|---|---|---|
| [Transforms vs writing the notes out](VNEXT.md#approved-transform-prototype--2026-12-25) | 4,351 vs 7,078 total tokens (38.5% fewer); 3/3 exact in both arms | 3 tiny matched one-track append tasks, same short guide per pair |
| [Candidate guide vs shipped skill excerpt](bench/authoring/README.md) | 24.7% fewer total tokens over 6 edits (22,551 vs 29,955); all exact in both arms | The edits were known when the guide was written: regressions, not unseen tests |
| [Same guides, one new composition](bench/authoring/README.md#follow-up-composition-pair-at-12288-completion-cap) | 5,809 vs 8,083 tokens (28.1% fewer); both pass 7/7 objective checks | One brief; both guides truncated in the first run at a 4,096-token cap |
| [Named vs numbered patterns](bench/names/README.md) | 4/4 exact both; 2.5% fewer total tokens with names | No demonstrated lookup benefit |
| [`.ls` vs a plain event list](bench/REPORT.md) | **No accuracy advantage shown**; `.ls` source is smaller, and patches are smaller for repeated edits but larger for one-off ones | Historical first pilot, predates names and transforms |

The last study also found guidance matters: the local model passed 0/4
full-file `.ls` edits without it and 4/4 with the shipped skill. There is no
comparison yet with ABC, Python MIDI code or other music DSLs.

## Compiler guarantees

- **Canonical emission:** `emit(parse(emit(q))) == emit(q)`, byte for byte,
  property-tested (the generators do not yet produce transforms).
- **Authored structure survives `fmt`:** names, variants, rows, labels,
  direct bars and transform suffixes stay as references; nothing is
  flattened.
- **Honest chord names:** `compress` names a voicing only when the name
  reconstructs the exact pitches.
- **Diagnostics:** `check --json` returns codes, locations and suggestions.
  The parser is bounded and fuzz-tested.
- **Roundtrip oracle:** note F1 on instrument, pitch and onset (within a
  grid cell). The four MIDI files in [`corpus/`](corpus/) measured ≥ 0.9991
  in the [benchmark report](bench/REPORT.md#2-compiler-evidence); their
  `compress` output is byte-locked by tests.

`compress` also infers tempo, downbeat, meter (4/4, 3/4, 6/8) and key when
the file's declarations are missing or fit the onsets poorly. It quantizes
to the format's grid, so it is not a lossless MIDI archive. Text size on the
corpus was 3.2× to 20.2× smaller than the oracle's verbose event-list
estimate, depending on repetition.

## Scope and layout

`leadsheet` is the compiler and semantic IR for music as text, not a DAW or
an audio engine. The Rust workspace has `leadsheet-core` (parser, `Document`
AST, quantization, render, diff), `leadsheet-cli` and `leadsheet-wasm`; the
playground is in [`web/`](web/). `cargo test` runs the suite.

The format is still evolving. [VNEXT.md](VNEXT.md) has the design notes,
release gates and Rust API breaks; [PLAN.md](PLAN.md) has the scope charter.

Text notation for music is old: `.ls` borrows spelling from ABC and tracker
drum grids.

## License

[BSD-3-Clause](LICENSE).
