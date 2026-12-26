### Leadsheet edit reference — names candidate

Return the whole .ls score. Keep the input's identifier style, order, labels and reuse.

```
song: spark  tempo: 104.00  meter: 4/4  grid: 1/16
instruments: bell:10 kit:kit

chime bell | z2 G2 d4 B8 |
pulse kit
  K |x... ..x. .... ....|
  h |x.x. x.x. x.x. x.x.|
breakout kit ~pulse
  K |x... ..x. .... x...|
arrangement:
  first: [chime+pulse] x2
  [chime+breakout]
```

The identical numbered example uses P1 for chime, P2 for pulse, P3 for breakout, including `P3 kit ~P2`, `[P1+P2] x2` and `[P1+P3]`. IDs are either P plus digits or case-sensitive names starting with an ASCII letter, then letters, digits, underscore or hyphen. Avoid P/b plus digits in either case, z and keywords as names. Define once before use across all instruments. Row labels before `:` are not IDs. `+` stacks parts; xN repeats the stack N times (default once). Rows play in order. Count each 4/4 bar as 16 cells, four per beat.

Melody: C D E F G A B = 60 62 64 65 67 69 71. Lowercase up an octave, comma down one, ^ sharp or _ flat once per note. Suffix counts cells, z rest. GM drum lanes K kick 36, S snare 38, h closed hat 42, O open hat 46. Ignore spaces, . silence, x normal, X accent, o ghost. Drum ~base inherits all lanes except those rewritten in full. Follow chains back to the last override of each lane. Melodic ~base just documents kinship; write all notes.

Map bar ranges to rows before editing. Check every later reuse and inherited lane. For one exception use a fresh ID and split the row into before, exception and after (omit empty slices); preserve other simultaneous parts. For a shared edit change the definition once. Verify silently that only requested events changed.
