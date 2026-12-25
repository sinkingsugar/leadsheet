"""Fresh matched local smoke. Generate once, then score saved answers offline."""
import json
from pathlib import Path
import sys
import paired as p

CASES = [
    ('larch', 'twig', 'E2 z2 G4 D4 A4', 'an octave higher', 'e2 z2 g4 d4 a4', ':t12'),
    ('slate', 'P7', 'G4 z2 B2 F4 D4', 'with every duration doubled including rests', 'G8 z4 B4 | F8 D8', ':s2'),
    ('cove', 'foam', 'A2 F4 z2 D2 E6', 'an octave lower AND with all durations doubled including rests', 'A,4 F,8 z4 | D,4 E,12', ':t-12:s2'),
]
GUIDE = '''Edit this Leadsheet. Output only the whole file, no Markdown. Keep existing definitions and rows unchanged. Pitches C D E F G A B ascending; lowercase is one octave higher, comma lowers an octave. z is rest. Duration numbers count cells, 16 per bar. Multi-bar definition: id lead | bar | bar |. Row [id] plays all bars. Row suffixes on the id inside brackets: :tN shifts semitones (negative down), :sN multiplies all durations and bar count. Combine in that order.\n'''


def trials():
    for i, (name, ref, notes, change, explicit, suffix) in enumerate(CASES):
        head = (f'song: {name}  tempo: 107.00  meter: 4/4  grid: 1/16\ninstruments: lead:74\n'
                f'{ref} lead | {notes} |\n')
        rows = f'arrangement:\n  [{ref}]\n'
        fresh = 'P8' if ref == 'P7' else 'echo'
        control = head + f'{fresh} lead | {explicit} |\n' + rows + f'  [{fresh}]\n'
        compact = head + rows + f'  [{ref}{suffix}]\n'
        arms = [('transform', 'Use suffixes on the existing reference, no new definition.'),
                ('explicit', 'Use one new definition with explicit notes, no suffixes.')]
        for arm, rule in arms[::(-1)**i]:
            prompt = GUIDE + f'Append one row replaying the phrase {change}. {rule}\nInput:\n' + head + rows
            yield name, arm, prompt.encode(), control.encode(), compact.encode()


def main(root, generate):
    if generate:
        root.mkdir(parents=True)
    for name, arm, prompt, control, compact in trials():
        dest = root / f'{name}-{arm}'
        if generate:
            dest.mkdir()
            (dest/'prompt').write_bytes(prompt)
            row = dict(limit=4096, truncated=None)
            try:
                answer = p.capture([sys.executable, Path(__file__).resolve().with_name('local_llama.py')], prompt, dest, 300, row)
            except ValueError as exc:
                row['error'] = str(exc)
                answer = b''
            (dest/'output.ls').write_bytes(answer)
            (dest/'usage.json').write_text(json.dumps(row))
        else:
            assert (dest/'prompt').read_bytes() == prompt
            goal = p.parse_events(p.project(control))
            assert goal == p.parse_events(p.project(compact))
            row = json.loads((dest/'usage.json').read_text())
            answer = (dest/'output.ls').read_bytes()
            row.update(p.judge(answer, 'ls', goal) if answer else dict(passed=False))
            if row.get('valid'):
                graph = json.loads(p.project(answer, '--structure'))
                expected = json.loads(p.project(compact if arm == 'transform' else control, '--structure'))
                if arm == 'explicit' and len(graph['defs']) == 2:
                    expected['defs'][1][0] = expected['rows'][1][1][0] = graph['defs'][1][0]
                row['structure'] = graph == expected
        print(name, arm, json.dumps(row), flush=True)


if __name__ == '__main__':
    main(Path(sys.argv[1]), sys.argv[2:] == ['--generate'])
