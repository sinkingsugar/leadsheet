# Lookup stress: numbered vs named — 2026-12-25

## Results

**Tie on exact music and structure, 4/4 each.** All eight stopped normally at 24 bars, 3 tracks and 463 notes, zero diagnostics or warnings, no missing or extra events. Values are prompt / completion tokens and wall seconds. Source alone: 437 numbered, 428 named.

| Edit | Numbered | s | Named | s |
|---|---:|---:|---:|---:|
| Hat exception | 1137 / 4941 | 149.997 | 1128 / 4997 | 158.596 |
| Reed exception | 1137 / 4158 | 131.512 | 1128 / 4965 | 139.749 |
| Hat family | 1136 / 4489 | 114.099 | 1127 / 3858 | 104.244 |
| Shared low | 1135 / 5369 | 151.456 | 1126 / 4582 | 129.913 |
| Total | 4545 / 18957 | 547.064 | 4509 / 18402 | 532.502 |

Names saved 591 of 23,502 total tokens (2.5%) and 14.562 s (2.7%) here. Both one-offs actually cost more with names (+845 tokens combined); shared edits cost less (−1436). No observed lookup failures to improve on. One model, one score, one sample per cell and shared GPU load: don't infer a speed or accuracy advantage. Keep spelling provisional. Next test unrelated scores with larger libraries, ambiguous near-neighbors and a commented numeric arm.

Local evidence: `target.nosync/names-ab-v1/`, `target.nosync/names-ab-server2.log` (RTX 4090). First full-offload startup failed allocating KV cache before inference; waited for free VRAM and launched unchanged. Verified all eight saved prompts against the freeze and rescored all outputs. Offline checks: Rust 200 passed, 1 ignored; Python 18 passed; eval 18/18; five corpus sources check and fmt byte-identical; core and wrapper wasm builds passed.

## Design

One original [24-bar fixture](tide.ls), 13 one-bar definitions, three tracks, 11 rows, similar melodies and two drum families including a depth-two inheritance chain. Four independent whole-score edits of that same source, not four independent songs. The [runner](../names_ab.py) substitutes P1…P13 in definition order for the control. No comments, no hints in the requests naming the target IDs. Both arms get the **same** new repo-only [guide](guide.md), with a named example and numbered mapping. This isolates source spelling under that particular guide, not guide quality or generic names versus numbered IDs plus comments. Neither v1 nor the host skill is an arm.

[Freeze](plan.sha256) before generation: ordered prompt bytes, targets and starting graphs, hashes of runner, capture, adapter, paired oracle and bridge source. Alternating numbered-first / named-first. One greedy turn per cell, temperature 0, seed 17, cache_prompt false, completion cap 8192, HTTP/process timeout 290/300 s, no feedback, extraction or retry. Adapter wall time includes local startup, tokenizing the source and chat, not scoring or server startup. Report server prompt and completion tokens including non-visible generation; source alone retokenized without specials.

* Verify equal inputs and fmt roundtrips. Targets change exactly one event per specified bar, by tick and GM pitch, **not** by ID. Last closed → open at cell offset 14 of bar 11; final reed G → A in bar 20; first closed → open at offset 2 in bars 1–4, 9–14 and 19–24; final low F → G in bars 8, 13, 14 and 23. [Controls](../test_names_ab.py) implement all four edits separately.
* Exact = ordered track names/programs, hundredth BPM, bar count, straight 4/4 at 960 PPQ and full note multiset (track, onset, duration, pitch, velocity). The existing projection excludes swing, overrides, automation and rolls. Not MIDI byte equality or `diff`. Record `check --json` separately, including warnings. Empty answer = miss, validity unknown.
* Structure is independent: compare AST definition ID/order, track, base and length plus row labels, ordered stacks and repeats. Local tasks require a new same-style one-bar variant of the active part (any insertion point and fresh spelling), and only the necessary three-way split with label on first slice. No direct-bar substitutions. Not a byte, comment, lane minimality or body equality test.

## Reproduction

Use existing local files: stock Muse-Glimmer-1.5-30B-INT4-Q4_K.gguf SHA256 `ded20b3bb3e98b9872a53e6e4c59b4b2e4c77d793c9559ac5c534d415addeb91`, llama.cpp-stitch `715f34207`. From repo root:

```sh
export CARGO_TARGET_DIR="$PWD/target.nosync"
cargo build --locked --offline -p leadsheet-cli
cargo build --locked --offline -p leadsheet-cli --example bench_events
cargo test --locked --offline
cargo build --locked --offline -p leadsheet-core -p leadsheet-wasm --target wasm32-unknown-unknown
target.nosync/debug/leadsheet eval eval
for f in corpus/*.ls; do target.nosync/debug/leadsheet check "$f" && target.nosync/debug/examples/bench_events --fmt < "$f" | cmp - "$f" || exit 1; done
python3 -B -m unittest discover -s bench
python3 -B bench/names_ab.py | diff - bench/names/plan.sha256
sha256sum "$GGUF"
# Dedicated terminal, free loopback port, Ctrl-C your own server after the trial
"$SERVER" --offline --host 127.0.0.1 --port 18592 --no-webui -m "$GGUF" \
  -c 12288 -np 1 --reasoning off --no-context-shift -ngl all --fit off
# Another terminal; fresh output directory
python3 -B bench/names_ab.py --out target.nosync/names-replay
```

Inspect all eight `report.json` rows and per-cell prompt, stdout, stderr and output.ls when present. A completed runner need not mean successful calls.
