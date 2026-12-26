# Authoring reference v1 — matched Glimmer run, 2026-12-25

**Keep experimental.** [Candidate B](v1.md) saved 24.7% of total tokens over the six edits with no lost exact passes. Both guides failed the new composition. No evidence of better composition or higher accuracy. See [design review](../../VNEXT.md) and [original pilot](../REPORT.md).

A is the shipped skill from `### Format quick reference` through EOF, as in [the follow-up](../heldout/FOLLOWUP.md), not the host workflow. B is a standalone repo-local replacement for that excerpt only. It adds scope planning and explicit pitch arithmetic, shortens the example and drops advanced detail (including roll, automation and swing guidance). Use as static context for experiments, not as the spec. Both use `Format reference:` then the same request bytes. No task-specific examples, tools, conversational history, postprocessing, compiler feedback or repairs. The six old edits were known when writing B: regressions, **not** unseen tests. No event-list arm here.

## Results

Tokens = server prompt / completion, including non-visible generation. Total saved = A minus B, no cache discount. All 12 edits stopped normally, compiled and matched exactly. Both composition attempts finished `length` with no visible score, counted as failures, validity unknown.

| Task | A | B | Total saved | Outcome A → B |
|---|---:|---:|---:|---|
| Repeated hat, whole file | 1668 / 3260 | 1257 / 2453 | 1218 | exact → exact |
| Repeated transpose | 1651 / 2832 | 1240 / 2168 | 1075 | exact → exact |
| Nonrepeated hat, whole file | 1771 / 3002 | 1360 / 2436 | 977 | exact → exact |
| Nonrepeated transpose | 1754 / 3599 | 1343 / 2481 | 1529 | exact → exact |
| Patch one | 1736 / 4053 | 1325 / 2943 | 1521 | exact → exact |
| Patch all | 1743 / 2886 | 1332 / 2213 | 1084 | exact → exact |
| New flute/cello composition | 1624 / 4096 | 1213 / 4096 | 411 | truncated → truncated |
| All | 11947 / 23728 | 9070 / 18790 | 7815 | 6/7 → 6/7 |

Edits alone: 29,955 → 22,551. Every prompt shrank by 411 tokens. Visible JSON patch tokens (retokenized) one 110 → 85, all 42 → 42; cached prompt tokens one 1237 → 843, all 1254 → 842. Both one-off patches created a variant and split the row; B anchored insertion to the arrangement header instead of repeating a lane. A's one-off passed with just 43 tokens to spare, unlike the [historical truncation](../heldout/PATCH.md). Don't count that as a B win. Order, cache reuse and GPU placement can differ from historical runs; cache warmth differs even within pairs. One sample per task and guide, one model, no latency or generalization claim. Next: independently frozen composition briefs at multiple budgets, including techniques omitted from B. Don't silently extend these calls.

## Protocol and reproduction

[Runner](../author_ab.py) verifies both original manifests (`skill-v1`, `patch-v1`) before filtering to LS. [Freeze](v1.sha256) covers ordered prompts, edit targets, budgets and source hashes of the runner (including new scorer), adapter, paired, patch and capture modules. Frozen before inference. Alternate AB, BA by table row. One turn per cell, greedy temperature 0 seed 17, 4096 completion cap, adapter HTTP timeout 290 s, process timeout 300 s. `cache_prompt` true only for patch calls. Same exact metadata and note multiset oracle and [patch limits](../heldout/PATCH.md) as before. Scoring used the pre-diagnostic-change bridge at `4a9d9a4` plus the original benchmark example. New error suggestions cannot affect generation.

The new task has no source or target music. Its `Input:` is a brief, excluded from standalone score accounting. Require successful projection, 104.00 BPM, four straight 4/4 bars, ordered flute:73 cello:42, ≥3 flute attacks and ≥1 cello attack per bar, exact flute bar 1 reprise in bar 3 including velocity and duration, different ordered flute pitches in bars 2 and 4, ≥2 flute velocities, strict separation of pitch ranges. Simultaneous notes count separately, ordered by relative onset then duration, pitch and velocity. All checks required. No swing, meter overrides, automation or rolls in this projection. Tests exercise a passing control and individual failures. This doesn't judge taste or novelty.

Use local files only. Set `SKILL` to the shipped file (SHA256 `f90b8af91685b8f809820517dfad16fd1b1415318b549d90f5b77fada86bf8ac`), `GGUF` to stock Muse-Glimmer-1.5-30B-INT4-Q4_K (`ded20b3bb3e98b9872a53e6e4c59b4b2e4c77d793c9559ac5c534d415addeb91`), `SERVER` to llama.cpp-stitch `715f34207`. From repo root:

```sh
export CARGO_TARGET_DIR="$PWD/target.nosync"
cargo test --locked --offline
cargo build --locked --offline -p leadsheet-cli
cargo build --locked --offline -p leadsheet-cli --example bench_events
target.nosync/debug/leadsheet eval eval
python3 -B -m unittest discover -s bench
sha256sum "$SKILL" "$GGUF"
python3 -B bench/author_ab.py "$SKILL" | diff - bench/authoring/v1.sha256
# Dedicated terminal, free port and sufficient VRAM; Ctrl-C after the run
"$SERVER" --offline --host 127.0.0.1 --port 18592 --no-webui -m "$GGUF" \
  -c 8192 -np 1 --reasoning off --no-context-shift -ngl all --fit off
# Another terminal with SKILL set; choose a fresh directory
python3 -B bench/author_ab.py "$SKILL" --out target.nosync/author-replay
```

Inspect all 14 rows in `report.json`, not just process exit. Local evidence: `target.nosync/author-gpu-v1/` (prompts, stdout, stderr, answers, report), `target.nosync/author-gpu3-server.log`. Infrastructure disclosure: an earlier auto-placement launch was cancelled during the first A request before any response or scoring (~5–10 tokens/s, insufficient for the budget); two full-offload starts failed to allocate GPU memory before serving. After VRAM stabilized the entire frozen plan ran on one RTX 4090 server with explicit full offload, no retries within that run. No prompt, scorer or budget changes.

## Follow-up: composition pair at 12,288 completion cap

Same day, separate run; the first trial above stands unchanged. Only `new-compose`, A then B, prompts byte-identical to the first run, same model, server commit and sampling. Changes: completion cap 4096 → 12288, `-c` 8192 → 16384 to fit it, adapter/process timeouts 290/300 → 900/910 s. One sample each.

| Guide | Finish | Prompt / completion | Total | Bars / tracks / notes | Checks |
|---|---|---:|---:|---|---|
| A shipped | stop | 1624 / 6459 | 8083 | 4 / 2 / 48 | 7/7 pass |
| B candidate | stop | 1213 / 4596 | 5809 | 4 / 2 / 31 | 7/7 pass |

Checks: metadata, flute attacks, cello attacks, exact bar-3 return, changed answer, dynamics, registers. Both pass `leadsheet check`; no compile or objective errors. Both needed more than 4096, so the first trial's failure was the cap. B used 2274 fewer total tokens (28.1%); composition success is tied and musical quality was not judged (by eye, A's cello largely doubles the flute line in lower octaves). Local evidence: `target.nosync/author-compose12k/`, `author-compose12k-server.log`, one-off runner `author-compose12k.py`.
