scene "Moonflower" dur=1.8s fps=60 size=900x600 bloom=.55 seed=42
mark hit 36f
point crown -1.7,4.0,0
let mint #39ffd1
let blue #2970ff
let white #dcffff
ring lock pos=foot plane=ground at=hit-28f dur=41f radius=~1.8,1.55,.65,.92 width=.027 color=$mint power=~0,.9,1.1,0 spill=.32
field bloom pos=crown at=hit-27f dur=37f radius=~0:.08,.48:1.42,.74:1.46,1:.19 power=~0,1.4,1.25,1.75,0 color=$mint accent=$white expr="exp(-63*abs(r-.54-.25*cos(6*a+4*t)))"
field veins pos=crown at=hit-23f dur=33f radius=~0:.08,.43:1.42,.71:1.46,1:.19 power=~0,1,1.25,1.9,0 color=$blue accent=$white expr="exp(-44*abs(r-.47-.25*cos(6*a-4*t-1.4)))"
orb heart pos=crown at=hit-27f dur=35f color=$mint accent=$white radius=~0,.22,.19,.29,.02 spill=.3
bolt lance from=crown to=target at=hit-2f dur=12f color=$mint accent=$white width=.048 count=3 jitter=.15 spill=.65
flash star pos=target at=hit dur=9f color=$blue accent=$white x=.08 y=.88 count=5 width=.022 angle=7 radius=.69 spill=.44
wave ripple pos=foot at=hit dur=29f radius=1.9 color=$blue accent=$mint width=.03 power=.92
sparks dew pos=target at=hit dur=37f count=57 color=$mint accent=$white speed=5.2 direction=0,1,0 spread=77
sfx pull charge at=hit-25f dur=26f gain_db=-21 pitch=3 pan=-.1 fade_out=32ms
sfx stem zap at=hit dur=11f gain_db=-11 pitch=-6 pan=-.1
sfx buds glass at=hit+1f dur=41f gain_db=-12 pitch=4 pan=-.14 reverb=.12 decay=.24s
sfx footfall impact at=hit dur=22f gain_db=-10 pitch=6
