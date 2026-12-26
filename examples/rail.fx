// Patch phosphor.value to recolor the upper guide and shot. Set bore.value for the beam width.
scene "Pinhole" dur=2s fps=60 size=900x600 seed=1803 bloom=.78
mark hit 850ms
mark pinch hit-11f
point breech 1.18,1.17,.06
point throat .38,1.17,.06
point entry -1.24,1.17,.06
point exit -2.17,1.17,.06
point far -4.85,1.17,.06
let phosphor #acfd35
let bore .124

// Two guide rails pinch in. The aperture closes to a hot pinprick.
beam north at=hit-571ms dur=614ms from=breech to=throat color=$phosphor accent=fff8a9 width=.029 count=1 speed=.46 bend=.81 radius=~0:.18,.39:1.27,.63:1,.91:.05,1:.03 jitter=0 spill=.29
beam south at=hit-496ms dur=542ms from=breech to=throat color=38fb8b accent=fcff9e width=.033 count=1 speed=.46 bend=-.69 radius=~0:.12,.38:1.26,.62:1,.90:.05,1:.03 jitter=0 spill=.26
let iris "exp(-59*abs(length(1.69*x,y)-.84))*smoothstep(-.96,-.48,cos(3*atan2(y,1.69*x)-13*t))+2.26*exp(-55*abs(length(1.69*x,y)-.71))*smoothstep(.3,.67,cos(3*atan2(y,1.69*x)-13*t))"
field irisA at=hit-631ms dur=683ms pos=breech angle=23 expr=$iris color=$phosphor radius=~0:.14,.42:1.33,.65:1.02,.9:.12,1:.24 fade_in=155ms fade_out=51ms
field irisB at=hit-491ms dur=555ms pos=throat angle=23 expr=$iris color=#68ff90 radius=~0:.06,.42:.79,.65:.67,.9:.17,1:.12 fade_in=130ms fade_out=66ms
halo aim at=hit-507ms dur=566ms pos=throat radius=~.07,.22,.33,.69,.15 power=0,.4,.7,1.34,.81 color=$phosphor accent=ffff7a spill=.5

// The beam crosses the gap in 11 percent of its lifetime.
beam shot at=hit-33ms dur=300ms from=breech to=entry width=$bore jitter=0 radius=1.42 speed=1.67 count=4 color=$phosphor accent=ffffdc spill=.49
beam through at=hit dur=215ms from=entry to=exit bias=.91 color=8aff28 width=.034 radius=.92 jitter=0 count=0 spill=.2
halo puncture at=hit-7ms dur=201ms pos=exit radius=~0:.25,.24:.62,.87:.33,1:.18 color=efff68 power=1.04,.93,.19 spill=.34
beam out at=hit dur=208ms from=exit to=far width=.064 jitter=0 radius=.84 count=3 speed=1.72 color=$phosphor accent=fffeba spill=.22
light kick at=hit-25ms pos=breech dur=274ms radius=3.61 color=65ff91 power=0:.01,.12:1.05,1:0
light pool at=hit dur=400ms pos=target y=-.56 radius=3.54 color=$phosphor power=0:.34,.10:.92,.35:.78,1:0
field gate at=hit-31ms dur=264ms pos=throat bias=.62 color=77ffca angle=21 radius=~0:.09,.38:.88,1:1.37 expr=$iris power=2.69,1.74,.01
field punch at=hit dur=295ms pos=entry bias=1.42 color=fcffbf angle=22 radius=~0:.23,.28:1.36,.46:1.47,1:1.59 power=1.62,1.18,.04 expr="exp(-52*abs(length(2.8*x,y)-.85))+2*exp(-65*abs(length(2.8*x,y)-.72))"
field cone at=hit+26ms dur=374ms pos=exit bias=.91 x=~0,-.89,-1.45 color=#5aff9a angle=21 radius=~0:.09,.34:1.51,1:1.57 power=1.84,.91,.02 expr=$iris
sparks shock at=hit dur=421ms pos=exit color=73ff37 accent=e6ffd1 direction=-1,.11,-.2 speed=22.9 spread=34 count=69 width=.015 drag=9.72 gravity=4.1
sparks chips at=hit dur=837ms pos=exit color=ffc671 accent=fcffc9 direction=-1,.13,-.26 speed=10.08 spread=28 count=45 width=.023 drag=4.66 gravity=9.2
warp wake pos=entry at=hit+12ms dur=358ms radius=2.06 warp=-.12 width=.36

sfx intake whoosh at=hit-711ms dur=661ms gain_db=-14 pitch=6 reverse=true highpass_hz=245 pan=.24
sfx lock metal at=hit-571ms dur=117ms gain_db=-16 pitch=-4 pan=.26 fade_out=46ms
sfx click metal at=hit-496ms dur=83ms gain_db=-17 pitch=2 pan=.14 fade_out=31ms
sfx whine metal at=hit-454ms dur=417ms gain_db=-13 pitch=-7 reverse=true highpass_hz=540 pan=.06 fade_out=27ms
sfx pull impact at=pinch dur=178ms gain_db=-8 pitch=3 pan=.05 reverse=true lowpass_hz=880
sfx shotSnap crack at=hit dur=251ms gain_db=-4 pitch=-6 pan=-.17
sfx jet whoosh at=hit-107ms dur=235ms gain_db=-7 pitch=-10 pan=-.26 width=1.1
sfx slap impact at=hit dur=368ms gain_db=-8 pitch=6 pan=-.22 highpass_hz=75
sfx whiz zap at=hit+17ms dur=363ms gain_db=-12 pitch=9 echo=.31 echo_ms=84 feedback=.21 pan=-.48
sfx spent debris at=hit+137ms dur=696ms gain_db=-19 pitch=14 highpass_hz=1470 pan=-.16 width=1.42 reverb=.13 decay=.18s
