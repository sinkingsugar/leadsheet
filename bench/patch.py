"""Exploratory one-vs-all exact replacement pilot on the repeated study."""
import argparse
import json
from pathlib import Path
import sys

import paired as p

RULES = '''Return only a small text patch as JSON: an array of 1 to 4 [old,new] string pairs.
Each old must be a nonempty exact unique substring of the original input. The spans
must not overlap. Replacements apply simultaneously. Use JSON escapes for newlines.
At most 160 UTF-8 bytes combined across old strings and 240 across new strings.
No Markdown or explanations. Preserve all unrelated events, timing, velocities and instruments.'''


def apply(source, raw):
    pairs = json.loads(raw.decode())
    if not isinstance(pairs, list) or not 1 <= len(pairs) <= 4:
        raise ValueError('expected 1..4 replacements')
    spans = []
    for pair in pairs:
        if not isinstance(pair, list) or len(pair) != 2 or not all(isinstance(s, str) for s in pair):
            raise ValueError('expected [old,new] strings')
        old, new = (s.encode() for s in pair)
        start = source.find(old)
        if not old or start < 0 or start != source.rfind(old):
            raise ValueError('missing or ambiguous anchor')
        spans.append((start, start + len(old), new))
    if sum(b-a for a,b,_ in spans) > 160 or sum(len(s) for _,_,s in spans) > 240:
        raise ValueError('patch exceeds byte budget')
    end = len(source)
    for a, b, text in sorted(spans, reverse=True):
        if b > end:
            raise ValueError('overlap')
        source = source[:a] + text + source[b:]
        end = a
    return source


def targets(base):
    one = p.expected(base, 'hat')
    notes = base[1].copy()
    for tick in (3360, 7200, 11040):
        old = ('drums', tick, 240, 42, 96)
        if notes.pop(old, None) != 1:
            raise ValueError('unexpected final hat')
        notes['drums', tick, 240, 46, 96] += 1
    return {'one': one, 'all': (base[0], notes)}


def plan(skill):
    if p.fingerprint(p.with_reference(p.plan(True), skill)) != (p.FIX.parent / 'heldout/skill-v1.sha256').read_text().strip():
        raise ValueError('expected frozen skill and event references')
    sources, base = p.inputs('repeated')
    trials = []
    for fmt, src in sources.items():
        for task, target in targets(base).items():
            scope = 'bar 2 only' if task == 'one' else 'each of bars 1, 2 and 3'
            request = (f'Edit this {p.FORMATS[fmt]}. {RULES}\n\nInput:\n'.encode() + src +
                       f'\nTask: In {scope} (one-based), replace the final closed hi-hat (GM 42) '
                       'with an open hi-hat (GM 46).'.encode())
            trials.append(('repeated', task, fmt, request, len(src), target))
    return p.with_reference(trials, skill)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--skill', type=Path, required=True)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--model', required=True)
    args = parser.parse_args()
    trials = plan(args.skill)
    digest = p.fingerprint(trials)
    if digest != (p.FIX.parent / 'heldout/patch-v1.sha256').read_text().strip():
        parser.error('patch trial drift')
    if p.ROOT / 'eval' in args.out.resolve().parents or args.out.exists():
        parser.error('choose a fresh output directory outside eval/')
    args.out.mkdir(mode=0o700, parents=True)
    rows = []
    report = dict(model=args.model, plan_sha256=digest, results=rows)
    adapter = [sys.executable, Path(__file__).resolve().with_name('local_llama.py'), '--patch']
    sources, _ = p.inputs('repeated')
    for _, task, fmt, request, size, target in trials:
        dest = args.out / f'{task}-{fmt}'
        dest.mkdir()
        (dest / 'prompt.txt').write_bytes(request)
        row = dict(task=task, format=fmt, applied=False, valid=None, passed=False,
                   limit=p.LIMIT, truncated=None, source_bytes=size, prompt_bytes=len(request),
                   input_tokens=None, output_tokens=None, patch_tokens=None, cached_tokens=None)
        try:
            raw = p.capture(adapter, request, dest, 300, row)
            (dest / 'patch.json').write_bytes(raw)
            output = apply(sources[fmt], raw)
        except (ValueError, OSError, RecursionError) as exc:
            row['error'] = str(exc)
        else:
            row['applied'] = True
            (dest / f'output.{fmt}').write_bytes(output)
            row.update(p.judge(output, fmt, target))
        rows.append(row)
        print(json.dumps(row), flush=True)
        (args.out / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    return int(not all(r['passed'] for r in rows))


if __name__ == '__main__':
    raise SystemExit(main())
