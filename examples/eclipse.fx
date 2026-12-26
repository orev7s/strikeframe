# Periapsis. A tilted sheet of matter winds into a dark lens.
# Try ember.value=#ff2889 for a pink disk or snap.value=.7 for less kick.
scene "Periapsis" dur=2.65s fps=60 size=900x600 seed=81 bloom=.79
mark hit 1600ms
mark crest hit-26f
point high -.24,3.02,-.25
let abyss #5312fb
let ion #65fcff
let ember #ff5431
let tilt ~0:-27,.34:0,.77:18,1:22
let span ~0:.01,.28:2.71,.63:3.91,.81:4.24,.9:2.69,1:.01
let snap 1

# The upper stream is behind the lens. Its reflection flattens across the near rim.
vortex tide pos=center at=130ms dur=1460ms y=~.19,.53,1.41,1.94 color=$abyss accent=$ion radius=~0:3.25,.47:2.75,.8:2.57,1:.29 angle=0,23,89,289 bend=3.19 speed=.53 count=104 width=.034
vortex drag pos=high at=240ms dur=1350ms color=$ion accent=fffaff radius=~0:2.38,.46:3.59,.75:3.11,1:.61 bend=.77 speed=.52 angle=0,-230,-477,-904 count=54 width=.022
light redshift pos=center at=290ms dur=1340ms color=$ember x=~1.2,-.47,-1.28,.46 y=1.13,.72,.63,1.07 z=-.65 radius=3.76 power=~0,.66,2.56,4.1,.1
sparks infall at=505ms dur=1025ms pos=floor color=$ember accent=#ffe070 direction=0,1,0 width=.017 count=41 radius=2 speed=2.2 gravity=-6.98 drag=.83 spread=44
field current pos=high at=205ms dur=1370ms color=$ember radius=$span angle=$tilt expr="smoothstep(.97,.27,r)*exp(-18*abs(y-.21*exp(-5*x*x)))*(.2+1.13*noise(14*x+11*t,128*y+4*r+6*t))" fade_in=190ms fade_out=109ms
portal eye pos=high at=205ms dur=1385ms color=$abyss accent=$ion radius=~0:.36,.28:1.01,.63:1.34,.77:1.4,.88:1.67,1:.43 width=.068 warp=.49 speed=1.42 angle=0,31,109,307 spill=.73
field ribbon pos=high at=205ms dur=1370ms color=$ember radius=$span angle=$tilt expr="smoothstep(.99,.54,r)*exp(-49*abs(y+.135*exp(-3.1*x*x)))*(.38+.29*cos(192*y-19*r-22*t)+2*noise(11*x-19*t,166*y-9*r))" fade_in=190ms fade_out=150ms
field filament pos=high at=205ms dur=1370ms color=ffdfa4 radius=$span angle=$tilt expr="smoothstep(.91,.16,r)*exp(-184*abs(y+.127*exp(-3.1*x*x)))" power=2 fade_in=219ms fade_out=190ms

# Last quarter turn. Let the center go dark before releasing the shock.
warp squeeze at=hit-198ms dur=191ms pos=high width=.87 radius=3.12,2.3,.6 warp=-.165
warp release at=hit pos=high dur=410ms width=.81 radius=3.65 warp=.092
flash pin at=hit pos=high color=$ember accent=$ion radius=1.51 width=.078 angle=22 dur=177ms count=0 force=$snap
wave front at=hit pos=high dur=463ms plane=face color=$abyss accent=$ion width=.035 jitter=.043 radius=2.56 power=.69 fade_out=180ms
light recoil at=hit pos=center dur=490ms color=$ion radius=4.15 y=.22 power=~0,1.63,.53,0
field fissure pos=high at=hit dur=291ms angle=22 radius=~0:1.75,.21:3.91,1:2.94 color=$ember expr="smoothstep(.99,.02,r)*exp(-41*abs(y))" power=~0:2.35,.2:1.09,1:0
field echo at=hit pos=high dur=470ms color=$ion angle=22 radius=3.49 expr="exp(-134*abs(y+.09*sin(pi*t)*exp(-3*x*x)))*smoothstep(.93,.29,r)*smoothstep(.06,0,r-4*t)" power=~0:1,.19:2.54,.65:.26,1:0
rays shear at=hit pos=high dur=255ms color=$ion accent=fffaff radius=2.93 angle=22 spread=6 width=.024 count=18 power=.87
rays back at=hit pos=high dur=255ms color=$ember accent=fffaff radius=3.04 angle=202 spread=7 width=.022 count=19 power=.85
sparks rain at=hit pos=high color=$abyss accent=$ion dur=812ms direction=0,-1,0 count=104 speed=7.77 force=$snap gravity=18 drag=2.68 bounce=.38 spread=102 width=.024

# The rush folds in, cuts to vacuum, then snaps wide in two directions.
sfx undertow rumble at=135ms dur=1380ms gain_db=-8 pitch=3 fade_in=525ms fade_out=98ms
sfx orbit whoosh at=184ms dur=842ms reverse=true gain_db=-10 pitch=-8 pan=.18 width=1.44
sfx suction thunder at=hit-1190ms dur=1110ms reverse=true pitch=-6 gain_db=-10 lowpass_hz=1260 fade_in=440ms fade_out=29ms
sfx pull zap at=hit-532ms dur=465ms reverse=true pitch=-19 gain_db=-6 pan=-.22 highpass_hz=110 lowpass_hz=3300
sfx break zap at=hit dur=445ms pitch=-25 speed=1.38 gain_db=-.7 force=$snap drive=.12 width=.64
sfx mass thunder at=hit+9ms dur=788ms pitch=-4 gain_db=-4 lowpass_hz=768 fade_out=320ms force=$snap
sfx east crack at=hit+4ms dur=185ms pitch=-9 gain_db=-8 pan=.55 echo=.28 echo_ms=86 feedback=.13
sfx west whoosh at=hit+7ms dur=405ms pitch=12 gain_db=-12 pan=-.52 reverb=.28 decay=.37s
sfx flecks debris at=hit+286ms dur=539ms pitch=15 gain_db=-18 highpass_hz=835 lowpass_hz=5600 fade_in=90ms width=1.64 reverb=.12 decay=.11s
