# Copper bloom. See docs/assembly.md for the twelve-petal scene.
scene "Copper bloom" dur=96f fps=60 size=900x600 bloom=.66
mark hit 24f
let hue #ffa14a
let turn ~-24,0,11,29
let glow "smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))"

field petal x=-.17 mask=!actor at=hit-10f dur=53f color=$hue y=~.46,.69,.94 expr=$glow bounds=.2,-.14,1,.23 angle=$turn radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 opacity=~0:0,.19:1,.62:.86,1:0 power=.78
light bounce at=hit dur=34f pos=foot y=.22 radius=3.2 color=$hue power=~0,.44,.19,0
sparks pollen at=hit dur=51f color=$hue accent=fff6c1 y=.4 count=5 width=.019 direction=-.17,.82,.04 spread=147 speed=7 gravity=11.5 drag=2.7 bounce=.35
light rim at=hit-3f dur=41f pos=target x=-.76 y=.67 z=.14 radius=2 color=$hue power=~0,.14,.1,0 mask=target

sfx snap crack at=hit dur=180ms gain_db=-12 pitch=5 lowpass_hz=4000 fade_out=80ms
sfx wind whoosh at=hit-11f dur=18f gain_db=-25 pitch=1 highpass_hz=150
sfx scatter glass at=hit+2f dur=37f pitch=-11 gain_db=-20 lowpass_hz=5800 fade_out=12f reverb=.15 decay=230ms
sfx thud impact at=hit dur=310ms pitch=-6 lowpass_hz=800 gain_db=-20
