"""Frozen within-score ID spelling comparison. No repair or answer extraction."""
import argparse
from collections import Counter
from copy import deepcopy
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys

import paired as p

HERE = Path(__file__).resolve().parent
DATA = HERE / 'names'
LOCK = DATA / 'plan.sha256'
CLI = p.BRIDGE.parents[1] / 'leadsheet'
LIMIT = 8192
# Brief, affected bars (independent hand expansion), track, cell offset, old/new pitch.
TASKS = {
    'hat-one': ('Only in bar 11 replace the last closed hat with an open hat. Use one new ~ variant of the drum pattern playing there.',
                [11], 'drums', 14, 42, 46),
    'reed-one': ('Only in bar 20 raise the last reed note two semitones. Use one new ~ variant of the reed pattern playing there.',
                 [20], 'reed', 12, 67, 69),
    'hat-family': ('Change the first closed hat to open in the drum definition playing bar 1 and everywhere that lane is inherited, including indirect descendants.',
                   [1, 2, 3, 4, 9, 10, 11, 12, 13, 14, 19, 20, 21, 22, 23, 24], 'drums', 2, 42, 46),
    'low-shared': ('Raise the final low note two semitones in every use of the low pattern playing bar 14, and nowhere else.',
                   [8, 13, 14, 23], 'low', 12, 41, 43),
}


def structure(source):
    return json.loads(p.project(source, '--structure'))


def sources():
    named = (DATA / 'tide.ls').read_bytes()
    ids = {d[0]: f'P{i}' for i, d in enumerate(structure(named)['defs'], 1)}
    numbered = re.sub(r'[A-Za-z][A-Za-z0-9_-]*', lambda m: ids.get(m[0], m[0]), named.decode()).encode()
    return {'numbered': numbered, 'named': named}


def target(base, task):
    _, bars, track, cell, old, new = TASKS[task]
    header, notes = base
    changed = Counter()
    hits = []
    for t, start, dur, key, vel in notes.elements():
        bar, offset = divmod(start, 3840)
        if bar + 1 in bars and (t, offset, key) == (track, cell * 240, old):
            hits.append(bar + 1)
            key = new
        changed[t, start, dur, key, vel] += 1
    if sorted(hits) != bars:
        raise ValueError(f'wrong target sites {hits}')
    return header, changed


def preserved(before, after, task, arm):
    # Compare the exact graph, modulo fresh ID choice/insertion position.
    if not task.endswith('-one'):
        return before == after
    defs, rows = deepcopy((before['defs'], before['rows']))
    fresh = [d for d in after['defs'] if d[0] not in {x[0] for x in defs}]
    if len(fresh) != 1 or [d for d in after['defs'] if d not in fresh] != defs:
        return False
    name = fresh[0][0]
    if bool(re.fullmatch('P[0-9]+', name)) != (arm == 'numbered'):
        return False
    index, track, left = (4, 2, 2) if task == 'hat-one' else (8, 0, 1)
    label, stack, reps = rows[index]
    if fresh[0] != [name, track, stack[track], 1]:
        return False
    edited = stack.copy()
    edited[track] = name
    rows[index:index+1] = [[label, stack, left], [None, edited, 1], [None, stack, reps-left-1]]
    return rows == after['rows']


def plan():
    scores = sources()
    base = p.parse_events(p.project(scores['named']))
    for src in scores.values():
        if base != p.parse_events(p.project(src)) or base != p.parse_events(p.project(p.project(src, '--fmt'))):
            raise ValueError('input or roundtrip mismatch')
    trials = []
    for i, (task, (brief, *_)) in enumerate(TASKS.items()):
        prefix = (DATA / 'guide.md').read_bytes() + (
            '\nReturn only the complete edited .ls file without Markdown or explanation. '
            'Preserve every other event, existing IDs, definitions, labels and arrangement structure except necessary edits and splits. Bars are one-based. '
            + brief + '\nInput:\n').encode()
        for arm in list(scores)[::(-1 if i % 2 else 1)]:
            trials.append((task, arm, prefix + scores[arm], target(base, task), structure(scores[arm])))
    return trials


def fingerprint(trials):
    files = [Path(__file__), HERE / 'paired.py', HERE / 'run.py', HERE / 'local_llama.py',
             p.ROOT / 'leadsheet-cli/examples/bench_events.rs']
    manifest = [[hashlib.sha256(f.read_bytes()).hexdigest() for f in files],
                [(task, arm, prompt.decode(), p.emit_events(goal).decode(), graph)
                 for task, arm, prompt, goal, graph in trials]]
    return hashlib.sha256(json.dumps(manifest).encode()).hexdigest()


def score(path, goal, graph, task, arm):
    proc = subprocess.run([CLI, 'check', '--json', path], capture_output=True)
    check = json.loads(proc.stdout)
    answer = path.read_bytes()
    result = p.judge(answer, 'ls', goal)
    result['check'] = check
    result['structure'] = check['ok'] and preserved(graph, structure(answer), task, arm)
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path)
    args = parser.parse_args()
    trials = plan()
    digest = fingerprint(trials)
    print(digest, flush=True)
    if not args.out:
        return
    if digest != LOCK.read_text().strip() or p.ROOT / 'eval' in args.out.resolve().parents:
        parser.error('drift or unsafe destination')
    args.out.mkdir(mode=0o700, parents=True)
    results = []
    for task, arm, prompt, goal, graph in trials:
        dest = args.out / f'{task}-{arm}'
        dest.mkdir()
        (dest / 'prompt.txt').write_bytes(prompt)
        row = dict(task=task, arm=arm, limit=LIMIT, truncated=None, valid=None, passed=False, structure=None)
        try:
            answer = p.capture([sys.executable, HERE / 'local_llama.py'], prompt, dest, 300, row)
            path = dest / 'output.ls'
            path.write_bytes(answer)
            row.update(score(path, goal, graph, task, arm))
        except (ValueError, OSError) as exc:
            row['error'] = str(exc)
        results.append(row)
        print(json.dumps(row), flush=True)
        (args.out / 'report.json').write_text(json.dumps(dict(plan=digest, results=results), indent=2) + '\n')


if __name__ == '__main__':
    main()
