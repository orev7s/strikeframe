scene "Ascension" dur=2.72s fps=60 size=900x600 bloom=.39 seed=633
mark hit 1s
let glint #ffcc65
let veil #20efbf
point crown 0,2.96,-.49

# The orbit faces the camera at 40% of its two-second turn.
let size ~0:0,.28:1.13,.4:1.6,.64:1.54,.8:1.42,1:0
let rise ~0:-.8,.27:1.16,.4:1.96,.59:1.89,.75:2.04,1:1.9
let turn ~0:212,.4:312,.62:333,1:565
let tilt ~0:24,.4:-14,.64:-23,1:75
let bank ~0:-89,.4:5,.69:-13,1:70
mesh relic path=jewel.glb pos=0,1,-.49 at=hit-800ms dur=2s radius=$size y=$rise z=~0:.49,.35:0,1:0 angle=$turn pitch=$tilt roll=$bank accent=$glint rim=0,.13,.23,.11,.11,0 power=.54,.74,.88,.75,.71,.45 count=184 width=~0:0,.18:.018,.66:.016,1:0 speed=4.3 gravity=3 spill=.17 fade_in=90ms fade_out=250ms

light vault at=hit-700ms dur=1.86 pos=center y=-.39,.46,.88,.34 color=$veil radius=4.2 power=0,1.45,2.11,.74,0 spill=1.38
wave opening at=hit-760ms dur=620ms pos=floor radius=1.7 color=$veil width=.022 power=.62 spill=.08
ring filament at=hit-760ms dur=1.84 pos=floor radius=~0,.97,1.2,1.02,0 plane=ground color=$glint width=.017 power=.75 spill=.13
vortex helix at=hit-730ms pos=0,1.42,-.24 dur=1.76s radius=~.05,1.43,.88,.38,0 bend=2.74 width=.018 speed=1.3 color=$veil accent=$glint count=38 power=1.5
seal dial at=hit-740ms pos=floor dur=1.86s radius=~0,.81,1.15,1.01,0 color=$veil accent=$glint count=8 width=.016 power=.62 spill=.08 speed=1.8
wave pulse at=hit dur=830ms pos=floor radius=3.45 color=$glint width=.041 power=.95 spill=.08
flash ignition at=hit dur=260ms pos=0,4.36,-.49 radius=.68 angle=12 width=.038 color=$glint count=5 power=.93 spill=.4
halo release at=hit+890ms dur=460ms pos=crown color=$veil radius=.64 power=1.1 spill=.25

# The reversed ring closes into the lock at the same mark as the top glint.
sfx breathing wind at=hit-890ms dur=1.78s gain_db=-13 pitch=4 fade_in=280ms fade_out=500ms pan=-.2
sfx lift metal at=hit-710ms dur=710ms reverse=true pitch=-7 gain_db=-11 reverb=.14 decay=.4
sfx spring whoosh at=hit-420ms dur=620ms pitch=9 pan=.32 gain_db=-11
sfx lock metal at=hit dur=920ms pitch=-4 gain_db=-9 reverb=.21 decay=.48 treble_db=-3
sfx pressure impact at=hit dur=460ms pitch=-2 gain_db=-5 lowpass_hz=1700 bass_db=2
sfx thread glass at=hit+20ms dur=730ms pitch=3 gain_db=-15 reverb=.14 decay=.4 pan=.24
sfx fold whoosh at=hit+710ms dur=590ms pitch=4 gain_db=-10 reverb=.1 decay=.21 pan=-.21
sfx wink crack at=hit+1160ms dur=160ms pitch=15 gain_db=-18 reverb=.1 decay=.17
