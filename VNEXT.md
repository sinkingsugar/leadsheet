# Leadsheet vNext: make the edit scope explicit

Design notes. The [authoring experiment](bench/authoring/README.md) tested static guidance; this checkout now also implements provisional [named patterns](FORMAT.md#named-patterns) and unused-pattern warnings. See the [matched spelling trial](bench/names/README.md). The shipped skill and v1 remain unchanged.

## What should stay hard to change

[PLAN](PLAN.md) makes this a compiler, not a DAW. The key distinction isn't compact text versus verbose text. It's author intent versus playback: `parse_document` → `Document` preserves IDs, comments, arrangement, direct bars and lane overrides; `resolve` in `leadsheet-core/src/doc.rs` expands to `QSong`. `fmt` works on the former; recompressing the latter can invent structure. An edit that sounds right but flattens every pattern may destroy the next edit. Measure structure preservation separately from exact events.

Keep [FORMAT](FORMAT.md)'s cell clock over [960 PPQ](DESIGN-960.md), explicit pitches, lossless chord naming, deterministic emission and bounded expansion. No new defaults, reinterpretation of labels or changes to existing canonical bytes. The ingest roundtrip tolerance isn't an edit oracle: for edits compare exact onset, duration, pitch, velocity, multiplicity and track metadata. Extend the oracle before testing controllers, rolls or swing. Current `bench_events` deliberately rejects them.

## Why start outside the grammar?

The [pilot](bench/REPORT.md) found smaller sources but no accuracy win over events. Static guidance took local full-score edits from 0/4 to 4/4. The hard part of reuse is discontinuous: changing a definition is cheap, isolating one occurrence can require a new ID, a variant and a row split. A drum lane is inherited wholesale, not merged by hit; melodic kinship doesn't inherit notes. `o` changes velocity, `O` selects a different voice. Chord columns count beats while melody suffixes count cells and pitch case changes octave. A model can satisfy every parser rule and still change the wrong music. More syntax alone won't fix that.

## Priority order

1. **Now — authoring reference and diagnostics.** Test a compact, versioned reference with a compilable example, planning by bar, explicit pitch arithmetic and local versus shared edits. It trades some advanced coverage for focus; don't replace the full spec or the host's validation workflow. For actual repairs, `parse.rs` already returns stable codes through `error::Diagnostic`. Fix the invalid tuplet advice in `bad-lane-char` and use the existing drum dictionary to distinguish a misplaced lane label from an unknown cell. Never guess a substitution. This is diagnostic-only, not an intervention in a zero-feedback trial. Next, expose a read-only occurrence map (bar interval, row, repetition, defining ID and inherited lane origin) and exact offending spans in `check` or `inspect`. Test one repair with and without that context under a common total budget.
2. **Next — named patterns, only if lookup errors persist.** Compare numeric IDs plus comments against stable definition names referenced by arrangement and variant edges. Prefer one identity per pattern over parallel aliases. Names are document-local, case-sensitive, unique, resolved to internal IDs before expansion; reserve existing numeric forms. Reject duplicates, dangling references and ambiguous renames. Never use derived section labels as identifiers. Preserve names through fmt and rename all references atomically. Measure wrong-reference rate, prompt cost and rename churn on long scores. Names can help recall but don't solve local exceptions.
3. **Then — transforms as operations first.** Prototype on `Document`, not in the file: select definition or resolved bar range explicitly, preview affected occurrences, clone/split only when necessary. Start with chromatic transpose of pitched material; reject overflow, drums, split ties or unsupported automation rather than clipping or silently changing scope. Preserve timing, marks and exact voicings; fall back to explicit pitches if a chord no longer reconstructs. Compare against hand edits on unseen reprises. Only consider persistent transforms if repeated variants justify ordering, collision and expansion rules. No general macro language.
4. **Expression — use what's there first.** Dynamics, rests, swing, beat-level chord changes, tuplets, drum groups and bound automation already provide variation. Add examples and render-level checks for velocity contours and controller timing. Defer per-track swing, humanization and new articulation syntax until the intended timing domain, deterministic playback, interaction with ties and measurable benefit are clear. Constraint satisfaction does not measure musical quality; use blinded listening separately.

## Approved transform prototype — 2026-12-25

The approved first-class scope supersedes the operations-only starting point in item 3, not the release gates. [Reference suffixes](FORMAT.md#pattern-transformations-provisional-opt-in) keep the operation on the Document at the one place that specifies scope: an arrangement stack entry. Unlike `~`, it has playback meaning. Unlike a derived definition, it introduces no ID, graph edge or chain. The colon separates the operator from names ending in digits or `-12`; `+` remains a stack separator and `xN` remains a row repeat. No implicit lowering or legacy export (see the Rust API breaks below). The suffix spelling is provisional, not a winner of a cross-model spelling comparison.

[Local smoke](bench/transform_smoke.py): three new one-track append tasks, named octave up, numbered double time spans, named combined octave down and doubled spans. Same short guide and source per pair, alternating arm order, one sample, no repairs. Stock Glimmer 1.5 30B INT4 Q4_K, same local adapter and server recipe as [names](bench/names/README.md) except 8192 context, 4096 completion cap. Prompt / completion tokens and wall seconds:

| Task | Transform | Explicit |
|---|---:|---:|
| Larch | 344 / 1105, 28.067 | 344 / 1719, 49.361 |
| Slate | 346 / 1081, 31.278 | 346 / 2091, 58.496 |
| Cove | 349 / 1126, 38.984 | 349 / 2229, 62.694 |

Both arms 3/3 exact and 3/3 expected graph; no truncation. Exact = existing paired oracle (track metadata, tempo, bars, full note multiset including tick duration and velocity) against hand-written explicit targets. Graph = ordered definitions, tracks, bases, lengths and rows including suffixes; fresh explicit ID arbitrary. Not comment/body equality. Total tokens 4351 vs 7078 (38.5% fewer); tiny, simple cases, not an accuracy or general efficiency claim. Saved prompts and raw responses: `target.nosync/transform-smoke-v1`. After building the bridge, `python3 -B bench/transform_smoke.py target.nosync/transform-smoke-v1` rescores offline; use a fresh path with `--generate` against the local server to sample, then omit the flag to score.

## Rust API breaks

Two source-breaking changes for hosts of `leadsheet-core`:

- `Row.stack` is `Vec<Placement>` instead of `Vec<usize>`. `id.into()` is an unmodified placement, `at.id` the definition ID.
- `PatternDef` has a new `name` field, so struct literals and exhaustive destructuring must add it.

## Provisional limitations

- The release gates below are **not** met. Evidence for names and transforms is a few small tasks on one local model.
- The transform suffix spelling may change. There is no legacy export or lowering; older readers reject named patterns and suffixes.
- `fmt` can drop a `~base` reference that changes nothing (a variant with its own full body). If that was the base's only use, the next `check` warns it is unused.
- The property tests never generate transforms; swing, meter overrides and mixed stacks under transforms are lightly covered.
- CI does not run the Python tests in `bench/`.

## Release gates

Old source must continue parsing and emitting unchanged, including corpus goldens, comments and host JSON contracts. For any new syntax use PLAN's parse-only spelling comparison before asking Gio to approve scope. Test comprehension, valid writing, exact edits, truncation and total context on fresh tasks across models; include nonrepeated material, unusual meters and multi-bar stacks. Old readers cannot understand new forms: require explicit opt-in and a checked numeric/materialized export or an explicit refusal when lossless lowering is impossible. Don't auto-upgrade on fmt. Keep historical fixtures as regression alarms, not validation data for selecting the next guide. No promotion on lost exact passes or missing usage evidence.
