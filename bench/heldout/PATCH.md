# Incremental patch pilot (exploratory)

Use the local server and model settings from [PILOT](PILOT.md), with the mandatory [skill sections and events reference](FOLLOWUP.md). Run from checkout root:

```sh
python3 -B -m unittest discover -s bench
python3 -B bench/patch.py --skill "$SKILL" --out target.nosync/patch-new --model 'Muse-Glimmer-1.5-30B INT4 Q4_K, greedy seed17 ctx8192 cap4096'
```

Frozen `patch-v1.sha256`: same original three-bar input each call, change the last closed hat to open in bar 2 alone or in all three bars. Both formats get 1–4 simultaneous unique, nonoverlapping exact substring replacements via JSON pairs, 160 old and 240 new UTF-8 bytes combined respectively. No response repair, retries or compiler feedback. Judge the resulting whole file via the same exact event oracle, changing only one or three pitches. One call per cell, order below; prefix caching enabled, task last, no conversation history.

| Format / scope | Exact | Visible patch tokens | All completion tokens | Cached / prompt tokens | Wall s |
|---|---|---:|---:|---:|---:|
| LS one | no, length cap, no patch | — | 4096 | 0 / 1736 | 104.9 |
| LS all | yes | 42 | 2912 | 1219 / 1743 | 72.4 |
| Events one | yes | 26 | 1503 | 145 / 911 | 37.3 |
| Events all | yes | 74 | 1694 | 879 / 918 | 41.2 |

Patch = standalone retokenization of visible JSON. Server completion usage includes non-visible generation, including any reasoning; no independent reasoning breakdown. Cached tokens are server `prompt_tokens_details.cached_tokens`, not inferred hits. Wall time includes adapter and tokenizer calls, not scoring. Raw `target.nosync/muse-patch-v1/one-ls/stdout` reports zero cache; initial summary left it null on empty response, corrected in runner after capture. Other captures and report alongside. All three returned patches applied and validated. One score, fixed order, unequal cache warmth, no scaling or causal latency claims. The shorter all-repeat LS patch did not mean less generation.
