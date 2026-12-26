# Carmine cut. Change weight.value to tune the cut and its impact together.
scene "Carmine cut" dur=1.6s fps=60 size=900x600 seed=155 bloom=.72
mark hit 500ms
let weight 1
let red #ff163c
let gold #ffcf62

# A short draw, the cut and a hairline of trailing gold.
halo draw pos=actor at=hit-320ms dur=295ms color=$red radius=~.1,.55,.08 power=~0,.75,0 x=~-.48,-.52,.51,.8 spill=.45
slash blade at=hit-168ms dur=400ms color=$red accent=$gold width=.48 bend=1.8 sway=-.22 spill=.46 force=$weight
trail silk at=hit-81ms dur=345ms color=$red accent=$gold width=.126 bend=-.19 sway=.31 sweep=.24 count=4 power=.93

# Contact on the target. Thin cinders outlive the bright core.
light ember at=hit-30ms dur=290ms pos=foot x=.24 color=$red radius=2.75 power=0,1.15,.92,0
flash gleam at=hit dur=127ms x=.39 y=.09 color=#ff6d34 accent=$gold radius=.87 width=.033 angle=-18 count=6 spill=.42 force=$weight
wave wake at=hit+15ms dur=320ms color=$red accent=$gold radius=2.05 width=.044 power=.83
sparks cinders at=hit dur=720ms color=$gold accent=#fff5bc count=61 speed=6.6 direction=-1,.48,.15 spread=88 force=$weight
shards petals at=hit+12ms dur=860ms color=$red accent=#ff846e count=18 width=.124 speed=4.4 direction=-1,.72,.1 spread=112

sfx cut whoosh at=hit-221ms dur=356ms gain_db=-9 pan=.14 pitch=2
sfx knock impact at=hit dur=610ms gain_db=-1 pan=-.12 force=$weight pitch=-1 bass_db=8 drive=.3 threshold_db=-9 ratio=4 fade_in=18ms
sfx snap crack at=hit+7ms dur=190ms gain_db=-13 pan=-.1
sfx glint metal at=hit+2ms dur=455ms gain_db=-10 pitch=5 fade_out=120ms reverb=.13 decay=.29s treble_db=2
