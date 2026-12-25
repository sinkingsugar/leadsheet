# Leadsheet benchmark report: the first model pilot

> **Historical snapshot.** This report predates named patterns, unused-pattern
> warnings and pattern transforms (see [VNEXT](../VNEXT.md)). Its statements
> about the tree, test counts and the language describe the snapshot below, not
> the current checkout.

Status as of 2026-12-25, measured on the tree at commit `4a9d9a4` plus the
benchmark code in `bench/` and `leadsheet-cli/examples/bench_events.rs`. The
compiler and the `.ls` language were not changed for the pilot itself.

## Summary

- **The compiler holds up.** Rust tests pass and the four MIDI corpus files
  roundtrip at note F1 ≥ 0.9991.
- **The benchmark pipeline works.** There is an isolated-prompt runner and a
  matched-edit oracle that compares exact musical events.
- **A small pilot ran** on seven models. Two cloud models (DeepSeek Flash,
  GPT-6.1 Terra) passed all four patch trials in both formats. Smaller models
  mostly failed, more often on `.ls` than on a plain event list.
- **No accuracy advantage for `.ls` has been shown.** In no comparison here did
  `.ls` pass more trials than the event list. What `.ls` did show is smaller
  source (2.1×–4.4× by Glimmer's tokenizer) and smaller patches when an edit
  applies to every repeat of a pattern.
- **The pilot is complete; the competitive question is open.** There is no
  comparison with ABC, Python MIDI code or another modern music DSL, no
  length-scaling study, no repeated trials and no compile-and-repair loop.

These are n=1 trials on one or two three-bar pieces. Read them as observations
and pipeline validation, not as a ranking of models or formats.

## 1. What is being measured, and what is not

Three kinds of evidence appear below. They are not interchangeable.

| Kind | What it shows | What it does not show |
|---|---|---|
| Rust tests and roundtrip oracle | The compiler preserves notes | Anything about models |
| Scripted and toy controls | The benchmark scores what it should | Model or format quality |
| Model trials | What a model did on a given frozen prompt | General capability or format superiority |

## 2. Compiler evidence

Rerun on 2026-12-25 for this report:

- `cargo test`: 189 passed, 0 failed, 1 ignored.
- `leadsheet eval eval`: all 18 checks pass on the **committed known-good
  sample outputs** of the six fixtures. This tests the harness, not a model.
- `leadsheet roundtrip` on the corpus (note F1 on instrument/pitch/onset):

| Corpus file | Notes in → matched | F1 | Text size vs verbose naive event list |
|---|---:|---:|---:|
| `dynamics.mid` | 32 → 32 | 1.0000 | 3.2× smaller |
| `matrix-excerpt.mid` | 574 → 573 | 0.9991 | 6.8× smaller |
| `pop.mid` | 756 → 756 | 1.0000 | 20.2× smaller |
| `waltz.mid` | 240 → 240 | 1.0000 | 16.4× smaller |

The "naive event list" behind the size column is the roundtrip command's own
estimate. It is **not** the compact event-list baseline used in the model
trials, so these ratios must not be quoted against it.

## 3. Benchmark tooling

- [`run.py`](run.py): sends each `eval/` task as one isolated prompt to any
  adapter executable, captures the raw response, then scores a fresh copy with
  `leadsheet check` and `leadsheet eval`. No reference answers are visible to
  the model. Its constraints are proxies (for example, any drum change can
  satisfy `track_changed`).
- [`paired.py`](paired.py): the strict oracle. The same music is given as `.ls`
  or as a plain MIDI note event list (track, onset, duration, pitch, velocity at
  960 PPQ). Both answers are projected to the same multiset of events and must
  match the target exactly, including header and track declarations. A missing,
  extra or collaterally changed note fails.
- [`patch.py`](patch.py): the same oracle, but the model returns 1–4 exact
  substring replacements (at most 160 bytes of old text and 240 of new).

Controls, none of which is model-quality evidence:

| Control | Result | Purpose |
|---|---|---|
| Offline test double on `run.py` | 1/5 pass, 4/5 valid (expected) | Failures are detected |
| Scripted positive control on `paired.py` | 4/4 pass (expected) | Correct edits are accepted |
| SmolLM2-135M, two `run.py` tasks | 0/2 pass, 0/2 valid | End-to-end smoke test |
| Python tests in `bench/` | 14 pass | Includes wrong-but-valid mutations |

The five-task `run.py` suite has **not** been run against a capable model.

## 4. Test material

The frozen pilot uses two original three-bar pieces:
[`repeated.ls`](heldout/repeated.ls) and
[`nonrepeated.ls`](heldout/nonrepeated.ls). Source sizes:

| Piece | `.ls` bytes | Event bytes | `.ls` tokens | Event tokens |
|---|---:|---:|---:|---:|
| Repeated | 259 | 995 | 121 | 528 |
| Nonrepeated | 500 | 886 | 224 | 467 |

Bytes are raw UTF-8. Tokens are the score alone, counted with the Glimmer
tokenizer; other models tokenize differently. The repeated piece favors `.ls`
for length, while an expanded event list makes an isolated edit easy.

## 5. Full-score editing: Glimmer 1.5 30B (local)

Model: Muse-Glimmer-1.5-30B-INT4-Q4_K, run locally, greedy, seed 17, 8192
context, 4096-token completion cap, one call per cell, no retry or compiler
feedback. Each arm has four edits (two pieces × open one hi-hat or transpose
the lead). Exact settings and hashes are in [PILOT](heldout/PILOT.md) and
[FOLLOWUP](heldout/FOLLOWUP.md).

The three `.ls` arms differ only in the guidance prepended to the prompt: none
(`v1`), a section of [`FORMAT.md`](../FORMAT.md), or the authoring sections of
the Leadsheet skill shipped with Stitch.

| Arm | Exact | Valid / assessed | Truncated | Prompt tokens | Completion tokens | Total | Summed wall time |
|---|---:|---:|---:|---:|---:|---:|---:|
| `.ls` v1 | 0/4 | 1/3 | 1 | 1524 | 12276 | 13800 | 331 s |
| `.ls` + FORMAT | 3/4 | 4/4 | 0 | 13340 | 8018 | 21358 | 209 s |
| `.ls` + skill | 4/4 | 4/4 | 0 | 6844 | 12693 | 19537 | 324 s |
| Events v1 | 4/4 | 4/4 | 0 | 2828 | 7990 | 10818 | 207 s |
| Events + reference (FORMAT run) | 4/4 | 4/4 | 0 | 3216 | 7685 | 10901 | 201 s |
| Events + reference (skill run) | 4/4 | 4/4 | 0 | 3216 | 7685 | 10901 | 213 s |

| Piece / task | `.ls` v1 | `.ls` + FORMAT | `.ls` + skill | Events (all three runs) |
|---|---|---|---|---|
| Repeated, hi-hat | invalid arrangement row | valid, open hit 240 ticks early | pass | pass |
| Repeated, transpose | invalid accidental | pass | pass | pass |
| Nonrepeated, hi-hat | closed hat ghosted, not opened | pass | pass | pass |
| Nonrepeated, transpose | hit token cap, no answer | pass | pass | pass |

- `v1` was frozen before inference. The FORMAT and skill arms were run after
  seeing `v1`, so they are **exploratory**, not held-out results. Guidance was
  not selected or tailored per task.
- Without guidance, `.ls` cut prompt tokens by 46% but used more tokens in total
  and passed nothing. With guidance it passed more, and the guidance costs about
  2954 (FORMAT) or 1330 (skill) extra tokens on every call, against 97 for the
  event reference.
- Completion tokens are the server's total, including output not visible in the
  answer. Reasoning was requested off; no separate breakdown is available.
- The two follow-up runs of the event arm produced identical token counts, but
  wall time differed. Wall time includes the adapter process.

## 6. Incremental patches: seven models

One piece (`repeated`), two edits: open the final closed hi-hat in bar 2 only
("one"), or in all three bars ("all"). Every model got the same four frozen
prompts, which include the format guidance (the skill sections for `.ls`, the
event reference for events). One attempt per cell. The protocol is described in
[PATCH](heldout/PATCH.md).

Glimmer ran locally through `patch.py`. The other six ran on 2026-12-25 through
Stitch, each prompt as the only user message of a fresh tools-off thread, scored
by the same patch and oracle code. Qwen and Gemma were reached through
OpenRouter; DeepSeek and Terra through their providers' integrations.

### Exact passes

| Model | `.ls` one | `.ls` all | Events one | Events all | `.ls` | Events |
|---|---|---|---|---|---:|---:|
| Glimmer 1.5 30B INT4 (local) | fail | pass | pass | pass | 1/2 | 2/2 |
| Qwen 3.5 9B | fail | fail | fail | fail (no answer) | 0/2 | 0/2 |
| Gemma 3 12B | fail | fail | fail | fail | 0/2 | 0/2 |
| Gemma 4 31B | fail | fail | fail | fail | 0/2 | 0/2 |
| Qwen 4 35B-A3B | fail | fail | pass | pass | 0/2 | 2/2 |
| DeepSeek Flash | pass | pass | pass | pass | 2/2 | 2/2 |
| GPT-6.1 Terra | pass | pass | pass | pass | 2/2 | 2/2 |

Qwen 3.5 9B and Gemma 3 12B were the first cloud trials; Qwen 4 and Gemma 4 were
run afterwards as newer small models. All are listed.

### How the failures happened

| Model | Trial | What happened |
|---|---|---|
| Glimmer | `.ls` one | Reached the 4096-token cap; no patch |
| Qwen 3.5 9B | `.ls` one | Markdown fence; without it, an anchor was missing or ambiguous |
| Qwen 3.5 9B | `.ls` all | Invalid drum-lane character `O` |
| Qwen 3.5 9B | events one | Valid, but edited an early bar 1 hat, not the final hat of bar 2 |
| Qwen 3.5 9B | events all | Cancelled after about 570 s with no response |
| Gemma 3 12B | all four | Markdown fences; without them: ambiguous anchor (both "one" trials), overlapping spans (`.ls` all), too many replacements (events all) |
| Gemma 4 31B | `.ls` one, all | Fenced; without the fence, invalid drum-lane character `O` |
| Gemma 4 31B | events one, all | Changed the wrong events (events one was also fenced) |
| Qwen 4 35B-A3B | `.ls` one | Fenced; without the fence, changed all three bars instead of bar 2 |
| Qwen 4 35B-A3B | `.ls` all | Missing closing `\|` in a lane |

The protocol forbids Markdown, so fenced answers fail. Each was also rescored
with the fence removed, as a diagnostic: **no result turned into a pass**. In
`.ls`, `O` is the name of the open-hat *lane*, not a cell character; several
models confused the two.

### Patch size, usage and time

Cells are in the order `.ls` one / `.ls` all / events one / events all.

| Model | Visible patch | Input tokens | Output tokens | Wall seconds | Recorded cost (4 calls) |
|---|---|---|---|---|---|
| Glimmer (local) | — / 42 / 26 / 74 **tokens** | 1736 / 1743 / 911 / 918 | 4096 / 2912 / 1503 / 1694 | 104.9 / 72.4 / 37.3 / 41.2 | not measured |
| Qwen 3.5 9B | 228 / 20 / 48 / — bytes | 1714 / 1721 / 1060 / — | 32466 / 16473 / 17149 / — | 214.8 / 91.7 / 99.6 / 569.8 | $0.0106 together with Gemma 3, excluding the cancelled call |
| Gemma 3 12B | 50 / 125 / 172 / 236 bytes | 1702 / 1709 / 1031 / 1038 | 26 / 69 / 143 / 195 | 2.5 / 9.7 / 16.4 / 15.1 | (see above) |
| Gemma 4 31B | 36 / 36 / 66 / 158 bytes | 1707 / 1713 / 1035 / 1042 | 20 / 20 / 47 / 118 | 0.8 / 0.5 / 0.7 / 1.1 | $0.0021 together with Qwen 4 |
| Qwen 4 35B-A3B | 68 / 82 / 49 / 147 bytes | 1726 / 1733 / 1072 / 1079 | 1378 / 1764 / 424 / 781 | 7.0 / 3.4 / 1.6 / 1.6 | (see above) |
| DeepSeek Flash | 162 / 86 / 49 / 151 bytes | 1652 / 251 / 810 / 177 | 1841 / 721 / 296 / 572 | 7.2 / 4.0 / 1.4 / 2.6 | not priced in records |
| GPT-6.1 Terra | 162 / 86 / 49 / 147 bytes | 1621 / 1628 / 781 / 788 | 166 / 67 / 30 / 80 | 4.5 / 2.7 / 1.4 / 2.6 | not priced in records |

- Glimmer's patch column is tokens; the others are bytes. Do not compare them.
- Across the models that answered correctly, the `.ls` patch was **smaller for
  the repeated edit** (Glimmer 42 vs 74 tokens; DeepSeek 86 vs 151 bytes;
  Terra 86 vs 147 bytes), because one pattern change covers three bars. It was
  **larger for the single edit** (DeepSeek and Terra 162 vs 49 bytes), which
  needs a pattern variant and an arrangement change.
- A smaller patch did not mean less generation: output tokens often dwarf the
  visible answer, and `.ls` prompts with the skill are longer than event
  prompts.

### Caching and latency caveats

- Glimmer reported cached prompt tokens of 0/1736, 1219/1743, 145/911 and
  879/918, in the run's fixed order. Cache warmth differs between cells.
- For cloud calls, caching was not recorded. DeepSeek's much smaller input
  counts in two cells look like uncached tokens only, but that is an inference;
  do not use its input column to compare formats.
- Sampling, seed, reasoning effort and any provider-side context were not
  controlled or recorded for cloud trials. Output budgets were not matched to
  Glimmer's cap.
- Cloud wall time is from thread creation to the thread's report, including
  harness and network overhead. Local wall time includes adapter and tokenizer
  calls. Neither is inference latency.
- One setup attempt was cancelled before the Qwen/Gemma run because the thread
  picked up project context; it is excluded from all numbers.

## 7. Composition demos (qualitative, not benchmark trials)

A frontier-model agent in Stitch, with the Leadsheet skill, also composed two
original pieces directly in `.ls`:

| Piece | Length | Tracks | Notes | Character |
|---|---:|---:|---:|---|
| *Afterimage* | 8 bars, 104 BPM | 4 | 253 | E minor guitar riff with bass, drums, clean second guitar |
| *Undertow* | 20 bars, 82 BPM | 7 | 508 | D minor, quiet piano opening to drop-D breakdown and back |

Both validate and render, in Stitch's bundled player and again with this
checkout's CLI. The agent edited the source mechanically before showing it
(removing a line in *Afterimage*, and spaces inside chord brackets in
*Undertow*), so these are not first-pass validity results. There was no
baseline, blind rating or preservation check. The sources are not committed to
this repository, so a reader cannot reproduce these two from the checkout.

They show that a capable agent can produce complete multitrack pieces in the
format. They do not show that it composes better in `.ls` than otherwise.

## 8. What this means in practice

- **Give the model the format guidance.** Without it, Glimmer passed 0/4; with
  the skill, 4/4. A skill or spec is part of using `.ls`, and its tokens are
  part of the cost.
- **Always run `leadsheet check`, then check what changed.** Several failures
  were valid files with the wrong note changed. Validation alone would accept
  them; `leadsheet diff` or an event oracle catches them.
- **Model choice matters.** DeepSeek Flash and Terra passed everything; the
  other models' failures mix format unfamiliarity with trouble following the
  patch protocol and locating the right bar.
- **`.ls` earns its keep on repeated structure.** Short source and one-pattern
  edits are real. One-off edits inside a repeat cost more text than in an
  expanded list, and ask the model to understand pattern inheritance.

## 9. Where the project stands

Two different "phase" numberings exist; keep them apart.

**The original [PLAN](../PLAN.md) milestones (July 2026)** are about the
compiler: Phases 1 (hardening), 2 (document model), 3 (clock and rhythm) and 5
(host enablement) are marked done, with per-track swing still open. Phase 4
(prove LLM editability) has its harness and fixtures; its external runs,
including the retroactive spelling bake-off, are still **pending**. This pilot
adds a runner and first model data, but does not run that bake-off.

**The December benchmark effort** set out to show whether `.ls` is
competitive:

| Item | State |
|---|---|
| Provider-independent runner, isolated prompts, raw capture | done |
| Strict matched-edit oracle with negative tests | done |
| First frozen local pilot, plus guidance and patch follow-ups | done |
| First patch trials across small and frontier models | done |
| ABC, Python MIDI and modern music-DSL baselines | **not done** |
| Longer pieces and scaling with repetition | **not done** |
| Repeated seeds, more tasks and pieces, confidence intervals | **not done** |
| Compile → diagnostics → repair agent loop, repair-attempt counts | **not done** |
| Composition quality under blind rating | **not done** |

So: **the pilot is complete; the broader competitive claim is not proven.**

## 10. Reproducing

From the checkout root, Python 3.9+ and Rust. Output directories must be new.
The Python tools expect the binaries under `target.nosync/`, so build there.

```sh
export CARGO_TARGET_DIR="$PWD/target.nosync"

# Compiler evidence
cargo test --locked
cargo build --locked -p leadsheet-cli
cargo build --locked -p leadsheet-cli --example bench_events
target.nosync/debug/leadsheet eval eval
for f in corpus/*.mid; do target.nosync/debug/leadsheet roundtrip "$f"; done

# Offline controls (the first run.py command is expected to exit 1)
python3 -B -m unittest discover -s bench
python3 -B bench/run.py --out target.nosync/demo --model TEST-DOUBLE -- python3 "$PWD/bench/fake.py"
python3 -B bench/paired.py --out target.nosync/paired-demo --model TEST-DOUBLE -- python3 "$PWD/bench/paired_fake.py"
```

The patch and skill arms need the Leadsheet `SKILL.md` shipped with Stitch, which
is not in this repository (SHA256
`f90b8af91685b8f809820517dfad16fd1b1415318b549d90f5b77fada86bf8ac`); the frozen
plan hashes reject any other text in the used sections.

Local model trials need the GGUF (SHA256
`ded20b3bb3e98b9872a53e6e4c59b4b2e4c77d793c9559ac5c534d415addeb91`) and a
llama.cpp server (these runs: llama.cpp-stitch `715f34207`):

```sh
llama-server --offline --host 127.0.0.1 --port 18592 --no-webui -m "$GGUF" \
  -c 8192 -np 1 --reasoning off --no-context-shift

# Full-score: v1, then add --reference or --skill "$SKILL" for the follow-ups
python3 -B bench/paired.py --heldout --out target.nosync/pilot --timeout 300 \
  --model 'describe model, build and settings' -- python3 "$PWD/bench/local_llama.py"

# Patches
python3 -B bench/patch.py --skill "$SKILL" --out target.nosync/patch \
  --model 'describe model, build and settings'
```

The cloud trials are **not** reproducible by one committed command. Their
prompts are the ones `patch.py` writes to `prompt.txt`; to repeat them, send each
as a single fresh message and score the reply with `patch.apply` and
`paired.judge`. The capture scripts used here were local and are not committed.
Raw responses and reports for all trials are local, git-ignored files; this
report and the linked notes are the published record. Hosted models change, so
identical prompts may give different results later.
