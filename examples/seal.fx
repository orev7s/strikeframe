# Verdigris. Two nibs draw the seal. A brass flower opens above it.
# Try jade.value=#9975ff for violet enamel or strike.value=.7 for a lighter hammer.
scene "Verdigris" dur=2.6s fps=60 size=900x600 seed=391 bloom=.82
mark hit 1400ms
mark crest hit-4f
point crown -1.7,3.8,0
let jade #0be7b6
let brass #ffb432
let pearl #fffbd8
let strike 1

# Black additive ink writes only to the mask. The two halves sweep in unison.
wave ripple pos=foot at=150ms dur=470ms color=$jade accent=$pearl jitter=0 radius=1.36 width=.045
field nib pos=foot at=195ms dur=1900ms color=000 bias=6 radius=2.77 expr="smoothstep(.023,-.023,fract(atan2(1.55*y,x)/pi)-3.22*t+.09*r)"
seal dial pos=foot at=195ms dur=1900ms mask=nib color=$jade accent=$brass radius=~0:1.46,.19:2.12,.61:2.16,.67:2.24,1:2.15 width=.029 count=18 speed=.81 spill=.41
ring rim plane=ground pos=foot at=650ms dur=1410ms color=$brass accent=$pearl radius=~0:2.49,.21:2.32,.65:2.37,1:2.38 width=.021 power=.87
light bounce pos=foot at=340ms dur=1720ms x=1.03 y=.26 z=.87 radius=3.69 color=$jade power=~0,.54,.78,1.6,0
vortex pollen pos=target at=430ms dur=1310ms color=$brass accent=$pearl radius=~0:2.3,.42:1.64,.82:1.15,1:.68 y=.32,.84,1.13 bend=3.38 width=.027 count=59 speed=.7

# The flower opens around a small rotating heart.
ring cradle pos=crown at=580ms dur=1100ms color=$jade radius=~0:.18,.38:.67,.74:.65,1:1.13 width=.023
orb heart pos=crown at=530ms dur=1110ms color=$brass accent=$pearl radius=~0:.13,.45:.38,.65:.39,.8:.26,1:.04 blend=over width=.04 speed=1.25
field flower pos=crown at=680ms dur=1120ms color=$brass radius=~0:1.26,.47:1.39,.63:1.42,1:1.98 angle=0,35 expr="smoothstep(.15,-.03,r-1.75*t)*smoothstep(.14,.23,r)*exp(-71*abs(abs(r-.57)+.34*abs(sin(4*a))-.31))" power=2.64 fade_out=375ms
field tips pos=crown at=790ms dur=1010ms color=$pearl radius=~0:1.56,.57:1.51,1:1.98 angle=1,-36 expr="smoothstep(.15,-.02,r-2*t)*exp(-59*abs(abs(r-.74)+.51*abs(sin(4*a))-.22))" power=1.66 fade_out=335ms
field teeth pos=crown at=930ms dur=855ms color=$jade angle=5,-21 radius=~0:1.39,.54:1.65,1:1.67 expr="smoothstep(.53,.68,r)*smoothstep(.97,.7,r)*exp(-5*abs(sin(24*a)))" power=~0,1.12,.97,0
field lace pos=crown at=710ms dur=1050ms color=$brass angle=0,35 radius=~0:1.18,.6:1.13,1:.35 expr="smoothstep(.15,-.03,r-1.68*t)*exp(-75*abs(r-.65-.14*cos(8*a)))" power=1.5 fade_out=313ms

# Lock the two escapements and scatter the gold.
light wash pos=target at=hit-175ms dur=650ms color=$brass radius=3.74 y=1.53,.4,-.24 power=~0,1.44,1.01,0
flash lock pos=crown at=hit dur=169ms angle=90 width=.031 count=4 color=$brass accent=$pearl radius=.93 spill=.5 force=$strike
sparks sweep pos=crown at=hit+10ms dur=556ms color=$jade accent=$pearl width=.019 count=57 speed=9.57 direction=0,-1,0 spread=119 gravity=16 bounce=.23 drag=3.11
wave chime pos=foot at=hit+25ms dur=489ms color=$brass accent=$pearl jitter=.006 radius=2.47 width=.078
shards leaf pos=crown at=hit dur=941ms color=$brass accent=$pearl force=$strike width=.171 count=47 speed=4.8 direction=0,-1,0 spread=108 gravity=12 bounce=.48 drag=2.1

# Two clockwork clicks and a reversed bell rise into the lock.
sfx latch metal at=165ms dur=360ms pitch=7 speed=2.3 gain_db=-12 pan=-.27 highpass_hz=620 lowpass_hz=7200 echo=.23 echo_ms=88 feedback=.24
sfx glide whoosh at=222ms dur=730ms pitch=5 gain_db=-9 highpass_hz=120 width=1.37
sfx catch metal at=603ms dur=328ms pitch=-1 speed=2.95 pan=.27 gain_db=-11 lowpass_hz=5600 echo=.17 echo_ms=56 feedback=.38
sfx winding metal at=hit-670ms dur=650ms reverse=true gain_db=-7 pitch=-7 lowpass_hz=4600 fade_out=55ms width=1.48
sfx press impact at=hit dur=520ms pitch=4 gain_db=-3 lowpass_hz=1850 pan=-.12 force=$strike
sfx bell metal at=hit dur=816ms pitch=-12 gain_db=-4 pan=-.11 lowpass_hz=5100 reverb=.27 decay=.23s fade_out=235ms force=$strike
sfx dust glass at=hit+108ms dur=689ms pitch=2 highpass_hz=1900 gain_db=-15 width=1.7 reverb=.3 decay=.25s
