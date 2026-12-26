// Patch ice.value for a different mineral and breakage.value for chunk size.
scene "Rime fan" dur=2.65s fps=60 size=900x600 seed=740 bloom=.74
mark hit 950ms
mark freeze hit-24f
let ice #38bfd0
let breakage .42

// Frost condenses on the grid. A low front races from the caster to the target.
halo seedling at=freeze-388ms dur=441ms pos=base y=.126 x=~0:0,.35:-.36,.65:-2.31,.88:-3.4,1:-3.4 color=$ice accent=dffffb power=.64 radius=~.17,.51,.31,.68 spill=1.28
dust frost at=freeze-320ms dur=930ms pos=base x=~0:0,.19:-1.91,.34:-3.4,1:-3.4 count=18 width=.134 color=b6ebff spread=76 speed=2.62 drag=3.2 gravity=2.8
light freezeLight at=freeze-57ms dur=993ms pos=foot y=.27 color=$ice radius=4.35 power=0,1.03,1.43,2.43,1.35,.54,0
dust rind at=freeze-30ms dur=1.18s pos=foot width=.21 opacity=.71 color=b5ffff spread=81 count=30 speed=4.65 gravity=3.75 drag=3.58
sparks frostbite at=freeze dur=642ms pos=foot color=$ice accent=efffff width=.019 count=57 speed=9.57 direction=0,1,0 spread=64 gravity=5.6 drag=2.77
shards rime at=freeze+84ms dur=620ms pos=foot count=39 width=.102 color=8dd6ea speed=8.21 direction=-.6,1,-.2 gravity=4.29 drag=1.96 spread=59

// Asymmetric crystal section. A bright face sweeps upward across a dark facet.
let sectionBounds -.21,-.03,.13,.97
let prism "smoothstep(.007,-.001,max(abs(x)-.043-.073*y,abs(x+.055*y-.052)*2.28+y-.95))*smoothstep(-.02,.025,y)*(.015+.22*step(.041*y-.025,x)+.37*step(.57+1.4*x,y)+.35*step(.70-1.2*x,y)+.094*y+.11*noise(22*x,12*y)+.43*exp(-178*abs(y-.41+abs(.82*x)+.034*noise(37*x,12*y)))+5.1*exp(-212*abs(max(abs(x)-.043-.073*y,abs(x+.055*y-.052)*2.28+y-.95)))+1.75*exp(-263*abs(x-.041*y+.025))+1.6*exp(-43*abs(y-1.45*t+.19))*step(x,.012))+4.9*smoothstep(.119,0,length(x+.087,y-.63))*exp(-4200*abs((x+.087)*(y-.63)))*exp(-71*(t-.72)^2)"
field bladeL at=freeze dur=515ms pos=foot x=-.14 angle=50 radius=~0:.08,.38:3.49,.83:3.55,1:3.71 color=327ce3 expr=$prism bounds=$sectionBounds fade_out=105ms bias=.14
field bladeR at=freeze+35ms dur=461ms pos=foot x=.15 angle=-22 radius=~0:.04,.43:3.09,.91:3.18,1:3.31 color=$ice expr=$prism bounds=$sectionBounds fade_out=97ms bias=.19
field sliver at=freeze+98ms dur=393ms pos=foot x=.23 angle=-5 radius=~0:.05,.58:2.47,.94:2.59,1:2.66 color=8199ff power=.57 expr=$prism bounds=$sectionBounds fade_out=61ms bias=.06
field spear at=freeze+74ms dur=429ms pos=foot angle=17 radius=~0:.05,.56:4.23,.9:4.42,1:4.57 color=$ice expr=$prism bounds=$sectionBounds fade_out=88ms bias=.22
field needle at=freeze+111ms dur=424ms pos=foot x=.29 angle=-45 radius=~0:.05,.44:2.18,.83:2.38,1:2.48 color=54adff expr=$prism bounds=$sectionBounds fade_out=122ms bias=.75
field splint at=freeze+148ms dur=384ms pos=foot x=-.21 angle=77 radius=~0:.05,.48:1.49,.92:1.83,1:1.95 color=80d2df expr=$prism bounds=$sectionBounds fade_out=106ms bias=.83
warp refract at=freeze+119ms dur=420ms pos=target radius=1.58 width=.54 warp=-.18

// Shatter while the ice is still lit. Let the powder settle after the last bounce.
flash split at=hit dur=120ms y=.21 color=$ice accent=edfffe width=.036 radius=1.02 angle=18 count=5 spill=.51
shards spall at=hit dur=1.38s pos=-2.43,2.98,-.33 count=17 width=.276 color=47cee3 accent=edffff speed=6.92 direction=-.8,.80,-.1 spread=128 gravity=14 drag=3.77 bounce=.34
shards chips at=hit+11ms dur=1.21s pos=-.48,1.73,.03 count=13 width=.18 color=5dafff accent=eaffff speed=5.66 direction=.54,.7,-.28 gravity=11.4 drag=2.57 bounce=.41 spread=68
shards chunks at=hit dur=1.33s y=.27 count=27 width=$breakage color=1ca2dc accent=cefffc direction=-.48,1,0 speed=7.52 drag=3.91 gravity=14.2 bounce=.36 spread=88
shards splinters at=hit dur=1.16s y=.42 count=37 width=.15 color=$ice accent=ffffff speed=9.1 gravity=14 drag=3.52 bounce=.44 spread=113
light reflection at=hit+23ms dur=710ms pos=-2.58,.67,-.63 radius=3.12 color=529fec power=~0,.57,.64,.46,.18,0 mask=floor
dust powder at=hit+43ms dur=1.43s pos=foot color=baeeff width=.24 opacity=.54 count=29 speed=5.13 spread=76 drag=3.25 gravity=3.2
sparks glints at=hit+12ms dur=1.27s y=.38 count=76 width=.015 color=adffff accent=ffffe9 speed=6.24 spread=88 drag=2.55 gravity=5.6 bounce=.32

sfx draw wind at=freeze-411ms dur=480ms gain_db=-14 pan=.24 pitch=6 reverse=true highpass_hz=240
sfx grow glass at=freeze-38ms dur=418ms gain_db=-16 reverse=true pitch=-12 treble_db=-6 lowpass_hz=5700 pan=-.09 fade_out=32ms
sfx creak metal at=freeze dur=350ms gain_db=-22 pitch=-19 highpass_hz=265 pan=-.15
sfx rupture impact at=hit dur=480ms pitch=-8 gain_db=-10.5 lowpass_hz=1250 pan=-.05
sfx shear glass at=hit dur=1.21s gain_db=-5 pitch=-9 pan=-.16 width=1.42 lowpass_hz=9700 treble_db=-4
sfx snap crack at=hit dur=178ms gain_db=-9 pitch=2 pan=-.14
sfx drift wind at=hit+26ms dur=1.24s gain_db=-10 pitch=-1 highpass_hz=390 width=1.65 fade_out=301ms
sfx crystal metal at=hit+6ms dur=850ms gain_db=-17 pitch=9 reverb=.24 decay=.48s fade_out=235ms
sfx scatter debris at=hit+289ms dur=861ms gain_db=-14 pitch=7 highpass_hz=750 pan=.23 width=1.75
