// LANTERN   /   one center sample per frame
scene "Lantern" dur=2s fps=24 size=720x480 bg=plate bloom=.27 seed=41
plate studio path=../plate.png
point root -.56,0,-.48
point strike -.56,1.20,-.48
point crown -.56,2.5,-.48
mark hit 16f

// Stone. Curves are on integer frames, from impact through extinction.
let lift 1.20,1.41,1.63,1.85,2.07,2.26,2.41,2.50,2.536,2.533,2.497,2.432,2.35,2.264,2.18,2.10,2.02,1.94,1.85,1.75,1.63,1.49,1.32,1.13,.92,.68,.42,.20
let cut .32,.51,.698,.84,.922,.969,.993,1,1,.996,.987,.976,.96,.94,.916,.89,.86,.825,.78,.73,.668,.595,.507,.40,.283,.16,.056,0
let turn -15,-7,2,12,22.4,32.8,43,53,62.8,72.2,81.1,89.4,97,104,110.5,116.4,121.7,126.5,131,135.3,139.3,143.1,146.7,150,153,155.6,157.6,159
mesh gem path=../jewel.glb pos=root at=hit dur=27f radius=$cut y=$lift angle=$turn color=#ffffff power=0:.19,.26:.22,.67:.23,.86:.17,1:0 accent=#89ffef rim=0:.086,.24:.119,.5:.085,.76:.04,1:0 opacity=.84:1,.93:.94,1:0

// Cool broad key, a copper kick and grazing edge.
light copper type=sun pos=2.63,5.28,2.43 to=crown angle=12 at=hit dur=27f color=#ffb04b power=0:2.76,.11:2.48,.19:1.8,.26:1.46,.47:1.12,.68:1.09,.85:.43,1:0 specular=1.3
light mint type=sun pos=-3.21,5.5,-2.69 to=crown angle=19 at=hit dur=27f color=#62fff8 power=0:.28,.11:.59,.19:1.24,.26:1.56,.46:1.43,.68:1.37,.85:.82,1:0 specular=1.4
light edge type=sun pos=.74,5.15,-3.35 to=crown angle=10 at=hit dur=27f color=#e0ffff power=0:.3,.13:.45,.26:.76,.44:.66,.72:.7,.86:.25,1:0
light glint type=area pos=-2.41,4,1.08 to=crown at=hit dur=27f size=.42 range=8 falloff=1 diffuse=.063 specular=1.8 color=#fff9d8 power=0:.2,.18:.33,.26:.66,.4:.37,.61:.29,.88:.15,1:0

light returnGlow type=point pos=-1.5,1.28,-.36 at=hit dur=27f color=#4adbff size=.7 range=3.4 falloff=1.1 specular=.33 power=0:.05,.14:.16,.26:.24,.47:.19,.67:.13,.88:.045,1:0
light silk type=sun pos=-2.8,4.62,1.7 to=crown angle=23 color=#e2f1ff at=hit dur=27f power=0:.04,.09:.14,.255:.135,.32:.11,.55:.11,.67:.156,.86:.11,1:0 specular=.3

// Soft pool and occlusion on the stage.
field occlusion plane=ground pos=-.665,.022,-.572 at=hit dur=27f radius=0:.36,.074:.84,.11:1.08,.16:1.25,.26:1.37,.65:1.16,.85:.78,1:.26 blend=over color=#030917 opacity=0:0,.038:0,.074:.25,.11:.52,.26:.57,.46:.623,.67:.65,.82:.66,.9:.53,1:0 expr="exp(-5.6*r*r)*smoothstep(.98,.76,r)"
field pool plane=ground pos=root at=6f dur=31f radius=0:.4,.2:2.16,.32:3.62,.52:4.4,.71:4.3,.86:3.6,1:1.9 color=#2bd4c2 blend=over opacity=0:0,.20:.192,.294:.228,.32:.153,.46:.137,.55:.114,.8:.064,1:0 expr="exp(-3.9*r*r)*mix(1,smoothstep(.05,.34,r),smoothstep(.345,.45,t))*smoothstep(1,.72,r)"
field warm plane=ground pos=root at=hit dur=10f radius=3.36 color=#ff6a2b blend=over opacity=.347,.296,.215,.16,.117,.077,.048,.027,.016,.006,0 expr="exp(-5.6*r*r)*mix(1,smoothstep(.065,.39,r),smoothstep(.06,.36,t))*smoothstep(1,.8,r)"

// Seal. Animated extents are 5/4 of the stroke radius. Eight openings lie on 45 degree axes.
let reach .0475,.144,.297,.485,.70,.925,1.15,1.3375,1.514,1.696,2.025,2.502,2.934,3.3125,3.565,3.746,3.878,3.975,4.057,4.13,4.195,4.252,4.30,4.342,4.379,4.411,4.44
let rise .035,.041,.048,.056,.064,.072,.08,.088,.096,.11,.16,.34,.593,.85,1.09,1.305,1.49,1.65,1.77,1.859,1.918,1.954,1.97,1.981,1.989,1.995,2
let energy 0:.2,.095:.86,.23:1,.355:.9,.385:1,.69:1,.77:.76,.846:.395,.8846:.204,.9231:.069,.9615:.013,1:0
field veil plane=ground pos=root at=6f dur=26f radius=$reach y=$rise opacity=$energy color=#00decb power=.21 expr="(.77+.19*cos(5*a+15*t)+.17*noise(x*24+7*t,y*24-7*t))*smoothstep(1,.9,r)*exp(-abs(r-.8)*(12+23*smoothstep(.12,.61,t)))*smoothstep(.01,.64,abs(sin(4*a)))"
field enamel plane=ground pos=root at=6f dur=26f radius=$reach y=$rise opacity=$energy color=#00c1aa power=.88 expr="smoothstep(.017+.034*smoothstep(.55,.23,t)+.069*smoothstep(.23,0,t),.008+.021*smoothstep(.55,.23,t)+.034*smoothstep(.23,0,t),abs(r-.8))*smoothstep(.25,.30,abs(sin(4*a)))"
field filament plane=ground pos=root at=6f dur=26f radius=$reach y=$rise opacity=$energy color=#b7fff4 power=.91 expr="smoothstep(.008+.016*smoothstep(.56,.22,t)+.034*smoothstep(.23,0,t),.001+.004*smoothstep(.56,.22,t),abs(r-.8))*smoothstep(.25,.30,abs(sin(4*a)))"
field echo plane=ground pos=root at=6f dur=26f radius=$reach y=$rise opacity=$energy color=#6bffeb power=.64 expr="smoothstep(.01+.019*smoothstep(.54,.23,t)+.042*smoothstep(.23,0,t),0,abs(r-.696))*smoothstep(.25,.30,abs(sin(4*a)))"

field current plane=ground pos=root at=6f dur=26f radius=$reach y=$rise opacity=$energy color=#b2fff5 power=.71 expr="smoothstep(.32,.48,abs(sin(4*a)))*pow(.5+.5*cos(4*a-22*t),15)*exp(-abs(r-.797)*(27+39*t))*smoothstep(1,.9,r)"

// Contact. Eight copper lances and a hot interior.
let flame 1,.58,.197,.048,.012,.003,0
let flare 2.30,2.22,2.11,1.96,1.77,1.43,1.1
field heat at=hit dur=6f pos=strike radius=2.9 color=#ff5b1d power=1.47 opacity=$flame bias=1.4 expr="exp(-7.85*r)*smoothstep(.96,.56,r)"
field spine at=hit dur=6f pos=strike radius=$flare angle=10 bias=.37 opacity=$flame color=#ff591c power=1.11 expr="smoothstep(.006,-.006,min(abs(y)+.079*abs(x)-.077,abs(x)+.107*abs(y)-.074))"
field quills at=hit dur=6f pos=strike radius=$flare angle=55 bias=.37 opacity=$flame color=#ff7a2e power=1.23 expr="smoothstep(.005,-.005,min(abs(y)+.113*abs(x)-.052,abs(x)+.13*abs(y)-.052))"
field gold at=hit dur=6f pos=strike radius=$flare angle=10 bias=.37 opacity=$flame color=#ffd480 power=1.47 expr="smoothstep(.006,-.006,min(abs(y+.007*sign(x)*(.955-abs(x)))+.031*abs(x)-.029,abs(x-.01*sign(y)*(.69-abs(y)))+.045*abs(y)-.029))+exp(-23*r)"
field heart at=hit dur=6f pos=strike radius=$flare angle=55 bias=.37 opacity=$flame color=#ffe595 power=1.47 expr="smoothstep(.005,-.005,min(abs(y)+.062*abs(x)-.023,abs(x)+.08*abs(y)-.023))+exp(-250*r*r)"

// Ten splinters, measured in the camera plane. Drag brakes the scatter while gravity turns the fan down.
let flight 2.34,2.91,3.34,3.68,3.95,4.17,4.35,4.5,4.63,4.74,4.83,4.91,4.98,5.04,5.09,5.13
let loft 1.2,1.346,1.47,1.578,1.666,1.735,1.784,1.813,1.823,1.813,1.784,1.735,1.666,1.578,1.47,1.346
let ember 0:.85,.28:.89,.47:.81,.6:.59,.73:.25,.8:.114,.87:.039,.934:.008,1:0
let blade "smoothstep(-.0025,.0025,.008+.005*smoothstep(.43,0,t)-.007*smoothstep(.5,.94,t)-abs(y+.07*(x-.493))-max(.42*(x-.493),.13*(.493-x)))"
let barb "smoothstep(-.0025,.0025,.0076+.005*smoothstep(.43,0,t)-.006*smoothstep(.5,.94,t)-abs(y-.045*(x-.555))-max(.45*(x-.555),.115*(.555-x)))"
let dart "smoothstep(-.0025,.0025,.009+.006*smoothstep(.43,0,t)-.008*smoothstep(.5,.94,t)-abs(y+.052*(x-.722))-max(.35*(x-.722),.093*(.722-x)))"
let spear "smoothstep(-.0025,.0025,.007+.005*smoothstep(.43,0,t)-.006*smoothstep(.5,.94,t)-abs(y-.079*(x-.749))-max(.38*(x-.749),.089*(.749-x)))"
let needle "smoothstep(-.0025,.0025,.0075+.006*smoothstep(.43,0,t)-.006*smoothstep(.5,.94,t)-abs(y-.094*(x-.455))-max(.42*(x-.455),.144*(.455-x)))"
let spur "smoothstep(-.0025,.0025,.008+.005*smoothstep(.43,0,t)-.007*smoothstep(.5,.94,t)-abs(y-.038*(x-.665))-max(.4*(x-.665),.104*(.665-x)))"
field north pos=root at=hit dur=15f y=$loft radius=$flight angle=0:88,.47:94,1:97 opacity=$ember power=1.39 color=#ff7f26 accent=#ffc061 expr=$blade
field amber pos=root at=hit dur=15f y=$loft radius=$flight angle=46 opacity=$ember power=1.22 color=#ff8927 accent=#ffd66c expr=$barb
field dawn pos=root at=hit dur=15f y=$loft radius=$flight angle=0:24,.47:19,1:16 opacity=$ember power=1.31 color=#ff8523 accent=#ffc061 expr=$dart
field east pos=root at=hit dur=15f y=$loft radius=$flight angle=0:-5,.47:-6,1:-9 opacity=$ember power=1.47 color=#ff872a accent=#ffd273 expr=$spear
field fire pos=root at=hit dur=15f y=$loft radius=$flight angle=-34 opacity=$ember power=1.12 color=#ff7f26 accent=#ffc061 expr=$spur
field south pos=root at=hit dur=15f y=$loft radius=$flight angle=0:-67,.47:-78,1:-83 opacity=$ember power=1.35 color=#ff801e accent=#ffc761 expr=$needle
field brass pos=root at=hit dur=15f y=$loft radius=$flight angle=0:-138,.47:-136,1:-134 opacity=$ember power=1.38 color=#ff8428 accent=#ffd06d expr=$barb
field dusk pos=root at=hit dur=15f y=$loft radius=$flight angle=0:-160,.47:-164,1:-168 opacity=$ember power=1.56 color=#ff7f26 accent=#ffc061 expr=$spear
field west pos=root at=hit dur=15f y=$loft radius=$flight angle=0:165,.47:171,1:175 opacity=$ember power=1.26 color=#ff8523 accent=#ffcc60 expr=$dart
field gilt pos=root at=hit dur=15f y=$loft radius=$flight angle=0:140,.47:143,1:147 opacity=$ember power=1.38 color=#ff8523 accent=#ffc061 expr=$spur
