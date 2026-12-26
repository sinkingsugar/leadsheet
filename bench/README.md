# One-shot edit benchmark

Results so far and their limits: **[benchmark report](REPORT.md)**.

From the checkout root, Python 3.9+ (standard library) and the existing CLI:

```sh
cargo build --locked -p leadsheet-cli
python3 bench/test_run.py -v
python3 bench/run.py --out target.nosync/demo --model TEST-DOUBLE -- python3 "$PWD/bench/fake.py"
```

The last command **should exit 1**: the offline double repeats the arrangement and otherwise echoes the input. Expect one pass, four valid sources, no usage measurements. This tests the pipeline, not a model. Use a fresh directory per run. `--task repair` (repeatable), `--timeout 120` (seconds per adapter) and `--cli PATH` go before `--`. Default: five edits in fixed order; `transcription-grid` tests the compiler, not a model.

## Matched offline comparison (`paired-v1`)

```sh
cargo build --offline --locked -p leadsheet-cli --example bench_events
python3 -B bench/test_paired.py -v
python3 -B bench/paired.py --out target.nosync/paired-demo --model TEST-DOUBLE -- python3 "$PWD/bench/paired_fake.py"
```

This is a **positive control** (four passes expected), not model evidence. Replace the last command's adapter as below. One original three-bar study in `paired/`, two edits, two encodings, fresh calls in LS/events then events/LS order. Each prompt contains only one input, a format label, identical task wording and return instructions. `report.json` groups counts by format; per-task diagnostics list exact missing and extra events and flag metadata drift. Bytes are not tokens.

Baseline: **plain MIDI note event list**, not ABC, binary MIDI or a standard interchange format. The header fixes tempo to hundredths of BPM, bar count, 4/4 and 960 PPQ; ordered track declarations use zero-based GM programs or `kit`. After the column labels each row gives track, absolute onset from tick zero, positive duration in ticks, pitch 0–127 and velocity 1–127. Row order is irrelevant; multiplicity matters.

Before inference, compare the expanded `.ls` score, its Document emit/reparse, the frozen event list and its own serialize/reparse. The Rust example projects validated resolved notes directly, bypassing MIDI rendering and requantization. Both answers must equal the same multiset of 42 notes plus identical header/track declarations. The only allowed deltas are respectively GM 42 → 46 at tick 7200 on drums (last hat, middle repeat only), or +2 on each of 12 lead pitches. All durations, velocities and onsets are exact. Tests also roundtrip both edited answers and reject valid but collateral changes, missing/duplicate events and wrong repeats.

Validity here means accepted in the comparison subset, not general language validity. No swing, meter overrides, automation or rolls; no comparison of titles, key hints, comments, pattern structure or rendered audio. This single repeated study favors compact patterns for length, but an expanded list makes an isolated edit easy. Neither the fixture nor the scripted control supports a format ranking. Use held-out repeated and nonrepeated material and adequate generation limits for both arms before measuring models.

## Frozen local pilot (`--heldout`)

The demo above is development data. `heldout/v1.sha256` pins the ordered eight requests and their expected canonical event lists, plus the 4096-token generation cap, before the first inference. Two original three-bar studies (one repeated, one through-composed) each get both tasks in both formats. Event inputs are projected from the corresponding source. Arm order alternates within each study and reverses across studies. Any drift aborts before calling the adapter. Keep v1 immutable; create a new holdout for future tuning.

With the example built as above and an existing local chat GGUF, in separate shells:

```sh
llama-server --offline --host 127.0.0.1 --port 18592 --no-webui -m "$GGUF" -c 8192 -np 1 --reasoning off --no-context-shift
python3 -B bench/paired.py --heldout --out target.nosync/pilot --timeout 300 \
  --model 'REPLACE: model hash, server build, ctx8192 greedy seed17 reasoning off' \
  -- python3 "$PWD/bench/local_llama.py"
```

The optional stdlib adapter only connects to loopback. `BENCH_MAX_TOKENS` is passed to every paired adapter; adapters must honor it, not silently cap it. The local adapter records `max_tokens`, directly tokenizes the score alone without special tokens, and reports total chat prompt and completion tokens from server usage. Score tokens are not subtracted from the prompt to infer exact overhead (token boundaries can change). `source_bytes` and `prompt_bytes` are raw UTF-8 before chat templating. Compare rows by `(case, task)`; summaries sum observed sizes across attempts, including the same source twice. Check `planned` vs results length. `finish_reason` of `length` or `stop` maps to truncated true or false; anything else is unknown, excluded from `finish_measured`. No retries or discarded truncated answers. Usage and finish coverage are separate from validity and exact success. The general CLI replay instructions below apply to `run.py` only.

## Adapter contract

Replace `python3 "$PWD/bench/fake.py"` with an executable and arguments (absolute paths or PATH lookup, no shell). Each call starts in a new empty directory. Read UTF-8 stdin to EOF; send it as a single fresh user turn. No history, tools, retries or output cleanup. Write one JSON object to stdout; log to stderr. Example shape, not an answer:

```json
{"output":"verbatim model text", "usage":{"input_tokens":123,"output_tokens":45}}
```

Usage is optional. Report actual tokenizer/provider counts, not estimates. Pin model revision, chat template, adapter version, decoding settings, seed and output cap; record them in `--model` or alongside the run. The runner does not log argv or environment. Keep artifacts private: raw adapter streams can contain sensitive data. This is prompt isolation, **not an OS sandbox**: use a trusted adapter without repository retrieval. The process inherits environment and filesystem permissions.

`zero-shot-v1` sends a fixed wrapper plus only `instruction.txt` and `input.ls`. No FORMAT, samples, target, constraints, task path, other answers or scorer feedback. After capture, the runner stages a single-task suite with the original input, constraints, repair target where needed and exact `output.ls`. Never score the checkout as a model run: `eval` falls back to known-good samples there.

## Audit and replay

`report.json` records runner and CLI hashes, settings, per-task outcomes and counts. Check results length against tasks for interruptions. Each task saves prompt, raw stdout/stderr, and for completed answers the suite, `check.json` and `eval.txt`. Replay without inference:

```sh
target.nosync/debug/leadsheet check target.nosync/demo/repair/suite/repair/output.ls --json
target.nosync/debug/leadsheet eval target.nosync/demo/extend-4-bars/suite
```

- Pass rate = passed / attempted. Pass requires both `check` and all `eval` constraints. Exit 0 only for all passes; 1 includes task or adapter failures. Constraint failures are not infrastructure errors.
- First-pass validity = valid / validity_measured; always report coverage over attempted. No response, blank output, malformed envelope, timeout or failed adapter counts against task success but validity is unknown (`null`), not a parse rejection. Fenced or explanatory text is scored unchanged.
- Token sums cover only the reported observations; no observations means `null`, not zero. Wall time includes process startup and model loading; it is not inference latency. Cost is unmeasured.

These are proxy constraints: e.g. changing *any* drum note can satisfy `track_changed`. Before comparing formats, freeze held-out original matched edits and exact intended deltas, verify equivalent inputs and lossless conversion into a common musical oracle, and test it with wrong-but-valid mutations. Pair by task/model/seed, counterbalance order, separate zero-shot and equivalent reference-context arms, use identical sampling and sufficient output budgets, flag truncation, and report paired validity, semantic success and token coverage across repeated trials.
