scene "Sunwing in amber" size=900x600 fps=60 dur=2.2s bloom=.16
mark hit 1s
point pivot -.48,3.78,-.15
let rise hit-800ms
let lights_off false

# Unfurl opens 800 ms into the clip. Set lights_off.value=true and wings.power=1 for the stock rig.
mesh wings path=../mesh/sunwing.glb clip=Unfurl at=$rise dur=1.6s pos=pivot power=0 radius=~0:.6,.29:1.61,.5:1.93,.7:1.74,1:.5 angle=~-63,-54,-37,-26,4 y=~-.63,-.16,0,.25,.76 pitch=-39 roll=~9,-8,-4,5,-17 fade_in=160ms fade_out=190ms

# Rake the gold across the hinge. Bring the blue disk in from the other side.
light gold type=spot at=$rise dur=1.6s pos=-3.2,5.05,1.96 to=pivot aim_x=~-1.5,-.21,.95 cone=~62,56,53 feather=.44 size=.39 range=7 color=#ffbf7b kelvin=~2400,5400,2800 power=~0,.5,.77,.52,0 specular=.66 mute=$lights_off
light silk type=area at=$rise dur=1.6s pos=.87,4.42,1.96 x=~1.25,.04,-1.5 to=pivot color=#31bbff power=~0,1.06,1.48,.9,0 size=1.01 range=5.65 specular=.66 mute=$lights_off
light ember type=point at=hit-390ms dur=780ms pos=-1.05,3.06,.46 x=~-.82,0,1.36 size=.46 range=2.82 color=#ff4966 power=~0,.33,0 mute=$lights_off

# Hold the folds and the reverse side without washing the floor.
light fill type=sun at=$rise dur=1.6s pos=-1.4,5.2,3 to=pivot angle=18 color=#fff7db power=~.42,.28,.16,.27,.52 mask=wings mute=$lights_off
light back type=area at=$rise dur=1.6s pos=.71,3.05,-3.15 x=~-1.35,0,.87 to=pivot color=#8ad4ff size=1.19 range=6.8 power=~.95,2.34,2.67,1.71,.86 specular=~0:.42,.33:.15,.43:.16,.5:.78,1:.52 mask=wings mute=$lights_off

# Only this spot casts shadows. At hit the wings project just left of the gray capsule.
light pool type=spot at=$rise dur=1.6s pos=8.3,25,21 x=~-7,0,-7 to=-2.22,0,-4.32 aim_x=~1.4,0,1.4 color=#ffac69 kelvin=~2300,6200,2600 power=~0,.68,1.55,.69,0 range=48 falloff=0 size=.16 cone=10.25 feather=.48 shadow=1 specular=0 mask=!wings mute=$lights_off

sfx lift whoosh at=$rise dur=540ms pitch=7 gain_db=-11 pan=.35,-.2
sfx windup glass at=hit-380ms dur=380ms pitch=-5 reverse=true lowpass_hz=3000 gain_db=-15 pan=-.18
sfx flick crack at=hit dur=132ms pitch=8 gain_db=-6 highpass_hz=360
sfx latch metal at=hit dur=470ms pitch=-8 gain_db=-12 reverb=.14 decay=.32 pan=.08 lowpass_hz=4000
sfx fold whoosh at=hit+88ms dur=480ms pitch=8 gain_db=-16 pan=-.18,.45
sfx tap impact at=hit dur=255ms pitch=8 lowpass_hz=800 gain_db=-12
