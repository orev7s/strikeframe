scene "Tide fan" dur=2.2s fps=30 size=900x600 seed=163 bloom=.34
mark hit 900ms
let foam #72f2fa
let sun #ffb759
point hinge .07,2.68,-.24

# Sun on the front, moon on the back. The tip settles at hit.
let open ~0:0,.26:1.37,.5:2.11,.74:1.97,1:0
let lift ~0:-2.94,.31:-.43,.5:0,.69:-.11,1:-2.45
let turn ~0:-236,.29:-87,.5:-32,.69:-26,1:142
mesh fan path=tidefan.glb at=hit-800ms dur=1.6s pos=.07,3.49,-.24 radius=$open y=$lift angle=$turn pitch=~12,-24,-10,8,-32 roll=~112,38,-9,-17,-121 power=1.1,1.52,1.42,1.34,.84 count=88 width=.015 speed=2.35 gravity=4 accent=$sun rim=.13 fade_in=140ms fade_out=230ms
light wash at=hit-580ms dur=1.24s pos=0,1.22,.39 color=$foam radius=3.1 power=0,1.17,2.13,.68,0
wave pool at=hit-680ms dur=890ms pos=floor radius=2.35 width=.032 color=$foam power=.9
ring ripple at=hit-590ms dur=1.25s pos=floor radius=~0,1.38,1.53,0 plane=ground width=.021 color=$foam power=.64
trail curl at=hit-360ms dur=720ms sweep=.5 from=-1.55,.12,-1.91 to=hinge bend=.18 sway=.93 width=.21 color=$foam accent=#fffacf count=3 power=.73 spill=.21 jitter=.05
trail lace at=hit-405ms dur=810ms sweep=.5 from=-1.63,.13,-2.01 to=hinge bend=.38 sway=.99 width=.046 color=#91d4ff accent=$foam power=.9 jitter=.12
flash clasp at=hit dur=260ms pos=hinge angle=23 count=6 width=.029 radius=.75 color=$sun power=1.1 spill=.43
sparks spray at=hit dur=710ms pos=hinge direction=1,.31,.87 spread=65 count=53 speed=6.7 width=.02 color=$foam accent=#fff3cb gravity=9
wave wake at=hit dur=520ms pos=hinge plane=ground radius=2.8 width=.023 color=$sun power=.68

sfx silk wind at=hit-800ms dur=1.6s gain_db=-26,-16,-24 pan=~-.6,.64 width=1.42 pitch=10 fade_in=200ms fade_out=370ms
sfx draw whoosh at=hit-430ms dur=540ms gain_db=-9 pitch=3 pan=~-.62,.12
sfx snap crack at=hit dur=145ms gain_db=-6 pitch=-7
sfx thump impact at=hit dur=365ms gain_db=-8 pitch=6 lowpass_hz=1800
sfx beads glass at=hit+18ms dur=595ms gain_db=-14 pitch=8 pan=~0,.46 reverb=.09 decay=.32
sfx fold whoosh at=hit+365ms dur=512ms gain_db=-12 pitch=-3 pan=.24
