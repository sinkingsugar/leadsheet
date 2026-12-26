song: Undertow  tempo: 82.00  meter: 4/4  key: Dm  grid: 1/16
instruments: piano:0 velvet:4 air:89 sub:38 guitar:30 halo:27 drums:kit

// A melody in two breaths. The bottom string takes its accents later.
P1 piano@mp | >a3 e3 f2 z2 c3 A3 & [D,A,C]8 [F,A,]8 |
P2 piano@mp | >a3 e3 f2 z2 d4 c2 & [_B,FA]10 [FA]6 |
P3 piano@mp | g3 c3 a4 z2 g2 f2 & [F,A,C]8 [A,C]8 |
P4 piano@p | e4 d2 G4 z2 A2 c2 & [C,G,]8 [G,A,]8 |
P5 velvet@mp | [FAce]6 z [Ace]3 z2 [FAc]3 z |
P6 velvet@mp | [DFAc]6 z [FAc]3 z2 [DFA]3 z |
P7 velvet@mp | [Acg]6 z [Acf]3 z2 [GAc]3 z |
P8 velvet@mp | [GAde]6 z [Gce]3 z2 [GAd]3 z |
P9 sub@mf | D,,6 D,,2 z2 A,,3 C,2 z |
P10 sub@mf | _B,,,6 _B,,,2 z2 F,,3 A,,2 z |
P11 sub@mf | F,,6 F,,2 z2 C,3 A,,2 z |
P12 sub@mf | C,,6 C,,2 z2 G,,3 E,,2 z |
P13 drums@mp
  K |X... ..x. ..x. .o..|
  st |.... .... X... ....|
  h |x.o. x.oo x.o. x.2.|
P14 drums@mp ~P13
  K |X... ...x ..x. ...x|
  h |x.oo x.x. x..o x.3.|
  S |.... .... .... ..oo|
P15 air@p | [Ace]16 |
P16 air@p | [Acd]16 |
P17 halo@mf | >a3 e3 f2 z2 c3 A3 |
P18 halo@mf | a3 e3 f2 z2 d4 c2 |
P19 halo@mf | g3 c3 a4 z2 g2 f2 |
P20 halo@mf | e4 d2 G4 z6 |
P21 piano@p | e3 d3 A2 z8 |
// Drop D, 3+3+4+3+3 against a half-time backbeat
P22 guitar@f | [D,,A,,D,]2 z D,, z2 [D,,A,,]2 z2 [F,,C,]2 z [E,,B,,]2 z |
P23 guitar@f | [_B,,F,]2 z D,, z2 D,, D,, z2 [A,,E,]2 z [G,,D,]2 z |
P24 guitar@f | [F,,C,F,]2 z F,, z2 [F,,C,]2 z2 [A,,E,]2 z [G,,D,]2 z |
P25 guitar@f | [C,G,]2 z C, z2 [C,G,]2 z2 C, C, [E,,B,,]2 [F,,C,]2 |
P26 sub@f | D,,2 z D,, z2 D,,2 z2 F,,2 z E,,2 z |
P27 sub@f | _B,,,2 z D,, z2 D,,2 z2 A,,,2 z G,,2 z |
P28 sub@f | F,,2 z F,, z2 F,,2 z2 A,,2 z G,,2 z |
P29 sub@f | C,,2 z C,, z2 C,,2 z2 C,,2 E,,2 F,,2 |
P30 drums@f
  K |X..x ..X. ..x. .x..|
  S |.... ...o X... ...o|
  C |X... .... .... ....|
  O |.... x... x... x...|
P31 drums@f ~P30
  C |.... .... .... ....|
  K |X..x ..xx ..x. .x..|
  S |.... .... X..o ....|
P32 drums@f ~P30
  K |X..x ..x. ..xx x.x.|
  S |.... ...o X... xx..|
  T3 |.... .... ..xx ....|
  T5 |.... .... .... ..xx|
P33 guitar@ff | [D,,A,,D,]2 z D,, z2 D,,2 z2 [A,,E,]2 z [_B,,F,]2 z |
P34 guitar@ff | [C,G,]2 z C, z2 [D,,A,,D,]4 z6 |
P35 drums@f
  K |X..x ..X. .... ....|
  S |.... ..X. .... ....|
  C |.... ..X. .... ....|
P36 sub@f | C,,2 z C,, z2 D,,4 z6 |
P37 piano@p | a3 e3 f2 z2 c3 A3 & [_B,F]16 |
P38 piano@pp | [D,A,Ce]16 |
P39 sub@f | D,,2 z D,, z2 D,,2 z2 A,,2 z _B,,2 z |

arrangement:
  surface: [P1]
  glint: [P2+P16]
  pulse: [P5+P9+P13]
  low: [P6+P10+P14]
  drift: [P7+P11+P13+P19]
  breath: [P8+P12+P14+P20]
  bloom: [P5+P9+P13+P17+P15]
  ache: [P6+P10+P14+P18+P16]
  rise: [P7+P11+P13+P19+P15]
  cut: [P21]
  fall: [P22+P26+P30]
  drag: [P23+P27+P31]
  open: [P24+P28+P30+P19]
  fill: [P25+P29+P32+P20]
  crest: [P33+P39+P30+P17+P15]
  crest: [P23+P27+P31+P18+P16]
  crest: [P24+P28+P30+P19+P15]
  choke: [P34+P36+P35]
  ash: [P37]
  home: [P38]
