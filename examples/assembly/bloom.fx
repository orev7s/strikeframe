scene Assembly dur=1.7833333s bloom=.66 fps=60 seed=35 size=900x600

mark p0 0f
mark p0_hit p0+24f
let p0_hue #ffa441
let p0_turn ~-24,0,11,29
let p0_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p0_petal at=p0_hit-10f dur=53f angle=$p0_turn bounds=.2,-.14,1,.23 color=$p0_hue expr=$p0_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=6035979067781812781 x=-.17 y=~.46,.69,.94
light p0_bounce at=p0_hit dur=34f color=$p0_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=10964064161702457483 y=.22
sparks p0_pollen at=p0_hit dur=51f accent=fff6c1 bounce=.35 color=$p0_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=17085261367425757853 speed=7 spread=147 width=.019 y=.4
light p0_rim at=p0_hit-3f dur=41f color=$p0_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=11933981798194031781 x=-.76 y=.67 z=.14
sfx p0_snap crack at=p0_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=10 seed=16906940188957733779
sfx p0_wind whoosh at=p0_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=18288171554022064465
sfx p0_scatter glass at=p0_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=9299337961562566951
sfx p0_thud impact at=p0_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=17970097724464343212

mark p1 1f
mark p1_hit p1+24f
let p1_hue #fb5266
let p1_turn ~6,30,41,59
let p1_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p1_petal at=p1_hit-10f dur=53f angle=$p1_turn bounds=.2,-.14,1,.23 color=$p1_hue expr=$p1_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=9718060385873406864 x=-.17 y=~.46,.69,.94
light p1_bounce at=p1_hit dur=34f color=$p1_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=9492922516994431948 y=.22
sparks p1_pollen at=p1_hit dur=51f accent=fff6c1 bounce=.35 color=$p1_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=17028606259769373698 speed=7 spread=147 width=.019 y=.4
light p1_rim at=p1_hit-3f dur=41f color=$p1_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=12265285587202505860 x=-.76 y=.67 z=.14
sfx p1_snap crack at=p1_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=8 seed=4322402239034655192
sfx p1_wind whoosh at=p1_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=2929911329635777222
sfx p1_scatter glass at=p1_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=5831066090495212334
sfx p1_thud impact at=p1_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=1940785268927370923

mark p2 2f
mark p2_hit p2+24f
let p2_hue #ec3162
let p2_turn ~36,60,71,89
let p2_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p2_petal at=p2_hit-10f dur=53f angle=$p2_turn bounds=.2,-.14,1,.23 color=$p2_hue expr=$p2_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=14725356864226857603 x=-.17 y=~.46,.69,.94
light p2_bounce at=p2_hit dur=34f color=$p2_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=12461811746571002029 y=.22
sparks p2_pollen at=p2_hit dur=51f accent=fff6c1 bounce=.35 color=$p2_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=4428064097012344407 speed=7 spread=147 width=.019 y=.4
light p2_rim at=p2_hit-3f dur=41f color=$p2_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=12595463424831051927 x=-.76 y=.67 z=.14
sfx p2_snap crack at=p2_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=6 seed=7411449064316325437
sfx p2_wind whoosh at=p2_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=6028528767283038035
sfx p2_scatter glass at=p2_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=10632007475486076145
sfx p2_thud impact at=p2_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=7089715883814589550

mark p3 3f
mark p3_hit p3+24f
let p3_hue #ffa441
let p3_turn ~66,90,101,119
let p3_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p3_petal at=p3_hit-10f dur=53f angle=$p3_turn bounds=.2,-.14,1,.23 color=$p3_hue expr=$p3_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=12694786907166128238 x=-.17 y=~.46,.69,.94
light p3_bounce at=p3_hit dur=34f color=$p3_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=7210067860604625350 y=.22
sparks p3_pollen at=p3_hit dur=51f accent=fff6c1 bounce=.35 color=$p3_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=2455543277603831972 speed=7 spread=147 width=.019 y=.4
light p3_rim at=p3_hit-3f dur=41f color=$p3_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=12917759579982539718 x=-.76 y=.67 z=.14
sfx p3_snap crack at=p3_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=4 seed=2311628657494596802
sfx p3_wind whoosh at=p3_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=3703556586841329664
sfx p3_scatter glass at=p3_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=16383988043989812688
sfx p3_thud impact at=p3_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=4030638049719153541

mark p4 4f
mark p4_hit p4+24f
let p4_hue #fb5266
let p4_turn ~96,120,131,149
let p4_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p4_petal at=p4_hit-10f dur=53f angle=$p4_turn bounds=.2,-.14,1,.23 color=$p4_hue expr=$p4_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=17699831478598873089 x=-.17 y=~.46,.69,.94
light p4_bounce at=p4_hit dur=34f color=$p4_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=11332259351262801615 y=.22
sparks p4_pollen at=p4_hit dur=51f accent=fff6c1 bounce=.35 color=$p4_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=13140536231686450153 speed=7 spread=147 width=.019 y=.4
light p4_rim at=p4_hit-3f dur=41f color=$p4_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=13250189325337117113 x=-.76 y=.67 z=.14
sfx p4_snap crack at=p4_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=2 seed=8172708829498478831
sfx p4_wind whoosh at=p4_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=6793166391973813533
sfx p4_scatter glass at=p4_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=5666769682712443323
sfx p4_thud impact at=p4_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=6452573482202917736

mark p5 5f
mark p5_hit p5+24f
let p5_hue #ec3162
let p5_turn ~126,150,161,179
let p5_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p5_petal at=p5_hit-10f dur=53f angle=$p5_turn bounds=.2,-.14,1,.23 color=$p5_hue expr=$p5_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=8353128566587299604 x=-.17 y=~.46,.69,.94
light p5_bounce at=p5_hit dur=34f color=$p5_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=4645829426238362256 y=.22
sparks p5_pollen at=p5_hit dur=51f accent=fff6c1 bounce=.35 color=$p5_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=5545117789866682718 speed=7 spread=147 width=.019 y=.4
light p5_rim at=p5_hit-3f dur=41f color=$p5_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=13581493114345591192 x=-.76 y=.67 z=.14
sfx p5_snap crack at=p5_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=0 seed=13980869163565128020
sfx p5_wind whoosh at=p5_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=15371671141800374674
sfx p5_scatter glass at=p5_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=5480647613931157938
sfx p5_thud impact at=p5_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=14301476387922092071

mark p6 6f
mark p6_hit p6+24f
let p6_hue #ffa441
let p6_turn ~156,180,191,209
let p6_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p6_petal at=p6_hit-10f dur=53f angle=$p6_turn bounds=.2,-.14,1,.23 color=$p6_hue expr=$p6_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=1243764107295565767 x=-.17 y=~.46,.69,.94
light p6_bounce at=p6_hit dur=34f color=$p6_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=6112577899286507457 y=.22
sparks p6_pollen at=p6_hit dur=51f accent=fff6c1 bounce=.35 color=$p6_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=1379767456529713667 speed=7 spread=147 width=.019 y=.4
light p6_rim at=p6_hit-3f dur=41f color=$p6_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=13983732003233770171 x=-.76 y=.67 z=.14
sfx p6_snap crack at=p6_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-2 seed=11946911819888393881
sfx p6_wind whoosh at=p6_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=13347284406194160847
sfx p6_scatter glass at=p6_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=12878684235135698341
sfx p6_thud impact at=p6_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=14327402838145976826

mark p7 7f
mark p7_hit p7+24f
let p7_hue #fb5266
let p7_turn ~186,210,221,239
let p7_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p7_petal at=p7_hit-10f dur=53f angle=$p7_turn bounds=.2,-.14,1,.23 color=$p7_hue expr=$p7_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=7567268112724991282 x=-.17 y=~.46,.69,.94
light p7_bounce at=p7_hit dur=34f color=$p7_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=14038244016993445034 y=.22
sparks p7_pollen at=p7_hit dur=51f accent=fff6c1 bounce=.35 color=$p7_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=7225969367415125376 speed=7 spread=147 width=.019 y=.4
light p7_rim at=p7_hit-3f dur=41f color=$p7_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=14315035796000431098 x=-.76 y=.67 z=.14
sfx p7_snap crack at=p7_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-4 seed=17827133209778188318
sfx p7_wind whoosh at=p7_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=16426760626760834908
sfx p7_scatter glass at=p7_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=7517667982578716340
sfx p7_thud impact at=p7_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=16767353536800172721

mark p8 8f
mark p8_hit p8+24f
let p8_hue #ec3162
let p8_turn ~216,240,251,269
let p8_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p8_petal at=p8_hit-10f dur=53f angle=$p8_turn bounds=.2,-.14,1,.23 color=$p8_hue expr=$p8_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=12696948852873885301 x=-.17 y=~.46,.69,.94
light p8_bounce at=p8_hit dur=34f color=$p8_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=18142420241548299891 y=.22
sparks p8_pollen at=p8_hit dur=51f accent=fff6c1 bounce=.35 color=$p8_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=8752987488150749189 speed=7 spread=147 width=.019 y=.4
light p8_rim at=p8_hit-3f dur=41f color=$p8_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=14638457903739835357 x=-.76 y=.67 z=.14
sfx p8_snap crack at=p8_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-6 seed=12708171586144314763
sfx p8_wind whoosh at=p8_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=14107418216506641177
sfx p8_scatter glass at=p8_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=451247983500518975
sfx p8_thud impact at=p8_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=13780336754165701124

mark p9 9f
mark p9_hit p9+24f
let p9_hue #ffa441
let p9_turn ~246,270,281,299
let p9_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p9_petal at=p9_hit-10f dur=53f angle=$p9_turn bounds=.2,-.14,1,.23 color=$p9_hue expr=$p9_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=16315976749267762456 x=-.17 y=~.46,.69,.94
light p9_bounce at=p9_hit dur=34f color=$p9_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=16614199660441950676 y=.22
sparks p9_pollen at=p9_hit dur=51f accent=fff6c1 bounce=.35 color=$p9_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=11250239162113890762 speed=7 spread=147 width=.019 y=.4
light p9_rim at=p9_hit-3f dur=41f color=$p9_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=14969761696506496028 x=-.76 y=.67 z=.14
sfx p9_snap crack at=p9_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-8 seed=141648901250790064
sfx p9_wind whoosh at=p9_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=17186894432778244974
sfx p9_scatter glass at=p9_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=6999106099093958406
sfx p9_thud impact at=p9_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=16206776001631754691

mark p10 10f
mark p10_hit p10+24f
let p10_hue #fb5266
let p10_turn ~276,300,311,329
let p10_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p10_petal at=p10_hit-10f dur=53f angle=$p10_turn bounds=.2,-.14,1,.23 color=$p10_hue expr=$p10_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=18017109240177958315 x=-.17 y=~.46,.69,.94
light p10_bounce at=p10_hit dur=34f color=$p10_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=1184416119655631989 y=.22
sparks p10_pollen at=p10_hit dur=51f accent=fff6c1 bounce=.35 color=$p10_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=17162527642516397087 speed=7 spread=147 width=.019 y=.4
light p10_rim at=p10_hit-3f dur=41f color=$p10_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=15299939530376855439 x=-.76 y=.67 z=.14
sfx p10_snap crack at=p10_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-10 seed=3221688093480799733
sfx p10_wind whoosh at=p10_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=1829760164201177211
sfx p10_scatter glass at=p10_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=5819844355852233609
sfx p10_thud impact at=p10_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=2899954913515947462

mark p11 11f
mark p11_hit p11+24f
let p11_hue #ec3162
let p11_turn ~306,330,341,359
let p11_glow smoothstep(.22,.3,x)*smoothstep(.98,.91,x)*smoothstep(.006,-.004,abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21)))*(.12+.53*step(y,.035)+3.3*exp(-262*abs(abs(y-.22*(x-.3)*(x-.3))-.105*sin(4.2*(x-.21))))+2.9*exp(-156*abs(y-.14*(x-.28)*(x-.28)))+2.7*exp(-210*(x-1.6*t)^2))
field p11_petal at=p11_hit-10f dur=53f angle=$p11_turn bounds=.2,-.14,1,.23 color=$p11_hue expr=$p11_glow mask=!actor opacity=~0:0,.19:1,.62:.86,1:0 power=.78 radius=~0:.25,.19:1.95,.31:2.15,.6:2.3,1:2.41 seed=5893869167602761750 x=-.17 y=~.46,.69,.94
light p11_bounce at=p11_hit dur=34f color=$p11_hue pos=foot power=~0,.44,.19,0 radius=3.2 seed=14388423940450467502 y=.22
sparks p11_pollen at=p11_hit dur=51f accent=fff6c1 bounce=.35 color=$p11_hue count=5 direction=-.17,.82,.04 drag=2.7 gravity=11.5 seed=12028687758032495276 speed=7 spread=147 width=.019 y=.4
light p11_rim at=p11_hit-3f dur=41f color=$p11_hue mask=target pos=target power=~0,.14,.1,0 radius=2 seed=15631243318580003870 x=-.76 y=.67 z=.14
sfx p11_snap crack at=p11_hit dur=180ms fade_out=80ms gain_db=-12 lowpass_hz=4000 pitch=-12 seed=9029848427547448954
sfx p11_wind whoosh at=p11_hit-11f dur=18f gain_db=-25 highpass_hz=150 pitch=1 seed=10412768727869149640
sfx p11_scatter glass at=p11_hit+2f dur=37f decay=230ms fade_out=12f gain_db=-20 lowpass_hz=5800 pitch=-11 reverb=.15 seed=7589874494178196744
sfx p11_thud impact at=p11_hit dur=310ms gain_db=-20 lowpass_hz=800 pitch=-6 seed=10748857823530192317
