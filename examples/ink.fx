// Use seal.value for the sun, spatter and reflected light. jade.value sets the wash.
scene "Vermilion tide" dur=2.8s fps=60 size=900x600 seed=292 bloom=.38
mark hit 1s
mark draw hit-600ms
let soot #060d14
let jade #619c9c
let silk #ffe8b8
let seal #ef3224
let arc 3.32
let bloom ~0:.03,.14:.98,.28:.94,.74:1.01,1:1.09
let turn -18,-9,-1,8,28
point paper -1.57,2.38,-.58
point nib .58,1.95,.22

// A bead of ink breaks free.
let beadSize .04,.22,.31,.38,.18,.07
let rise 0,.03,-.03,.1,.71,1.62
let drift 0,-.24,-.2,-.14,-.32,-.8
field drop pos=nib at=draw-295ms dur=485ms color=$soot blend=over radius=$beadSize y=$rise x=$drift fade_out=123ms expr="smoothstep(.64,.55,length(x*1.1,y*(.8+.21*cos(8*t))))"
field glint pos=nib at=draw-295ms dur=485ms color=$silk mask=drop radius=$beadSize y=$rise x=$drift expr="smoothstep(.17,.08,length(x-.24,y-.21))"

// Pigment soaks out of the impression.
ink tide pos=paper at=draw+490ms dur=1.77s grid=192 radius=.4,2.85,3.18,3.06,2.84 color=$jade angle=-33,18 wind=-.32 turbulence=2.34 bias=-1.48 y=.73,.52 x=-.19,-.57
field sun pos=paper at=hit-43ms dur=1.24s radius=$bloom y=.48,.96 x=-.41,-.14 color=$seal blend=over bias=-2.05 fade_out=473ms expr="smoothstep(.83,.792,r+.073*fbm(14*x,14*y)-.02)"
field lacquer pos=paper at=hit-43ms dur=1.24s radius=$bloom y=.48,.96 x=-.41,-.14 color=#ffb855 mask=sun expr="smoothstep(-.32,1.04,y+.31*noise(x*7,42*y)+.11*noise(x*57,y*49))^2"
ink eddy pos=paper at=hit-35ms dur=1.57s grid=172 radius=.29,1.64,2.12,2.58,3.1 color=$soot angle=30,4 x=-.26,-.42 y=-.31,.17 wind=.07 turbulence=2.4 bias=-1.82
field foam pos=paper at=hit-35ms dur=1.57s mask=eddy color=$jade radius=3.12 expr="smoothstep(.39,.72,fbm(x*6,y*20+x*4-t*2))*.88"

// Sweep the brush around the compass. Comb the wet edge into narrow threads.
field brush pos=paper at=draw dur=1.8s radius=$arc angle=$turn blend=over color=$soot fade_out=420ms expr="smoothstep(.02,-.005,abs(r-.62-.035*cos(2*a+1)-.02*sin(4*a)+.084*(fbm(10*x,10*y)-.5))-.069+.078*cos(a+.49)-.078*noise(81*r,1.4*mod(a,tau)))*smoothstep(.22,-.12,mod(a,tau)-min(16*t,5.42)+.54*(noise(73*r,3)-.5))*smoothstep(.031,.3+4.11*smoothstep(.59,.92,t),mod(a,tau)-13.5*max(0,t-.66))"
field rake pos=paper at=draw dur=1.8s radius=$arc angle=$turn color=$jade mask=brush expr="smoothstep(.46,.08,r-.22)*(.26+.73*noise(42*r-1.55*sin(2*a+1),2*y+3*x+t))"
field sprayInk pos=paper bias=-.77 at=draw+134ms dur=1.59s radius=~3.06,3.35,3.44,3.48 angle=$turn color=$silk fade_out=450ms expr="smoothstep(.68,.39,x)*smoothstep(.087,-.087,length(fract(22*x+sin(11*y))-.5,fract(22*y+sin(9*x))-.5)-.29+2*noise(floor(22*x+sin(11*y)),floor(22*y+sin(9*x))))*smoothstep(.17,.03,abs(r-.79-.018*t))*smoothstep(.12,-.45,mod(a,tau)-min(14*t,5.4))"
field gild pos=paper at=draw dur=1.8s radius=$arc angle=$turn color=$silk mask=brush expr="smoothstep(.58,.93,noise(93*r+1.4*cos(2*a)+1.52*sin(4*a),6*y+2*x-1.7*t)+.84*(r-.89)+.29*fbm(x*42,y*42))"
field spatter pos=paper bias=-.75 at=draw dur=1.8s radius=~2.94,3.21,3.43,3.66 angle=$turn color=$soot blend=over fade_out=420ms expr="smoothstep(.68,.39,x)*smoothstep(.06,-.06,length(fract(x*14)-.5,fract(y*14)-.5)-.38+1.08*noise(floor(x*14),floor(y*14)))*smoothstep(.22,.05,abs(r-.7-.04*t))*smoothstep(.12,-.45,mod(a,tau)-min(16*t,5.61))"
field quill pos=paper at=hit-196ms dur=264ms radius=2.26 blend=over color=$seal bias=1.36 fade_in=52ms fade_out=73ms expr="smoothstep(.094,.023,abs(x+.14+1.36*(y-.19)^2)+.03*noise(x*42,y*5))*smoothstep(.31,.04,abs(y+.58-.91*t))*smoothstep(1,.74,r)"
light red pos=paper at=hit-1f dur=1.42s y=-.87 radius=4.16 power=0:0,.05:.91,.26:.54,.55:.44,1:0 color=$seal
sparks spray pos=paper at=hit dur=1.05s color=$seal accent=#ffaf85 count=41 width=.043 power=.25 speed=13.2 spread=63 drag=5.64 gravity=6 direction=-1,.53,-.12 blend=over
wave ripple at=hit dur=810ms pos=foot width=.032 radius=1.98 jitter=.047 color=$jade accent=$silk opacity=.27
light leaf pos=paper at=draw dur=1.26s color=$silk radius=4.1 x=~1.7,.13,-1.46,-.04,.35 y=~0,1.27,0,-1.66,.27 power=~0,.45,.31,.72,.24,0

// Brush hairs dragging, the stamp and a brittle trickle.
sfx bead impact at=draw-218ms dur=222ms pitch=29 speed=1.86 gain_db=-9 lowpass_hz=1370 reverb=.42 decay=.53s pan=.27
sfx paperDrag wind at=draw-58ms dur=659ms pitch=17 highpass_hz=770 lowpass_hz=6200 gain_db=-8 fade_in=98ms fade_out=.19s
sfx lay whoosh at=draw-33ms dur=580ms pitch=5 gain_db=-10 width=1.49 pan=-.19
sfx fibers debris at=hit-323ms dur=.32s pitch=15 gain_db=-14 highpass_hz=2030 reverse=true pan=-.22
sfx stamp impact at=hit dur=450ms pitch=12 speed=1.32 gain_db=-2 lowpass_hz=950 pan=-.12 reverb=.43 decay=1.06s
sfx bloomTone metal at=hit dur=.92s pitch=-10 lowpass_hz=1050 gain_db=-5 fade_in=.014s fade_out=.18s width=1.55 reverb=.52 decay=.53s
sfx drops debris at=hit+27ms dur=.86s pitch=12 lowpass_hz=3230 gain_db=-9 width=1.8
sfx drain wind at=hit+45ms dur=1.49s pitch=2 gain_db=-13 lowpass_hz=1800 fade_in=.17s fade_out=.39s
sfx wash whoosh at=hit+448ms dur=.96s pitch=12 reverse=true gain_db=-20 highpass_hz=790 pan=-.12
