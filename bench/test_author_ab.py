import unittest

import author_ab as ab
import paired


SCORE = b'''song: unit  tempo: 104.00  meter: 4/4  grid: 1/16
instruments: flute:73 cello:42
P1 flute | >D4 E4 F8 |
P2 flute | G4 E4 D8 |
P3 cello | D,16 |
arrangement:
  [P1+P3]
  [P2+P3]
  [P1+P3] x2
'''


class AuthorTests(unittest.TestCase):
    def test_reference_example(self):
        demo = ab.GUIDE.read_bytes().split(b'```')[1].strip()
        before = paired.parse_events(paired.project(demo))
        self.assertEqual(before, paired.parse_events(paired.project(paired.project(demo, '--fmt'))))

    def test_composition(self):
        self.assertTrue(ab.compose(SCORE)['passed'])
        self.assertFalse(ab.compose(b'```\n' + SCORE + b'```')['valid'])
        for check, old, new in [
            ('metadata', b'104.00', b'114.00'),
            ('registers', b'D,16', b'd16'),
            ('dynamics', b'>D', b'D'),
            ('cello_attacks', b'[P2+P3]', b'[P2]'),
            ('flute_attacks', b'G4 E4', b'G8'),
            ('answer_changes', b'G4 E4 D8', b'D4 E4 F8'),
            ('return_exact', b'[P1+P3] x2', b'[P2+P3]\n  [P1+P3]'),
        ]:
            with self.subTest(check=check):
                result = ab.compose(SCORE.replace(old, new))
                self.assertTrue(result['valid'])
                self.assertFalse(result['passed'])
                self.assertEqual([k for k, v in result['checks'].items() if not v], [check])
