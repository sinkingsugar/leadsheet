song: tide  tempo: 119.00  meter: 4/4  grid: 1/16
instruments: reed:68 low:35 drums:kit

call reed | D4 z2 A2 F4 E4 |
anchor low | D,,6 A,,2 z4 C,4 |
stride drums
  K |x... ...x ..x. ....|
  S |.... x... .... x...|
  h |..x. x.x. ..x. x.x.|
answer reed | F4 z2 A2 E4 D4 |
drift low | F,,6 C,2 z4 A,,4 |
stride-fill drums ~stride
  S |.... x... .... x.xx|
call-high reed ~call | D4 z2 c2 A4 G4 |
anchor-up low ~anchor | D,,6 A,,2 z4 E,4 |
skip drums
  K |x... .... x.x. ....|
  S |.... x... ..o. x...|
  h |x.x. ..x. x.x. ..x.|
answer-high reed ~answer | F4 z2 c2 G4 F4 |
turn low | G,,6 D,2 z4 F,,4 |
stride-break drums ~stride-fill
  K |x... .... .... ..x.|
skip-fill drums ~skip
  S |.... x... ..o. x.xx|

arrangement:
  dawn: [call+anchor+stride] x3
  [answer+drift+stride-fill]
  climb: [call-high+anchor-up+skip] x3
  [answer-high+turn+skip-fill]
  crest: [answer+anchor+stride-break] x4
  [call+turn+stride-fill] x2
  ebb: [answer-high+drift+skip] x3
  [call-high+anchor+skip-fill]
  return: [call-high+anchor-up+stride-fill] x4
  [answer+turn+stride-break]
  [call+anchor+stride]
