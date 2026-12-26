"""Offline plumbing test ONLY. Repeat the arrangement; otherwise echo input."""

import json
from pathlib import Path
import sys

assert not list(Path.cwd().iterdir())
Path('marker').touch()  # next invocation must see a fresh directory
source = sys.stdin.buffer.read().decode().split('\nInput:\n', 1)[1]
print(json.dumps({'output': source.replace('x8\n', 'x12\n')}))
