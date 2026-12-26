"""Frozen LS-only authoring comparison. No output cleanup, feedback or retries."""
import argparse
import hashlib
import json
from pathlib import Path
import sys

import paired as p
import patch

HERE = Path(__file__).resolve().parent
GUIDE = HERE / 'authoring/v1.md'
LOCK = GUIDE.with_suffix('.sha256')
TIMEOUT = 300
BRIEF = b'''Compose original music in Leadsheet. Return only the complete .ls file without Markdown or explanation.

Input:
A four-bar question and answer at 104.00 BPM, straight 4/4. Exactly two tracks in this order: flute (GM program 73), cello (42). Both start notes in every bar. Give flute at least three note attacks per bar. Repeat the flute's first bar exactly in bar 3 (relative starts, durations, pitches and velocities); bar 4 must differ from bar 2 in flute pitch sequence. Use at least two flute velocities. Keep every cello pitch below every flute pitch. No automation, meter changes or swing.'''


def compose(answer):
    try:
        header, notes = p.parse_events(p.project(answer))
    except ValueError as exc:
        return dict(valid=False, passed=False, failure=str(exc))
    flute = [sorted((t % 3840, d, k, v) for name, t, d, k, v in notes.elements()
                    if name == 'flute' and t // 3840 == bar) for bar in range(4)]
    cello = [(t // 3840, k) for name, t, _, k, _ in notes if name == 'cello']
    pitches = [[k for _, _, k, _ in bar] for bar in flute]
    checks = dict(metadata=header == ['bpm 104.00 bars 4 meter 4/4 ppq 960',
                                      'track flute 73', 'track cello 42', p.COLUMNS],
                  flute_attacks=all(len(bar) >= 3 for bar in flute),
                  cello_attacks={b for b, _ in cello} == set(range(4)),
                  return_exact=bool(flute[0]) and flute[0] == flute[2],
                  answer_changes=pitches[1] != pitches[3],
                  dynamics=len({v for bar in flute for _, _, _, v in bar}) >= 2,
                  registers=max((k for _, k in cello), default=128) <
                            min((k for bar in pitches for k in bar), default=-1))
    return dict(valid=True, passed=all(checks.values()), checks=checks)


def plan(skill):
    full = p.with_reference(p.plan(True), skill)
    edits = patch.plan(skill)  # checks the original full-score fingerprint too
    if p.fingerprint(edits) != (HERE / 'heldout/patch-v1.sha256').read_text().strip():
        raise ValueError('patch drift')
    generation = p.with_reference([('new', 'compose', 'ls', BRIEF, 0, None)], skill)
    prefix = b'Format reference:\n'
    text = skill.read_bytes()
    original = prefix + text[text.index(b'### Format quick reference\n'):].strip() + b'\n\n'
    candidate = prefix + GUIDE.read_bytes().strip() + b'\n\n'
    cases = [r for r in full + edits + generation if r[2] == 'ls']
    trials = []
    for i, (case, task, _, request, _, target) in enumerate(cases):
        if not request.startswith(original):
            raise ValueError('unexpected guide boundary')
        for arm in ('BA' if i % 2 else 'AB'):
            prompt = request if arm == 'A' else candidate + request[len(original):]
            trials.append((case + '-' + task, arm, prompt, target))
    return trials


def fingerprint(trials):
    files = [Path(__file__), HERE / 'local_llama.py', HERE / 'paired.py', HERE / 'patch.py', HERE / 'run.py']
    manifest = [p.LIMIT, TIMEOUT, [hashlib.sha256(f.read_bytes()).hexdigest() for f in files],
                [(task, arm, prompt.decode(), p.emit_events(target).decode() if target else None)
                 for task, arm, prompt, target in trials]]
    return hashlib.sha256(json.dumps(manifest).encode()).hexdigest()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('skill', type=Path)
    parser.add_argument('--out', type=Path, help='fresh directory; omit to print fingerprint only')
    args = parser.parse_args()
    trials = plan(args.skill)
    digest = fingerprint(trials)
    print(digest, flush=True)
    if not args.out:
        return
    if digest != LOCK.read_text().strip():
        parser.error('plan drift')
    if p.ROOT / 'eval' in args.out.resolve().parents:
        parser.error('keep output outside eval')
    args.out.mkdir(mode=0o700, parents=True)
    source = p.inputs('repeated')[0]['ls']
    rows = []
    for task, arm, prompt, target in trials:
        dest = args.out / (task + '-' + arm)
        dest.mkdir()
        (dest / 'prompt.txt').write_bytes(prompt)
        is_patch = task in ('repeated-one', 'repeated-all')
        adapter = [sys.executable, HERE / 'local_llama.py']
        row = dict(task=task, arm=arm, passed=False, valid=None, truncated=None, limit=p.LIMIT)
        if is_patch:
            adapter.append('--patch')
            row.update(applied=False, patch_tokens=None)
        try:
            answer = p.capture(adapter, prompt, dest, TIMEOUT, row)
            if is_patch:
                (dest / 'patch.json').write_bytes(answer)
                answer = patch.apply(source, answer)
                row['applied'] = True
            (dest / 'output.ls').write_bytes(answer)
            row.update(compose(answer) if target is None else p.judge(answer, 'ls', target))
        except (ValueError, RecursionError, OSError) as exc:
            row['error'] = str(exc)
        if target is None:
            row.pop('score_tokens', None)  # Input is a brief, not source
        rows.append(row)
        print(json.dumps(row), flush=True)
        (args.out / 'report.json').write_text(json.dumps(dict(plan=digest, results=rows), indent=2) + '\n')


if __name__ == '__main__':
    main()
