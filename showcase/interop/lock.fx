scene "Compass and vane" dur=1.9s size=900x600 fps=30 seed=141 bloom=.42
mark hit 900ms
point join -.17,3.10,.11

mesh key path=azimuth.glb pos=join at=80ms dur=1.64s x=~0:-3.23,.33:-2.57,.5:-.96,.62:-1.17,1:-2.26 y=~0:-1.51,.3:.21,.5:0,.72:.05,1:-1.11 z=~0:.18,.23:.21,.5:0,.72:-.4,1:-.7 angle=~0:134,.29:-53,.5:-24,.7:-64,1:-173 pitch=~-6,-20,-17,-4,-48 roll=~-57,17,5,-12,-102 radius=~0:.1,.18:1.08,.38:1.12,.5:1.01,.77:1,1:.08 rim=0,.35,.9,.23,0 accent=#66fff6 count=85 speed=1.7 width=.017 gravity=1.3 fade_in=120ms fade_out=310ms
mesh bird path=vane.glb pos=join at=80ms dur=1.64s x=~0:3.14,.33:2.91,.5:1.09,.62:1.43,1:2.66 y=~0:-1.32,.3:.22,.5:0,.72:.26,1:-.92 z=~0:-.8,.23:-.25,.5:0,.72:.64,1:1.13 angle=~0:-190,.29:-31,.5:-41,.7:-19,1:134 pitch=~-45,-16,-10,-19,-21 roll=~80,-4,16,8,107 radius=~0:.05,.2:1.17,.34:1.06,.5:1.12,.77:1.08,1:.06 rim=0,.25,.53,.22,0 accent=#ffb249 count=74 speed=1.6 width=.019 gravity=1.7 fade_in=120ms fade_out=310ms

light sun pos=join at=hit-60ms dur=390ms z=.47 radius=3.6 power=0:0,.17:1.42,.42:.6,1:0 color=#ff9931
flash spark pos=join at=hit dur=133ms z=.37 width=.024 angle=-28 count=7 radius=.76 color=#ff9439 accent=#fffca2 power=.92 spill=.34
sparks splinters pos=join at=hit dur=650ms count=59 width=.024 speed=6.3 direction=0,1,.35 spread=139 gravity=9 color=#ffb643 accent=#fff9c0
wave echo pos=join at=hit dur=340ms radius=1.66 width=.023 plane=face power=.41 color=#89f5fa
light pool pos=-.17,.49,.11 at=hit-180ms dur=680ms radius=2.81 power=0,.24,1.15,.37,0 color=#5cdafe

sfx air whoosh at=hit-280ms dur=420ms gain_db=-8 pitch=6 pan=.25
sfx stop impact at=hit dur=465ms gain_db=-7 pitch=1
sfx latch metal at=hit dur=466ms gain_db=-15 pitch=5 decay=.18s reverb=.08 fade_out=155ms
sfx glimmer glass at=hit+23ms dur=740ms pitch=-7 gain_db=-21 pan=-.16 fade_out=196ms
