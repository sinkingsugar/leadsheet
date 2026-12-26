"""Offline integration tests against the built Rust CLI."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent


class Runner(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.out = Path(tmp.name) / 'trial'

    def invoke(self, adapter, *options, status=1):
        cmd = [sys.executable, HERE / 'run.py', '--out', self.out, '--model', 'TEST',
               *options, '--', sys.executable, *adapter]
        result = subprocess.run(cmd, capture_output=True)
        self.assertEqual(result.returncode, status, result)
        return json.loads((self.out / 'report.json').read_bytes())

    def test_isolation_and_semantics(self):
        report = self.invoke([HERE / 'fake.py'])
        self.assertEqual(report['summary']['attempted'], 5)
        self.assertEqual(report['summary']['valid'], 4)
        self.assertEqual(report['summary']['errors'], 0)
        self.assertEqual([r['task'] for r in report['results'] if r['passed']], ['extend-4-bars'])
        self.assertIsNone(report['summary']['input_tokens']['observed_sum'])
        for row in report['results']:
            task = row['task']
            self.assertNotEqual(task, 'transcription-grid')
            src = HERE.parent / 'eval' / task
            expected = (b'Edit this Leadsheet file. Return only the complete .ls source, '
                        b'without Markdown or explanation.\n\n' + (src / 'instruction.txt').read_bytes()
                        + b'\nInput:\n' + (src / 'input.ls').read_bytes())
            self.assertEqual((self.out / task / 'prompt.txt').read_bytes(), expected)
            self.assertFalse((self.out / task / 'suite' / task / 'sample-output.ls').exists())
        self.assertEqual(report, self.invoke([HERE / 'fake.py'], status=2))

    def test_no_cleanup_or_fallback(self):
        code = '''import sys, json
if 'song: repair' in sys.stdin.read():
    print('broken protocol')
else:
    print(json.dumps(dict(output='```ls\\n```',usage=dict(input_tokens=0,output_tokens=3))))
'''
        report = self.invoke(['-c', code], '--task', 'repair', '--task', 'transpose-up-2')
        first, second = report['results']
        self.assertIsNone(first['valid'])
        self.assertFalse((self.out / 'repair/suite').exists())
        self.assertIs(second['valid'], False)
        self.assertIn('missing-header', second['failures'][0])
        self.assertEqual(report['summary']['passed'], 0)
        self.assertEqual(report['summary']['errors'], 1)
        self.assertEqual(report['summary']['input_tokens'], {'observed_sum': 0, 'measured': 1})
        self.assertEqual(report['summary']['output_tokens'], {'observed_sum': 3, 'measured': 1})

    def test_adapter_errors(self):
        for code in ('print("{}")', 'raise SystemExit(4)', 'import time; time.sleep(10)'):
            with self.subTest(code=code):
                self.out = self.out / 'next'
                report = self.invoke(['-c', code], '--task', 'repair', '--timeout', '1')
                self.assertEqual(report['summary']['validity_measured'], 0)
                self.assertEqual(report['summary']['errors'], 1)
                self.assertEqual(report['summary']['passed'], 0)

    def test_success_and_replay(self):
        report = self.invoke([HERE / 'fake.py'], '--task', 'extend-4-bars', status=0)
        self.assertEqual(report['summary']['passed'], 1)
        subprocess.run([HERE.parent / 'target.nosync/debug/leadsheet', 'eval',
                        self.out / 'extend-4-bars/suite'], check=True, capture_output=True)


if __name__ == '__main__':
    unittest.main()
