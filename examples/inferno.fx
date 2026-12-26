// Backdraft. Use heat.value to tune the jets, sparks and report together.
scene "Backdraft" dur=2.5s fps=60 size=900x600 seed=73 bloom=.71
mark hit 500ms
let heat 1
let coal #ff4918
let honey #ffbc49
point match 1.29,1.48,.28
point vent -1.76,.31,-.48

// The match spits twice before it catches.
halo pilot pos=match at=hit-396ms dur=229ms radius=~.07,.4,.15,.72,.1 color=$coal accent=$honey spill=.72
sparks snip pos=match at=hit-335ms dur=364ms count=16 direction=-1,.65,0 spread=56 color=$coal speed=4.6
trail fuse from=match to=vent at=hit-248ms dur=400ms sweep=.62 bend=.36 sway=.73 width=.096 count=4 color=$coal accent=$honey spill=.64
sparks powder pos=vent at=hit-55ms dur=392ms color=$honey spread=80 count=21 speed=6.4

// Fast compression front, then ash carried by the leading shoulder.
wave compression pos=foot at=hit dur=373ms color=$coal accent=$honey radius=2.31 width=.088 jitter=.16 power=.78
dust ash pos=vent at=hit dur=1.44s count=32 color=#a47463 accent=#ed9e64 width=.32 speed=8.2 drag=3.95 spread=100 gravity=1.4 direction=-1,.28,0
smoke flue pos=vent at=hit dur=1.69s grid=176 radius=1.57,3.33,3.42,3.56,3.6 color=#4a3838 angle=28 turbulence=2.2 wind=-.18
ink soot pos=-2.45,1.47,-.38 at=hit+72ms dur=1.81s grid=168 radius=.72,2.75,3.2,3.5,3.30,3.41 x=0,-.91 y=~0,1.4,1.91,2.2,2.44 color=#130f18 turbulence=2.25 angle=27 wind=-.22

// The same rolling surface masks two temperatures.
let roll .56,2.65,2.98,2.98,2.89,2.86
let lift 0,1.43,1.68,1.97,2.13,2.24
point crown -2.02,1.16,-.72
field mantle pos=crown at=hit+70ms dur=1.47s bias=.1 radius=$roll x=0,-1.25 y=$lift blend=over color=#31232a fade_in=90ms seed=92 fade_out=750ms expr="smoothstep(.68,.49,r+.61*(fbm(x*3.6,y*3.6-2*t)-.5)+.025*cos(7*a+8*t))"
field pockets pos=crown at=hit+70ms dur=1.47s bias=.1 radius=$roll x=0,-1.25 y=$lift mask=mantle color=#e8590e seed=92 fade_out=800ms power=1.69,1.22,.52,.11,0 expr="smoothstep(.16,.6,fbm(6*x+2*fbm(5*x,5*y-2*t),6*y-4*t)-.28*r-.28*t)"
field blisters pos=crown at=hit+70ms dur=1.47s bias=.1 radius=$roll x=0,-1.25 y=$lift mask=mantle color=#ea9528 seed=92 power=1,1.98,.52,0,0 expr="smoothstep(.53,.85,fbm(6*x+2*fbm(5*x,5*y-2*t),6*y-4*t)-.13*r)"

// A crosswind jet escapes under the hot cap. Hold the source on the floor.
light pool pos=vent at=hit-1f dur=1.09s y=.4 radius=4.4 color=#ff5c21 power=0:0,.02:3.25,.08:1,.32:2.1,.65:1.2,1:0
flash pop pos=vent at=hit dur=153ms radius=1.62 color=$honey accent=#ffeeb2 angle=-6 count=7 power=1.5 spill=.46 bias=1.2
fire flank pos=vent at=hit dur=777ms radius=.89,2.86,2.8,2.68 angle=62,50,41 color=#bd8851 grid=144 wind=.09 turbulence=2.63 power=.42 spill=.35 force=$heat
fire column pos=vent at=hit dur=1.07s radius=.82,3.22,3.49,3.25,3.15,3.03 angle=26,16,15,12,9 grid=192 color=#cbdaf5 wind=-.21 turbulence=1.91 power=.4,.31,.35,.29,.16 spill=.68 force=$heat
fire kick pos=vent at=hit+87ms dur=746ms radius=1.12,2.42,2.66,2.53 angle=-18,-9,5 color=#bc9667 grid=144 wind=.24 turbulence=2.17 power=.31 spill=.36
fire floorJet pos=vent at=hit+45ms dur=925ms radius=.92,1.4,1.35,1.22 x=0,-1.4 y=0,-.13 angle=20,39,43 grid=128 wind=-.48 turbulence=1.51 color=#d2aa65 power=.44 bias=.73
light pulse pos=-1.38,1.27,-.91 at=hit dur=995ms color=#ff702c radius=5.72 power=1.9,.79,1.34,1.1,.56,.73,.49,0
warp air pos=vent at=hit dur=394ms radius=3.28 width=.32 warp=.065
sparks spray pos=vent at=hit dur=943ms color=$coal accent=$honey count=86 width=.028 speed=12.1 direction=-1,1.12,-.38 spread=57 gravity=14 drag=5 force=$heat
sparks coals pos=vent at=hit+215ms dur=1.57s color=$coal accent=$honey width=.018,.026,.031,.022 count=74 speed=8.4 direction=-1,1.09,-.35 spread=61 gravity=5.1 drag=4.46 bounce=.26
sparks float pos=-2.54,1.96,-.48 at=hit+512ms dur=1.28s color=$coal accent=$honey width=.021 count=77 speed=5.8 direction=-1,.88,-.26 spread=81 gravity=-1 drag=3.38

sfx scratch crack at=hit-335ms dur=94ms gain_db=-18 pitch=13 pan=.34
sfx spit whoosh at=hit-292ms dur=312ms pitch=8 gain_db=-9 pan=.11
sfx bang impact at=hit dur=577ms pitch=-7 drive=.2 gain_db=-1 pan=-.08 force=$heat
sfx pressure whoosh at=hit-67ms dur=385ms pitch=-16 gain_db=-5 width=1.4
sfx breathe fire at=hit dur=1.39s fade_out=.79s pitch=-7 pan=-.21 gain_db=-4 force=$heat
sfx floor rumble at=hit+36ms dur=1.22s gain_db=-6 fade_out=.4s
sfx sputter fire at=hit+282ms dur=1.36s pitch=8 fade_out=.58s highpass_hz=1900 width=1.53 gain_db=-12
sfx crackle debris at=hit+485ms dur=1.34s pitch=17 highpass_hz=1220 gain_db=-12 width=1.74 pan=-.18
