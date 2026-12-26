scene "Airlock 07" dur=2.25s seed=82
mark hit 1.35s
mark slide hit-1100ms
let travel ~-.9,.86
let focus ~0:1.1,.6:.65,1:.08

// Valve releases, pressure vents to the left.
sfx valve crack at=slide-190ms dur=68ms pitch=2 pan=-.65 gain_db=-8 reverb=.19 decay=.24
sfx spring metal at=slide-178ms dur=125ms pitch=-4 pan=-.75 gain_db=-9,-18 highpass_hz=750
sfx purge wind at=slide-162ms dur=315ms pitch=17 pan=~-.83,-.46 width=.3,1.4 highpass_hz=2600 mid_hz=4800 mid_db=6 gain_db=~0:5,.18:5,.45:-3,1:-17 reverb=.2 decay=.24

// The motor, trolley and piston travel together. The panel vibrates underneath.
sfx clutch impact at=slide-22ms dur=230ms speed=1.6 pitch=5 pan=-.78 gain_db=-9 lowpass_hz=2150
sfx motor wind at=slide dur=1100ms pan=$travel width=$focus pitch=4 highpass_hz=280 lowpass_hz=1750 drive=.28 mid_hz=515 mid_db=6 gain_db=~0:-18,.18:-6,.55:-4,.76:-11,.9:-7,1:-18
sfx rail rumble at=slide dur=1100ms pan=$travel width=$focus pitch=15 highpass_hz=80 drive=.32 gain_db=~0:-13,.36:-9,.62:-7,.8:-15,.92:-7,1:-12
sfx piston wind at=slide dur=1100ms pan=$travel width=$focus pitch=10 highpass_hz=1200 gain_db=~0:-10,.1:1,.58:-2,.79:-9,.89:-1,1:-12 reverb=.15 decay=.32
sfx rotor metal at=slide dur=1100ms pan=$travel width=$focus pitch=-18 reverse=true highpass_hz=250 lowpass_hz=1250 drive=.21 gain_db=~0:-30,.17:3,.43:1,.62:-4,.81:-17,.92:-16,1:-28
sfx rollers debris at=slide dur=1100ms pan=$travel width=$focus pitch=2 highpass_hz=300 lowpass_hz=3400 gain_db=~0:-13,.25:-3,.7:-4,1:-18
sfx body rumble at=slide dur=1100ms pitch=1 width=.38 gain_db=~0:-18,.48:-7,.84:-9,1:-16
sfx brake whoosh at=hit-290ms dur=328ms pitch=6 highpass_hz=620 width=.2 pan=.44,.86 gain_db=-9

// Steel meets the stop, then the two locking dogs seat in succession.
sfx stop impact at=hit dur=420ms pitch=-2 pan=.41 width=.42 gain_db=-3 drive=.18 reverb=.26 decay=.32
sfx jamb metal at=hit+3ms dur=420ms pan=.79 pitch=-16 gain_db=~0:-7,.24:-15,1:-28 lowpass_hz=3900 reverb=.24 decay=.32
sfx gasket wind at=hit+8ms dur=188ms pan=.71,.45 width=.8 pitch=19 highpass_hz=2700 gain_db=-5,-6,-22 reverb=.24 decay=.26
sfx pin crack at=hit+151ms dur=90ms pitch=-7 pan=.84 gain_db=-7 mid_hz=1050 mid_db=3 reverb=.24 decay=.31
sfx latch crack at=hit+226ms dur=135ms pitch=-3 pan=.66 gain_db=-4 lowpass_hz=5800 reverb=.32 decay=.38
sfx catch metal at=hit+231ms dur=268ms pitch=-13 pan=.59 gain_db=~0:-10,.43:-23,1:-34 reverb=.26 decay=.27
sfx bolt impact at=hit+236ms dur=310ms pitch=7 speed=1.56 lowpass_hz=800 pan=.53 gain_db=-8 reverb=.27 decay=.32
