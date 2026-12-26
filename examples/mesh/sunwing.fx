scene "Sunwing" dur=2.3s fps=30 size=900x600 seed=211 bloom=.36
mark hit 1s
point prism -1.165,3.61,-.1
point pool -1.7,.026,0
point strike -2.13,1.78,.03
let gold #ffae39
let rose #ff3c87
let ice #39fadc

# Unfurl opens its four panels 24 frames into the Blender clip.
mesh flight path=sunwing.glb clip=Unfurl at=hit-800ms dur=1.6s pos=-.83,3.53,-.3 radius=2.49 angle=-31 pitch=-22 power=1.17 accent=$gold rim=.08 count=120 speed=2.5 width=.014 gravity=4 fade_in=140ms fade_out=230ms
trail fuse at=hit-810ms dur=810ms from=1.21,1.37,.12 to=prism sweep=.57 bend=.32 sway=.93 width=.105 color=$ice accent=#fffac5 count=4 power=.73 jitter=.058
trail tint at=hit-810ms dur=810ms from=1.29,1.54,.14 to=prism sweep=.64 bend=.32 sway=.89 width=.043 color=$gold accent=#fffac5 count=2 power=.92 jitter=.051
light gleam at=hit-680ms dur=1.38s pos=-.74,1.29,-.12 x=1.14,0,-.35 color=$rose radius=3.67 power=0,.56,1.64,.92,0
light lacquer at=hit-480ms dur=1.15s pos=.23,4.17,-2.32 radius=4.9 color=#ffecd7 power=.08,1.21,1.79,1.11,0 fade_in=220ms
field petals at=hit-500ms dur=1.24s pos=pool plane=ground radius=~0:0,.36:2.3,.63:2.35,1:2.5 angle=0,25 expr="exp(-55*abs(r-.49-.35*cos(4*a)^2))+.26*exp(-13*abs(r-.49-.33*cos(4*a)^2))*smoothstep(1,.79,r)" color=$gold power=.88 fade_in=330ms fade_out=640ms
field rays at=hit-360ms dur=810ms pos=pool plane=ground radius=~1.04,2.08,2.21 angle=-15,0 expr="exp(-54*abs(r-.45-.21*cos(8*a)))*(.4+.6*sin(a*4)^2)" color=$ice power=.83 fade_in=290ms fade_out=420ms
trail ray at=hit-170ms dur=340ms sweep=.5 from=prism to=strike bend=.29 sway=.25 width=.17 color=$rose accent=$gold power=1.22 jitter=.075
trail goldray at=hit-178ms dur=356ms sweep=.5 from=prism to=strike bend=.31 sway=.13 width=.048 color=$gold accent=#fff power=.88 jitter=.04
flash glint at=hit dur=155ms pos=strike count=6 angle=-36 width=.024 radius=.77 color=$rose power=1.64 spill=.33
wave leaves at=hit-180ms dur=680ms pos=pool radius=2.24 width=.036 color=$rose power=1.3
flash pearl at=hit dur=190ms pos=prism count=5 angle=14 width=.022 radius=.59 color=$gold power=1.4 spill=.29
sparks pollen at=hit dur=840ms pos=prism direction=0,-1,.04 spread=82 count=86 speed=6.75 width=.021 color=$gold accent=#fff6d8 gravity=7
wave dust at=hit dur=540ms pos=pool radius=2.24 width=.026 color=$ice power=.78

sfx flutter whoosh at=hit-790ms dur=415ms pan=.54,.05 gain_db=-14 pitch=9
sfx wing whoosh at=hit-561ms dur=361ms pan=.16,-.12 gain_db=-17 pitch=3
sfx hinges metal at=hit-380ms dur=380ms gain_db=-18 pitch=5 reverse=true
sfx snap crack at=hit dur=182ms gain_db=-5 pitch=5
sfx drum impact at=hit dur=402ms gain_db=-8 pitch=-4 lowpass_hz=1760
sfx bells glass at=hit+18ms dur=573ms gain_db=-14 pitch=-2 pan=-.1,-.35 reverb=.12 decay=.26
sfx turn whoosh at=hit+203ms dur=510ms gain_db=-16 pitch=5 pan=-.07,-.55
sfx ember glass at=hit+310ms dur=630ms gain_db=-25 pitch=9 pan=-.48 fade_in=32ms fade_out=210ms
