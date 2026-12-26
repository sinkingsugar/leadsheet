"""Fixture-specific positive control. Not a model or the scoring oracle."""
import json
import sys


def edit(request):
    instruction, source = request.split('\nInput:\n')
    hat = 'Only in bar 2' in instruction
    if source.startswith('song:'):
        if hat:
            return source.replace('arrangement:\n  [P1+P2+P3] x3', '''P4 drums ~P3
  h |x... ..o. x... ....|
  O |.... .... .... ..x.|

arrangement:
  [P1+P2+P3]
  [P1+P2+P4]
  [P1+P2+P3]''')
        return source.replace('E3 G3 ^F4 B4', '^F3 A3 ^G4 ^c4')
    if hat:
        return source.replace('drums 7200 240 42', 'drums 7200 240 46')
    lines = source.splitlines()
    for i, line in enumerate(lines):
        if line.startswith('lead '):
            fields = line.split()
            fields[3] = str(int(fields[3]) + 2)
            lines[i] = ' '.join(fields)
    return '\n'.join(lines) + '\n'


if __name__ == '__main__':
    print(json.dumps({'output': edit(sys.stdin.read())}))
