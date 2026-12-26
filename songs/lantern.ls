song: lantern  tempo: 104.00  meter: 4/4  key: Am  grid: 1/16
instruments: lead:73 bass:33 drums:kit

// most of the tune grows from this bar
motif  lead | A2 c2 e4 d2 c2 A4 |
root   bass | A,,8 E,,8 |
groove drums
  K |X... .... x.x. ....|
  S |.... x... .... x...|
  h |x.x. x.x. x.x. x.x.|
fill   drums ~groove
  S |.... x... ..o. x.xx|

arrangement:
  intro: [motif+root]
  verse: [motif+root+groove] x3
  turn: [motif+root+fill]
  lift: [motif:t12+root+groove] x2
  outro: [motif:t-12:s2+root:s2]
