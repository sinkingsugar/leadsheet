"""Matched, zero-shot edits. Both representations go through the same exact oracle."""

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import re
import subprocess

from run import ROOT, capture, summarize

FIX = Path(__file__).resolve().parent / 'paired'
BRIDGE = ROOT / 'target.nosync/debug/examples/bench_events'
COLUMNS = 'track onset_ticks duration_ticks pitch velocity'
TASKS = {
    'hat': 'Only in bar 2 (one-based), replace the final closed hi-hat (GM 42) '
           'with an open hi-hat (GM 46).',
    'transpose': 'Transpose every note on the lead track up two semitones.',
}
FORMATS = {'ls': 'Leadsheet .ls', 'events': 'plain MIDI note event list'}


def project(source, *args):
    proc = subprocess.run([BRIDGE, *args], input=source, capture_output=True)
    if proc.returncode == 1:
        raise ValueError(proc.stderr.decode().strip())
    proc.check_returncode()
    return proc.stdout


def parse_events(data):
    lines = data.decode().splitlines()
    if not lines or not re.fullmatch(r'bpm [0-9]+\.[0-9]{2} bars [1-9][0-9]* meter 4/4 ppq 960', lines[0]):
        raise ValueError('bad header')
    bars = int(lines[0].split()[3])
    if float(lines[0].split()[1]) <= 0:
        raise ValueError('bad tempo')
    index = lines.index(COLUMNS)
    tracks = set()
    for line in lines[1:index]:
        if not re.fullmatch(r'track \S+ (kit|[0-9]{1,3})', line):
            raise ValueError('bad track declaration')
        _, name, program = line.split()
        if name in tracks or (program != 'kit' and int(program) > 127):
            raise ValueError('duplicate track or invalid program')
        tracks.add(name)
    notes = Counter()
    for line in lines[index + 1:]:
        fields = line.split()
        if len(fields) != 5 or fields[0] not in tracks or not all(
                v.isascii() and v.isdigit() for v in fields[1:]):
            raise ValueError(f'bad event: {line}')
        onset, dur, pitch, vel = map(int, fields[1:])
        if not (dur > 0 and onset + dur <= bars * 3840 and pitch <= 127 and 1 <= vel <= 127):
            raise ValueError(f'out of range: {line}')
        notes[fields[0], onset, dur, pitch, vel] += 1
    return lines[:index + 1], notes


def emit_events(score):
    header, notes = score
    rows = [' '.join(map(str, event)) for event in sorted(notes.elements())]
    return ('\n'.join(header + rows) + '\n').encode()


def inputs(case='demo'):
    if case == 'demo':
        sources = {fmt: (FIX / f'input.{fmt}').read_bytes() for fmt in FORMATS}
    else:
        ls = (FIX.parent / 'heldout' / f'{case}.ls').read_bytes()
        sources = {'ls': ls, 'events': project(ls)}
    base = parse_events(sources['events'])
    ls = sources['ls']
    if not (base == parse_events(emit_events(base)) == parse_events(project(ls))
            == parse_events(project(project(ls, '--fmt')))):
        raise ValueError('fixture equivalence or roundtrip failed')
    return sources, base


def expected(base, task):
    header, notes = base
    result = Counter()
    changed = 0
    for track, onset, dur, pitch, vel in notes.elements():
        if task == 'hat' and (track, onset, pitch) == ('drums', 7200, 42):
            pitch = 46
            changed += 1
        elif task == 'transpose' and track == 'lead':
            pitch += 2
            changed += 1
        result[track, onset, dur, pitch, vel] += 1
    if changed != {'hat': 1, 'transpose': 12}[task]:
        raise ValueError('fixture target count changed')
    return header, result


def judge(answer, fmt, target):
    try:
        header, notes = parse_events(project(answer) if fmt == 'ls' else answer)
    except ValueError as e:
        return dict(valid=False, passed=False, failure=str(e))
    want_header, want = target
    return dict(valid=True, passed=(header == want_header and notes == want),
                metadata_changed=header != want_header,
                missing=list((want - notes).elements()), extra=list((notes - want).elements()))


LIMIT = 4096


def plan(heldout):
    trials = []
    for j, case in enumerate(('repeated', 'nonrepeated') if heldout else ('demo',)):
        sources, base = inputs(case)
        for i, (task, instruction) in enumerate(TASKS.items()):
            target = expected(base, task)
            for fmt in (reversed(FORMATS) if (i + j) % 2 else FORMATS):
                request = (f'Edit this {FORMATS[fmt]}. Return only the complete file in the same '
                           f'format, without Markdown or explanation.\n\n{instruction} Preserve all '
                           'other events, timing, velocities and instruments.\n\nInput:\n').encode() + sources[fmt]
                trials.append((case, task, fmt, request, len(sources[fmt]), target))
    return trials


def with_reference(trials, skill=None):
    # Fixed general documentation only; never select passages by task.
    guides = {
        'ls': (ROOT / 'FORMAT.md').read_bytes().split(b'\n## Automation\n')[0].strip(),
        'events': next(line for line in (FIX.parent / 'README.md').read_bytes().splitlines()
                       if line.startswith(b'Baseline: **plain MIDI note event list**')),
    }
    if skill:
        text = skill.read_bytes()
        guides['ls'] = text[text.index(b'### Format quick reference\n'):].strip()
    return [(case, task, fmt, b'Format reference:\n' + guides[fmt] + b'\n\n' + request, size, target)
            for case, task, fmt, request, size, target in trials]


def fingerprint(trials):
    manifest = [[case, task, fmt, request.decode(), emit_events(target).decode()]
                for case, task, fmt, request, _, target in trials]
    return hashlib.sha256(json.dumps([LIMIT, manifest]).encode()).hexdigest()


def metrics(rows):
    counts = summarize(rows)
    counts['truncated'] = sum(r['truncated'] is True for r in rows)
    counts['finish_measured'] = sum(r['truncated'] is not None for r in rows)
    for key in ('score_tokens', 'source_bytes', 'prompt_bytes'):
        values = [r[key] for r in rows if r[key] is not None]
        counts[key] = {'observed_sum': sum(values) if values else None, 'measured': len(values)}
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', type=Path, required=True)
    parser.add_argument('--model', required=True)
    parser.add_argument('--heldout', action='store_true')
    context = parser.add_mutually_exclusive_group()
    context.add_argument('--reference', action='store_true', help='exploratory rerun of --heldout')
    context.add_argument('--skill', type=Path, help='shipped Leadsheet SKILL.md')
    parser.add_argument('--timeout', type=int, default=120)
    parser.add_argument('adapter', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    if args.adapter[:1] != ['--'] or len(args.adapter) < 2 or args.timeout <= 0:
        parser.error('expected positive timeout and -- COMMAND [ARG ...]')
    trials = plan(args.heldout)
    digest = fingerprint(trials)
    if args.heldout and digest != (FIX.parent / 'heldout/v1.sha256').read_text().strip():
        parser.error('frozen trial mismatch')
    if args.reference or args.skill:
        if not args.heldout:
            parser.error('reference conditions require --heldout')
        condition = 'skill' if args.skill else 'reference'
        trials = with_reference(trials, args.skill)
        digest = fingerprint(trials)
        if digest != (FIX.parent / f'heldout/{condition}-v1.sha256').read_text().strip():
            parser.error('frozen reference mismatch')
    if args.out.exists() or ROOT / 'eval' in args.out.resolve().parents:
        parser.error('choose a fresh directory outside eval/')
    args.out.mkdir(mode=0o700, parents=True)
    rows = []
    report = dict(protocol='paired-v1', model=args.model, timeout_s=args.timeout, results=rows,
                  sha256={p.name: hashlib.sha256(p.read_bytes()).hexdigest()
                          for p in (BRIDGE, Path(__file__), Path(__file__).with_name('run.py'))})
    report.update(plan_sha256=digest, planned=len(trials), suite='heldout-v1' if args.heldout else 'demo')
    if args.reference or args.skill:
        report['suite'] = f'exploratory-{condition}-v1'
    for case, task, fmt, request, size, target in trials:
        dest = args.out / (case if args.heldout else '') / f'{task}-{fmt}'
        dest.mkdir(parents=True)
        (dest / 'prompt.txt').write_bytes(request)
        row = dict(case=case, task=task, format=fmt, valid=None, passed=False, input_tokens=None,
                   output_tokens=None, source_bytes=size, prompt_bytes=len(request), limit=LIMIT,
                   score_tokens=None, truncated=None)
        try:
            answer = capture(args.adapter[1:], request, dest, args.timeout, row)
        except (ValueError, OSError) as e:
            row['error'] = str(e)
        else:
            (dest / f'output.{fmt}').write_bytes(answer)
            row.update(judge(answer, fmt, target))
        rows.append(row)
        print(json.dumps(row), flush=True)
        report['summary'] = {f: metrics([r for r in rows if r['format'] == f]) for f in FORMATS}
        (args.out / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    return int(not all(r['passed'] for r in rows))


if __name__ == '__main__':
    raise SystemExit(main())
