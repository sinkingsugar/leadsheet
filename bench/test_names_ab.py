import unittest
import names_ab as n


class Names(unittest.TestCase):
    def test_freeze_and_pairing(self):
        trials = n.plan()
        self.assertEqual(n.fingerprint(trials), n.LOCK.read_text().strip())
        for a, b in zip(trials[::2], trials[1::2]):
            self.assertEqual(a[2].split(b'Input:')[0], b[2].split(b'Input:')[0])
            self.assertEqual(a[3], b[3])
            self.assertNotEqual(a[1], b[1])

    def test_controls(self):
        src = n.sources()['named']
        graph = n.structure(src)
        base = n.p.parse_events(n.p.project(src))
        one = src.replace(b'arrangement:', b'last drums ~stride-break\n  h |..x. x.x. ..x. x...|\n  O |.... .... .... ..x.|\narrangement:').replace(
            b'stride-break] x4', b'stride-break] x2\n  [answer+anchor+last]\n  [answer+anchor+stride-break]')
        reed = src.replace(b'arrangement:', b'rise reed ~call-high | D4 z2 c2 A4 A4 |\narrangement:').replace(
            b'stride-fill] x4', b'stride-fill]\n  [rise+anchor-up+stride-fill]\n  [call-high+anchor-up+stride-fill] x2')
        family = src.replace(b'h |..x. x.x. ..x. x.x.|', b'h |.... x.x. ..x. x.x.|\n  O |..x. .... .... ....|')
        low = src.replace(b'z4 F,,4', b'z4 G,,4')
        for task, answer in zip(n.TASKS, [one, reed, family, low], strict=True):
            with self.subTest(task=task):
                goal = n.target(base, task)
                self.assertTrue(n.p.judge(answer, 'ls', goal)['passed'])
                self.assertFalse(n.p.judge(src, 'ls', goal)['passed'])
                self.assertTrue(n.p.judge(answer.replace(b'dawn:', b'start:'), 'ls', goal)['passed'])
                self.assertTrue(n.preserved(graph, n.structure(answer), task, 'named'))
                self.assertFalse(n.preserved(graph, n.structure(answer.replace(b'dawn:', b'start:')), task, 'named'))
