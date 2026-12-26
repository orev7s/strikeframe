# QA shot with twelve concurrent seeded fluid emitters
scene "Corona" dur=2s fps=60 size=384x256 seed=122 bloom=.65
mark hit .5s
let blue #289bff
let gold #ffc558
ring charge at=hit-280ms dur=355ms pos=foot plane=ground radius=~.16,1.8,1.87 width=.025 power=~0,.95,.3 color=$blue
wave pressure at=hit dur=.40s pos=foot radius=2.83 width=.075 color=$gold power=.65
ring rim at=hit dur=1s pos=foot plane=ground radius=1.81,2.02 width=.027 color=$gold power=.7 fade_out=.58s
light core at=hit dur=.98s pos=foot y=.71 radius=3.42 color=$blue power=1.32,.6,.2,0
fire jet0 at=hit+0ms dur=1.11s grid=64 pos=0.160,.08,0.000 radius=~.15,1.32,1.12,.38 angle=-16.96 wind=0.16 turbulence=1.6 color=$gold spill=.18 power=.23
fire jet1 at=hit+4ms dur=1.11s grid=64 pos=-0.089,.08,0.930 radius=~.15,0.87,0.74,.38 angle=-21.94 wind=0.20 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet2 at=hit+8ms dur=1.11s grid=64 pos=-0.770,.08,1.611 radius=~.15,0.87,0.74,.38 angle=-21.05 wind=0.19 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet3 at=hit+12ms dur=1.11s grid=64 pos=-1.700,.08,1.860 radius=~.15,1.32,1.12,.38 angle=-14.51 wind=0.13 turbulence=1.6 color=$gold spill=.18 power=.23
fire jet4 at=hit+16ms dur=1.11s grid=64 pos=-2.630,.08,1.611 radius=~.15,0.87,0.74,.38 angle=-4.08 wind=0.04 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet5 at=hit+20ms dur=1.11s grid=64 pos=-3.311,.08,0.930 radius=~.15,0.87,0.74,.38 angle=7.44 wind=-0.07 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet6 at=hit+24ms dur=1.11s grid=64 pos=-3.560,.08,0.000 radius=~.15,1.32,1.12,.38 angle=16.96 wind=-0.16 turbulence=1.6 color=$gold spill=.18 power=.23
fire jet7 at=hit+28ms dur=1.11s grid=64 pos=-3.311,.08,-0.930 radius=~.15,0.87,0.74,.38 angle=21.94 wind=-0.20 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet8 at=hit+32ms dur=1.11s grid=64 pos=-2.630,.08,-1.611 radius=~.15,0.87,0.74,.38 angle=21.05 wind=-0.19 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet9 at=hit+36ms dur=1.11s grid=64 pos=-1.700,.08,-1.860 radius=~.15,1.32,1.12,.38 angle=14.51 wind=-0.13 turbulence=1.6 color=$gold spill=.18 power=.23
fire jet10 at=hit+40ms dur=1.11s grid=64 pos=-0.770,.08,-1.611 radius=~.15,0.87,0.74,.38 angle=4.08 wind=-0.04 turbulence=1.6 color=#ff5471 spill=.18 power=.23
fire jet11 at=hit+44ms dur=1.11s grid=64 pos=-0.089,.08,-0.930 radius=~.15,0.87,0.74,.38 angle=-7.44 wind=0.07 turbulence=1.6 color=#ff5471 spill=.18 power=.23
flash snap at=hit dur=.11s pos=foot radius=.77 count=7 color=$gold
sparks wisps pos=foot at=hit dur=1.07s color=$gold accent=fff5dd speed=5.64 count=65 direction=0,1,0 spread=90 gravity=3.2 width=.018
sfx knock impact at=hit dur=.5s gain_db=-5
sfx shhh fire at=hit+75ms dur=1.17s gain_db=-6 fade_out=.4s
