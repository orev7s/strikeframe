scene "Crossing light" size=540x360 fps=48 dur=2s
mark hit 750ms
# Move the aim ahead of the lamp, then let the cone close behind it.
light key type=spot at=hit-600ms dur=1.5s pos=-2.1,4.2,2 x=~0,1.6,4.4 to=foot aim_x=~0:-2,.4:0,.75:3.4,1:5.3 cone=~22,44,28 feather=.21 kelvin=~0:1900,.4:2500,.68:10800,1:12000 power=~0:0,.4:1.34,.6:.83,.72:.24,1:0 size=.22 shadow=1 specular=.47
light rim type=area at=hit-500ms dur=1.25s pos=.68,1.84,-2.67 to=target color=#33c9ff size=1.3 range=5.1 power=~0,2.32,.9,0
sfx sweep whoosh at=hit-540ms dur=900ms gain_db=-10 pan=~-.32,.35 pitch=6
sfx switch crack at=hit dur=128ms gain_db=-8 pitch=-5 pan=-.25 lowpass_hz=5500
