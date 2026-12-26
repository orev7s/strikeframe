// Patch current.value to tune the force of both strikes and their report.
// Patch charge.value to recolor the live channel and its spill.
scene "Forked return" dur=2.5s fps=60 size=900x600 seed=419 bloom=.94
mark hit 700ms
mark recoil hit+9f
let charge #3054ff
let current 1
point source 1.60,1.99,.06
point ridge .58,4.42,-.42
point fork -2.65,4.58,-.12
point crown -1.72,2,0
point earth -2.1,.05,.42

// The casting arc climbs in two steps, then reverses polarity.
halo ion at=hit-565ms dur=550ms pos=source color=$charge accent=aaaaff radius=~.08,.68,.24,.47,.18 power=~.01,1.34,.71,1.3,.41 spill=.85
bolt gather at=hit-422ms dur=300ms from=source to=.87,3.02,.04 color=$charge width=.024 count=4 speed=13 spill=.18
bolt lift at=hit-258ms dur=478ms from=source to=ridge color=$charge accent=bacdff width=.042 count=6 jitter=.115 speed=14 spill=.24 power=.72
bolt step at=hit-130ms dur=370ms from=ridge to=fork color=$charge width=.041 count=6 jitter=.118 radius=.93 speed=16 spill=.16
bolt drift at=hit-78ms dur=216ms from=fork to=-5.08,3.66,.26 width=.029 count=5 color=8550ff accent=87a9ff speed=12

// Bolt head traverses the channel in .06 of its life, or 18 ms here.
bolt stroke at=hit-18ms dur=300ms from=fork to=crown color=$charge accent=e3faff width=.082 radius=1.23 count=8 jitter=.183 speed=22 spill=.44 force=$current
bolt back at=hit dur=170ms from=fork to=ridge color=$charge width=.052 count=6 jitter=.085 radius=.79 speed=21 spill=.19 force=$current
light relay at=hit-150ms dur=440ms pos=source radius=2.6 color=$charge power=~0,.56,2.1,1.1,.24
light spill at=hit-21ms dur=449ms pos=-1.54,1.36,.15 radius=4.35 color=$charge power=0:0,.05:1.42,.31:.54,.39:1.45,1:0
flash corona at=hit dur=160ms pos=crown color=$charge accent=f8feff radius=1.14 angle=8 width=.042 count=6 spill=.62 force=$current
bolt bridge at=hit+6ms dur=290ms from=crown to=earth color=6555ff width=.049 radius=1.24 count=4 jitter=.22 speed=22 bias=.49
bolt recoilArc at=recoil-15ms dur=250ms from=ridge to=earth color=$charge width=.079 radius=.85 count=10 jitter=.138 speed=19 spill=.27 force=$current
flash ground at=recoil pos=earth dur=137ms color=5c72ff accent=ffc48a radius=.81 angle=-12 count=4 spill=.58
light sheet at=hit+17ms dur=790ms pos=foot y=.18 radius=4.15 color=$charge power=0,2.1,2.43,1.12,.62,0
cracks roots at=hit+28ms dur=1.36s radius=2.04 width=.059 count=11 color=5650ff accent=ffcaff angle=36 jitter=.105 spill=.32 power=~.48,1.6,.74,1.17,.72,.38
cracks veins at=recoil dur=930ms radius=2.02 width=.034 count=7 color=ff9859 accent=fff4a6 angle=51 jitter=.094 power=.89
sparks spatter at=recoil dur=780ms pos=earth color=ff9939 accent=fff6b2 width=.021 direction=-1,.94,0 speed=8.2 spread=85 gravity=15 drag=4.23 count=69

sfx static charge at=hit-539ms dur=526ms gain_db=-13 pitch=-7 highpass_hz=140 pan=.23 fade_out=44ms
sfx leader debris at=hit-389ms dur=387ms pitch=18 width=1.72 pan=.20 highpass_hz=950 gain_db=-17 reverse=true
sfx open zap at=hit-258ms dur=137ms gain_db=-15 pitch=9 pan=.23
sfx split zap at=hit-130ms dur=126ms gain_db=-16 pitch=2 pan=-.12
sfx strokeSnap crack at=hit dur=162ms gain_db=-4 pitch=-4 pan=-.17 force=$current
sfx report thunder at=hit dur=1.58s gain_db=-5 pitch=-2 pan=-.07 width=1.52 fade_out=390ms force=$current
sfx arc zap at=hit dur=359ms gain_db=-9 pitch=-4 pan=-.22
sfx returnSnap crack at=recoil dur=175ms gain_db=-9 pitch=-11 pan=.12
sfx live zap at=recoil dur=325ms gain_db=-10 pitch=-5 pan=.12 echo=.18 echo_ms=85 feedback=.23
