import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

import paired as p
from paired_fake import edit


class Paired(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.sources, cls.base = p.inputs()

    def answer(self, task, fmt):
        return edit(p.TASKS[task] + '\nInput:\n' + self.sources[fmt].decode()).encode()

    def rejected(self, task, fmt, answer):
        result = p.judge(answer, fmt, p.expected(self.base, task))
        self.assertTrue(result['valid'], result)
        self.assertFalse(result['passed'], result)

    def test_roundtrips_and_exact_delta(self):
        self.assertEqual(sum(self.base[1].values()), 42)
        for task, count in [('hat', 1), ('transpose', 12)]:
            target = p.expected(self.base, task)
            self.assertEqual(sum((target[1] - self.base[1]).values()), count)
            ls = self.answer(task, 'ls')
            events = self.answer(task, 'events')
            self.assertEqual(p.parse_events(p.project(ls)), target)
            self.assertEqual(p.parse_events(p.project(p.project(ls, '--fmt'))), target)
            self.assertEqual(p.parse_events(events), target)
            self.assertEqual(p.parse_events(p.emit_events(p.parse_events(events))), target)
            for fmt, source in self.sources.items():
                self.rejected(task, fmt, source)

    def test_wrong_repeat_global_edit_and_collateral_damage(self):
        good = self.answer('hat', 'ls')
        wrong = good.replace(b'P2+P4]', b'P2+P3]').replace(b'P2+P3]', b'P2+P4]', 1)
        for bad in (wrong, good.replace(b'P2+P3]', b'P2+P4]'),
                    good.replace(b'D,,10', b'E,,10'), good.replace(b'X...', b'x...'),
                    good.replace(b'bass:33', b'bass:34'), good.replace(b'108.00', b'109.00')):
            self.rejected('hat', 'ls', bad)
        good = self.answer('hat', 'events')
        for bad in (good + b'drums 7200 240 46 96\n', good.replace(b'7200', b'7201'),
                    good.replace(b'240 46', b'239 46'), good.replace(b'46 96', b'46 95'),
                    good.replace(b'drums 0 240 36 112\n', b'')):
            self.rejected('hat', 'events', bad)

    def test_transpose_preserves_rhythm_and_other_tracks(self):
        good = self.answer('transpose', 'ls')
        self.rejected('transpose', 'ls', good.replace(b'^F3 A3', b'^F2 A4'))
        self.rejected('transpose', 'ls', good.replace(b'^c4', b'c4'))
        events = self.answer('transpose', 'events')
        self.rejected('transpose', 'events', events.replace(b'720 66', b'720 64', 1))
        self.rejected('transpose', 'events', events.replace(b'240 42', b'240 46'))

    def test_malformed(self):
        for fmt, bad in [('ls', b'not source'), ('events', self.sources['events'] + b'lead 0 1 128 96\n')]:
            self.assertFalse(p.judge(bad, fmt, self.base)['valid'])

    def test_frozen_plan(self):
        trials = p.plan(True)
        self.assertEqual(len(trials), 8)
        frozen = (p.FIX.parent / 'heldout/v1.sha256').read_text().strip()
        self.assertEqual(p.fingerprint(trials), frozen)
        self.assertNotEqual(p.fingerprint(trials[::-1]), frozen)
        for a, b in zip(trials[::2], trials[1::2]):
            self.assertEqual(a[:2], b[:2])
            self.assertNotEqual(a[2], b[2])
            self.assertEqual(a[-1], b[-1])
            self.assertEqual(a[3].split(b'\n\n')[1], b[3].split(b'\n\n')[1])

    def test_reference_matches_snapshot(self):
        # paired.py reads the live spec and its bytes are pinned by other freezes:
        # new FORMAT material goes after "## Automation".
        live = (p.ROOT / 'FORMAT.md').read_bytes().split(b'\n## Automation\n')[0].strip()
        self.assertEqual(live + b'\n', (p.FIX.parent / 'heldout/reference-v1.format.md').read_bytes())

    def test_reference_is_frozen_prefix_only(self):
        base = p.plan(True)
        followup = p.with_reference(base)
        frozen = (p.FIX.parent / 'heldout/reference-v1.sha256').read_text().strip()
        self.assertEqual(p.fingerprint(followup), frozen)
        prefixes = {}
        for a, b in zip(base, followup):
            self.assertEqual(a[:3] + a[4:], b[:3] + b[4:])
            self.assertTrue(b[3].endswith(a[3]))
            prefix = b[3][:-len(a[3])]
            self.assertNotIn(b'\nInput:\n', prefix)
            self.assertEqual(prefixes.setdefault(a[2], prefix), prefix)

    def test_heldout_limits_and_measurements(self):
        code = '''import sys, os, json
assert os.environ['BENCH_MAX_TOKENS'] == '4096'
source = sys.stdin.read().split('\\nInput:\\n')[1]
reason = 'length' if source.startswith('song:') else 'stop'
print(json.dumps(dict(output=source, finish_reason=reason,
                      usage=dict(score_tokens=10,input_tokens=20,output_tokens=30))))
'''
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / 'trial'
            result = subprocess.run([sys.executable, '-B', p.__file__, '--heldout', '--model',
                                     'TEST', '--out', out, '--', sys.executable, '-c', code],
                                    capture_output=True)
            self.assertEqual(result.returncode, 1)
            report = json.loads((out / 'report.json').read_bytes())
            for fmt, counts in report['summary'].items():
                self.assertEqual(counts['finish_measured'], 4)
                self.assertEqual(counts['truncated'], 4 if fmt == 'ls' else 0)
                self.assertEqual(counts['score_tokens']['observed_sum'], 40)
                self.assertEqual(counts['input_tokens']['observed_sum'], 80)
                self.assertEqual(counts['valid'], 4)
                self.assertEqual(counts['passed'], 0)
                self.assertGreater(counts['prompt_bytes']['observed_sum'],
                                   counts['source_bytes']['observed_sum'])

    def test_adapter(self):
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp) / 'trial'
            subprocess.run([sys.executable, '-B', p.__file__, '--model', 'TEST', '--out', out,
                            '--', sys.executable, p.FIX.parent / 'paired_fake.py'],
                           check=True, capture_output=True)
            report = json.loads((out / 'report.json').read_bytes())
            for fmt in p.FORMATS:
                self.assertEqual(report['summary'][fmt]['passed'], 2)
                self.assertEqual(report['summary'][fmt]['input_tokens']['measured'], 0)
                for task in p.TASKS:
                    prompt = (out / f'{task}-{fmt}' / 'prompt.txt').read_bytes()
                    self.assertEqual(prompt.split(b'\nInput:\n')[1], self.sources[fmt])


if __name__ == '__main__':
    unittest.main()
