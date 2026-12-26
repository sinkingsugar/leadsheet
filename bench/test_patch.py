import json
import unittest

import patch


class Patch(unittest.TestCase):
    def test_bounds_and_simultaneous_application(self):
        self.assertEqual(patch.apply(b'abc', b'[["a","b"],["b","x"]]'), b'bxc')
        for pairs in ([], [['', 'a']], [['aa', 'b']], [['ab', 'x'], ['b', 'y']],
                      [['z', 'x']], [['b', 'x' * 241]], [['a' * 161, 'b']], [['b', 4]]):
            with self.assertRaises(ValueError):
                patch.apply(b'a' * 161 + b'b', json.dumps(pairs).encode())

    def test_scope_and_preservation(self):
        sources, base = patch.p.inputs('repeated')
        targets = patch.targets(base)
        lane = 'h |..x. x... ..o. ..x.|'
        changed = 'h |..x. x... ..o. ....|\n  O |.... .... .... ..x.|'
        stack = '[P1+P2+P3]'
        edits = {'all': [[lane, changed]], 'one': [
            ['arrangement:', 'P4 drums ~P3\n  ' + changed + '\n\narrangement:'],
            [stack + ' x3', stack + '\n  [P1+P2+P4]\n  ' + stack]]}
        for scope, target in targets.items():
            ticks = [7200] if scope == 'one' else [3360, 7200, 11040]
            events = [[f'drums {t} 240 42', f'drums {t} 240 46'] for t in ticks]
            for fmt, pairs in [('ls', edits[scope]), ('events', events)]:
                out = patch.apply(sources[fmt], json.dumps(pairs).encode())
                self.assertTrue(patch.p.judge(out, fmt, target)['passed'])
                wrong = targets['all' if scope == 'one' else 'one']
                self.assertFalse(patch.p.judge(out, fmt, wrong)['passed'])
                self.assertFalse(patch.p.judge(out.replace(b'116.00', b'117.00'), fmt, target)['passed'])
