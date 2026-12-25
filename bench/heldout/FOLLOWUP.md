# Exploratory context follow-ups — not fresh held-out results

Same [v1](PILOT.md) tasks, inputs, ordering, exact oracle, local model, decoding, timeout and 4096-token cap. Each condition was frozen separately before its own inference. **No compiler feedback**: one user turn, no tools, examples from the test set, repair turns or retries. Validation runs after capture. This tests static guidance, not the full Stitch agent workflow.

V1 had a format label, complete input as an implicit example, return/preservation instructions and edit intent (including GM 42/46 and one-based bar number for hats). Event inputs explicitly label columns, ticks and PPQ; LS has header, grid, instrument declarations and the notational examples in the input itself. No separate syntax guide, skill or diagnostics.

To reproduce, use the bench README pilot command with a fresh output directory and one of these flags before `--`. Both prepend `Format reference:` and general docs to the unchanged v1 prompt, frozen by `reference-v1.sha256` or `skill-v1.sha256`. Events use the pre-existing `Baseline: **plain MIDI note event list**` paragraph of bench/README.md both times, independently rerun.

- `--reference`: checkout FORMAT.md beginning through Direct bars, excluding Automation and CLI. No task-specific excerpts. The exact text used is kept in [`reference-v1.format.md`](reference-v1.format.md).
- `--skill "$SKILL"` (the Leadsheet `SKILL.md` shipped with Stitch, not in this repository): shipped skill read via `read_skill leadsheet`, local source verified embedded byte-for-byte in the installed Stitch binary. File SHA256 `f90b8af91685b8f809820517dfad16fd1b1415318b549d90f5b77fada86bf8ac`. Entire `### Format quick reference` and `### Composing guidance` sections (line 70 to EOF, outer whitespace stripped), including demo and general advice. Excludes front matter, introductory/runtime and ground rules text, Workflow and safety net, linked spec, worked example and player files.

| Arm | Exact | Valid / assessed | Truncated | Added prompt tokens/call | Prompt | Completion | Total |
|---|---:|---:|---:|---:|---:|---:|---:|
| LS v1 | 0/4 | 1/3 | 1 | 0 | 1524 | 12276 | 13800 |
| LS FORMAT | 3/4 | 4/4 | 0 | 2954 | 13340 | 8018 | 21358 |
| LS skill | 4/4 | 4/4 | 0 | 1330 | 6844 | 12693 | 19537 |
| Events v1 | 4/4 | 4/4 | 0 | 0 | 2828 | 7990 | 10818 |
| Events with reference (each run) | 4/4 | 4/4 | 0 | 97 | 3216 | 7685 | 10901 |

Standalone score tokens unchanged (690 LS, 1990 events summed over four requests). Totals include server-reported completion usage, not just visible answer tokens. Per-cell outcome and total tokens:

| Study / task | LS v1 | LS FORMAT | LS skill | Events v1 → both follow-ups (all pass) |
|---|---|---|---|---|
| Repeated hat | invalid row 3815 | valid, open hit 240 ticks early 6241 | pass 4928 | 2996 → 3160 |
| Repeated transpose | invalid accidental 2076 | pass 4510 | pass 4483 | 2570 → 2235 |
| Nonrepeated hat | ghost closed 3389 | pass 5147 | pass 4773 | 2909 → 3018 |
| Nonrepeated transpose | truncated, no answer 4520 | pass 5460 | pass 5353 | 2343 → 2488 |

Local evidence: `target.nosync/{muse-v1,muse-ref-v1,muse-skill-v1}/report.json` and adjacent captures. Four paired edits on two small scores with one model; references differ in length and are charged anew every turn. No ranking or claim about amortized context or longer pieces.
