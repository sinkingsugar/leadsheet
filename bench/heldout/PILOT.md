# Heldout v1 — one local zero-shot pilot

Frozen before inference: `6c3eb285c7e82fe05f65e0a36d41ec048dd4342544761f517c21d305daf74a95`. Model: stock Muse-Glimmer-1.5-30B-INT4-Q4_K GGUF SHA256 `ded20b3bb3e98b9872a53e6e4c59b4b2e4c77d793c9559ac5c534d415addeb91`, llama.cpp-stitch `715f34207`, server flags in bench/README.md. Greedy seed 17; 8192 context, 4096 completion cap each. One call per cell, no retry. Raw local evidence: `target.nosync/muse-v1/report.json` and adjacent captures.

Tokens per cell: standalone score / chat prompt including score / server-reported completion (not necessarily visible answer length).

| Study / task | LS | Plain events |
|---|---|---|
| Repeated hat | 121 / 338 / 3477 invalid arrangement row | 528 / 746 / 2250 pass |
| Repeated transpose | 121 / 321 / 1755 invalid accidental syntax | 528 / 729 / 1841 pass |
| Nonrepeated hat | 224 / 441 / 2948 valid but ghosted closed hat instead of open | 467 / 685 / 2224 pass |
| Nonrepeated transpose | 224 / 424 / 4096 length, no answer | 467 / 668 / 1675 pass |

LS: exact 0/4, valid 1/3 assessable, truncated 1/4. Events: exact and valid 4/4, truncated 0/4. LS reduced input tokens but not total tokens. Two studies, one quantized model, no syntax reference; no general ranking. Do not tune against v1 and call it held out again.
