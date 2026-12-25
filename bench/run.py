"""One independent, zero-shot completion per Leadsheet edit task."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import time

ROOT = Path(__file__).resolve().parents[1]
TASKS = ('drum-edit', 'extend-4-bars', 'reharmonize', 'repair', 'transpose-up-2')
TOKENS = ('input_tokens', 'output_tokens')


def prompt(task):
    # Positive allowlist. No generic directory/context collection.
    return (b'Edit this Leadsheet file. Return only the complete .ls source, '
            b'without Markdown or explanation.\n\n'
            + (task / 'instruction.txt').read_bytes() + b'\nInput:\n'
            + (task / 'input.ls').read_bytes())


def capture(command, request, dest, timeout, row):
    with tempfile.TemporaryDirectory() as cwd:
        start = time.monotonic()
        try:
            proc = subprocess.run(command, input=request, cwd=cwd, timeout=timeout,
                                  capture_output=True, env=(dict(os.environ, BENCH_MAX_TOKENS=str(row['limit']))
                                                            if 'limit' in row else None))
        except subprocess.TimeoutExpired as e:
            (dest / 'stdout').write_bytes(e.stdout or b'')
            (dest / 'stderr').write_bytes(e.stderr or b'')
            raise ValueError('adapter timeout') from e
        finally:
            row['wall_ms'] = round((time.monotonic() - start) * 1000)
    (dest / 'stdout').write_bytes(proc.stdout)
    (dest / 'stderr').write_bytes(proc.stderr)
    if proc.returncode:
        raise ValueError(f'adapter exit {proc.returncode}')
    reply = json.loads(proc.stdout.decode('utf-8'))
    if not isinstance(reply, dict):
        raise ValueError('expected JSON object')
    usage = reply.get('usage') or {}
    for key in TOKENS:
        value = usage.get(key) if isinstance(usage, dict) else None
        if type(value) is int and value >= 0:
            row[key] = value
    if 'patch_tokens' in row and isinstance(usage, dict):
        for key in ('patch_tokens', 'cached_tokens'):
            count = usage.get(key)
            if type(count) is int and count >= 0:
                row[key] = count
    if 'truncated' in row:
        reason = reply.get('finish_reason')
        row['finish_reason'] = reason if isinstance(reason, str) else None
        row['truncated'] = {'length': True, 'stop': False}.get(row['finish_reason'])
        count = usage.get('score_tokens') if isinstance(usage, dict) else None
        if type(count) is int and count >= 0:
            row['score_tokens'] = count
    output = reply.get('output')
    if not isinstance(output, str) or not output.strip():
        raise ValueError('missing or empty output')
    return output.encode('utf-8')


def score(cli, task, dest, output, row):
    # A private one-task suite makes eval's sample-output fallback impossible.
    suite = dest / 'suite'
    case = suite / task.name
    case.mkdir(parents=True)
    for name in ('input.ls', 'constraints.json', 'target.ls'):
        if name != 'target.ls' or task.name == 'repair':
            shutil.copyfile(task / name, case / name)
    answer = case / 'output.ls'
    answer.write_bytes(output)
    check = subprocess.run([cli, 'check', answer, '--json'], capture_output=True)
    (dest / 'check.json').write_bytes(check.stdout)
    (dest / 'check.stderr').write_bytes(check.stderr)
    if check.returncode not in (0, 1):
        raise ValueError('check failed to run')
    payload = json.loads(check.stdout)
    valid = payload.get('ok') if isinstance(payload, dict) else None
    if valid is not (check.returncode == 0):
        raise ValueError('unexpected check result')
    row['valid'] = valid
    result = subprocess.run([cli, 'eval', suite], capture_output=True)
    (dest / 'eval.txt').write_bytes(result.stdout)
    (dest / 'eval.stderr').write_bytes(result.stderr)
    lines = result.stdout.decode().splitlines()
    # Diagnostics can include indented help lines. Keep them in eval.txt.
    failures = [line for line in lines if line.startswith(f'FAIL  {task.name} :: ')]
    if result.returncode != int(bool(failures)) or not lines:
        raise ValueError('unexpected eval result')
    if not failures and not all(line.startswith(f'PASS  {task.name} :: ') for line in lines):
        raise ValueError('expected PASS rows')
    row['failures'] = failures
    row['passed'] = valid and not failures


def summarize(rows):
    counts = {'attempted': len(rows), 'passed': sum(r['passed'] for r in rows),
              'valid': sum(r['valid'] is True for r in rows),
              'validity_measured': sum(r['valid'] is not None for r in rows),
              'errors': sum('error' in r for r in rows)}
    for key in TOKENS:
        values = [r[key] for r in rows if r[key] is not None]
        counts[key] = {'measured': len(values), 'observed_sum': sum(values) if values else None}
    return counts


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--out', required=True, type=Path)
    parser.add_argument('--model', required=True, help='model revision and decoding settings')
    parser.add_argument('--cli', default=ROOT / 'target.nosync/debug/leadsheet', type=Path)
    parser.add_argument('--task', action='append', choices=TASKS)
    parser.add_argument('--timeout', type=int, default=120)
    parser.add_argument('adapter', nargs=argparse.REMAINDER)
    args = parser.parse_args()
    tasks = args.task or TASKS
    if args.adapter[:1] != ['--'] or len(args.adapter) < 2:
        parser.error('expected -- COMMAND [ARG ...]')
    if args.timeout <= 0 or len(set(tasks)) != len(tasks):
        parser.error('use positive timeout and unique tasks')
    if not args.cli.is_file() or ROOT / 'eval' in (args.out.resolve(), *args.out.resolve().parents):
        parser.error('build the CLI and select an output outside eval/')
    try:
        args.out.mkdir(parents=True, mode=0o700)
    except FileExistsError:
        parser.error('output already exists')
    rows = []
    report = {'protocol': 'zero-shot-v1', 'model': args.model, 'timeout_s': args.timeout,
              'cli_sha256': hashlib.sha256(args.cli.read_bytes()).hexdigest(),
              'runner_sha256': hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
              'tasks': tasks, 'results': rows}
    for name in tasks:
        task = ROOT / 'eval' / name
        dest = args.out / name
        dest.mkdir()
        row = dict(task=name, valid=None, passed=False, input_tokens=None, output_tokens=None)
        rows.append(row)
        try:
            request = prompt(task)
            (dest / 'prompt.txt').write_bytes(request)
            output = capture(args.adapter[1:], request, dest, args.timeout, row)
            score(args.cli, task, dest, output, row)
        except (OSError, ValueError) as e:
            row['error'] = str(e)
        print(json.dumps(row), flush=True)
        report['summary'] = summarize(rows)
        (args.out / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    print(json.dumps(report['summary']))
    return int(not all(r['passed'] for r in rows))


if __name__ == '__main__':
    raise SystemExit(main())
