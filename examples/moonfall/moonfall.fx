scene "Moonfall" dur=222f fps=60 size=1440x960 seed=57231 bloom=.78
mark hit 102f
// Shift hit.at to retime every layer. Try hit.at=96f for an earlier catch.
// For a later catch, extend scene.dur by the same amount to keep the reverb tail.
// The point of contact lies on the near edge of the lunar disc.
point impact -.78,3.1,.25
point guard 1.58,1.28,.36

// Descent and rebound. Curves share one clock. Contact at 84/120 = .7.
// Hold a few frames for compression, then reverse both spin and direction.
let voyage 120f
let east 0:-5.12,.25:-4.61,.45:-3.94,.6:-2.94,.7:-2.12,.72:-2.04,.74:-2.11,.755:-2.28,.77:-2.57,.8:-3.51,.825:-4.57,.9:-8,1:-13
let altitude 0:7.8,.25:6.1,.45:5.36,.6:4.97,.7:4.46,.72:4.4,.74:4.46,.755:4.6,.77:4.81,.8:5.46,.825:6.02,.9:8.25,1:11.5
let depth 0:-2.04,.25:-1.76,.45:-1.5,.6:-1.23,.7:-.69,.72:-.62,.74:-.68,.77:-.78,.825:-1.25,.9:-2.24,1:-4
let extent 0:.48,.25:.82,.45:1.19,.6:1.6,.7:1.94,.72:1.96,.74:1.93,.77:1.8,.825:1.4,.9:.81,1:.35
mesh luna at=hit-84f dur=$voyage pos=0,0,0 path=moon.glb x=$east y=$altitude z=$depth radius=$extent angle=0:-38,.45:-23,.7:-3,.72:0,.77:-12,.9:-98,1:-170 pitch=0:-24,.7:3,1:44 roll=0:7,.7:0,1:-120 color=#f6faff accent=#6ccfff rim=0:.39,.68:.52,.72:.75,.76:1.72,.81:.9,1:.59 power=.58

// The penumbra follows the ground projection. The bow wave rides the leading limb.
// airSize is 1.68 times extent, leaving room around the mesh for the wake.
let sky 0,0,0
let airSize 0:.81,.25:1.38,.45:2,.6:2.68,.7:3.26,.72:3.29,.74:3.24,.77:3.02,.825:2.35,.9:1.36,1:.59
field penumbra at=hit-84f dur=$voyage pos=floor x=$east z=$depth radius=0:4.7,.6:3.9,.72:3.55,.9:6.1,1:6.5 plane=ground blend=multiply color=#101932 opacity=0:0,.2:.26,.55:.62,.72:.86,.85:.13,1:0 expr="smoothstep(.98,.23,r)" mask=floor
light skylight at=hit-84f dur=$voyage pos=0,-1.35,0 x=$east y=$altitude z=$depth radius=5.78 color=#247aff power=0:0,.2:1.18,.55:2.55,.7:3.6,.74:2.84,.8:2.8,.9:0,1:0
field atmosphere at=hit-84f dur=$voyage pos=$sky x=$east y=$altitude z=$depth radius=$airSize color=#1831ff accent=#4eeaff power=0:.1,.3:.69,.58:.78,.69:1.24,.73:.5,.8:.25,.92:0 expr="smoothstep(.99,.77,r)*exp(-13*abs(r-.594))*(.32+.63*smoothstep(-.84,.46,x-y)+.14*sin(5*a+30*t))" bias=-.16
field compression at=hit-84f dur=$voyage pos=$sky x=$east y=$altitude z=$depth radius=$airSize color=#2486ff accent=#aeffff power=0:0,.26:.7,.58:1.3,.69:1.14,.74:0,1:0 expr="smoothstep(-.31,.61,x-y)*(exp(-190*abs(r-.613-.006*sin(a*17+t*26)))+.6*exp(-110*abs(r-.635-.009*cos(a*13+t*24))))" bias=.4
field wake at=hit-84f dur=$voyage pos=$sky x=$east y=$altitude z=$depth radius=$airSize color=#2554ff accent=#6cefff power=0:0,.2:.55,.54:.81,.69:.95,.75:0,1:0 expr="smoothstep(.97,.61,r)*smoothstep(.61,-.32,x-y)*smoothstep(.49,.59,.72*abs(x+y))*pow(fbm(12*(x+y),2*(x-y)+t*8),3)*3" bias=-.54
field streamers at=hit-84f dur=$voyage pos=$sky x=$east y=$altitude z=$depth radius=$airSize color=#397afa accent=#ade6ff power=0:0,.3:.68,.62:.95,.7:1.26,.77:0,1:0 expr="smoothstep(.985,.59,r)*smoothstep(.46,-.21,x-y)*(exp(-350*abs(.71*abs(x+y)-.587+.015*sin(3*a+18*t)))+exp(-410*abs(.71*abs(x+y)-.678-.04*cos(a*5-29*t))))" bias=-.2
sparks chips at=hit-50f dur=48f pos=-4.72,5.36,-1.79 count=34 speed=4.38 gravity=3.1 drag=.38 spread=140 direction=0,1,-.4 color=#328dff accent=#7fffff power=1.2 width=.013

// Windup. Gather sparks on the actor’s right as the moon bears down.
point fuse 3.09,.98,1.39
halo ignite at=hit-41f dur=35f pos=fuse radius=.1,.54,.85,.29 power=0,.58,.79,2,0 color=#ff5814 accent=#ffefb1 spill=.9
field star at=hit-36f dur=31f pos=fuse radius=~0,.58,.4,1.38,.22 color=#ff7b10 accent=#fff8bd power=0,1.2,2.2,2.8,0 expr="exp(-390*abs(x*y)-3*r)" angle=-18,18
sparks cinders at=hit-32f dur=40f pos=guard count=23 width=.014 direction=1,.01,.8 spread=46 speed=4 gravity=-2.3 drag=1.25 power=0,.77,1.18,.7,0 color=#ff6921 accent=#ffe793
light footing at=hit-38f dur=48f pos=base radius=2.88 power=0,.49,.76,1.22,1.8,0 color=#ff5b21
trail focus at=hit-38f dur=34f from=guard to=fuse sweep=.72 bend=.23 sway=.05 width=.033 color=#ff5c03 accent=#ffdb67 power=0,1.2,1.6,1.95,0 bias=.68 count=3 jitter=.06
trail hook at=hit-32f dur=30f from=guard to=fuse sweep=.61 bend=-.26 sway=-.11 width=.011 color=#fb510a accent=#ffa142 power=0,.88,1.34,1.6,0 bias=.68 count=1
light firelight at=hit-13f dur=27f pos=guard radius=2.75 color=#ff720c power=0,.52,.88,.65,0
field corona pos=fuse at=hit-36f dur=33f radius=~1.9,1.48,1.11,.42,.06 color=#f93908 accent=#ffe090 expr="smoothstep(-.97,.97,cos(17*a+23*t))*exp(-80*abs(r-.73+.11*cos(2*a+8*t)))*(.56+.34*sin(5*a-21*t))" power=0,1.15,1.34,1.66,0

// A rising crescent. Sweep clockwise from the low right toward the contact.
// atan2(-x,-y) measures from the bottom of the arc. The four layers share a pivot.
point pivot 2.6,4.2,.6
let arcRadius 4.05
field veil pos=pivot radius=$arcRadius at=hit-11f dur=33f color=#ff1306 accent=#ff8c34 power=0:0,.18:.88,.32:1.09,.5:1.12,.7:.7,1:0 expr="smoothstep(-.84,-.05,atan2(-x,-y)-max(0,5*t-2.17))*smoothstep(-.82,-.34,5.86*t-atan2(-x,-y)-1.61)*smoothstep(2,1.32,atan2(-x,-y))*exp(-15*abs(r-.78+.02*cos(5*a+17*t)))*smoothstep(.853,.836,r)" bias=2
field edge pos=pivot radius=$arcRadius at=hit-11f dur=33f color=#ff5a14 accent=#ffdf72 power=0:0,.15:.79,.33:1.66,.52:1.79,.65:1.46,1:0 expr="smoothstep(-.84,-.15,atan2(-x,-y)-max(0,5*t-2.25))*smoothstep(-.82,-.58,5.86*t-atan2(-x,-y)-1.61)*smoothstep(2,1.32,atan2(-x,-y))*(2.8*exp(-270*abs(r-.842))+.77*exp(-70*abs(r-.816+.009*sin(7*a+12*t))))" bias=2
field filigree pos=pivot radius=$arcRadius at=hit-11f dur=33f color=#ffb52c accent=#fff6b6 power=0:0,.16:.74,.33:1.48,.5:1.53,.74:.74,1:0 expr="smoothstep(-.95,0,atan2(-x,-y)-max(0,4.9*t-2.2))*smoothstep(-.84,-.44,5.86*t-atan2(-x,-y)-1.61)*smoothstep(2,1.34,atan2(-x,-y))*(exp(-360*abs(r-.883+.031*sin(4*a+9*t)))+exp(-324*abs(r-.805+.097*sin(3*a+8*t)))+.8*exp(-395*abs(r-.74+.045*cos(6*a+13*t))))" bias=2
field thread pos=pivot radius=$arcRadius at=hit-11f dur=33f color=#ff3509 accent=#fff78e power=0:0,.18:1.15,.32:1.58,.5:1.52,.7:.79,1:0 expr="smoothstep(-.86,-.01,atan2(-x,-y)-max(0,5*t-2.1))*smoothstep(-.86,-.52,5.86*t-atan2(-x,-y)-1.61)*smoothstep(2,1.29,atan2(-x,-y))*smoothstep(.106,.026,abs(r-.785))*(.64+.36*cos(29*a+72*t))*exp(-120*abs(r-.769+.04*cos(4*a+22*t)))" bias=2

// Contact, the spray of hot fragments and the slower pressure wave below.
flash glint pos=impact at=hit dur=11f radius=1.02 count=8 power=1.84 color=#ff922d accent=#fff5b1 bias=3
sparks flecks at=hit-9f dur=35f pos=fuse count=42 width=.012 direction=-1,.04,-1 spread=27 speed=10.8 gravity=6 drag=2.3 power=1.35 color=#ff5314 accent=#ffd376
field shardsun pos=impact at=hit-1f dur=15f radius=.4,1.7,2.15,2.53,2.85 color=#ffa21d accent=#ffffbb power=0:0,.068:1.85,.18:1.7,.53:.53,1:0 expr="smoothstep(.99,.6,r)*exp(-3.2*r)*pow(saturate(.64*cos(12*a+3*t)+.36*cos(25*a-5*t)+.21),9)" bias=2.8
rays burst pos=impact at=hit dur=15f radius=2.27 width=.014 count=21 color=#ff8635 accent=#ffe79e power=1.78 bias=3
rays burstBlue pos=impact at=hit+1f dur=16f angle=147 spread=57 radius=2.67 width=.015 count=13 color=#00a5ff accent=#c6faff power=1.5 bias=3
wave shield pos=impact plane=face at=hit dur=13f radius=2.12 width=.019 color=#ff5624 accent=#ffdb7a power=.55 bias=1.8 jitter=.065
light kiss pos=impact at=hit-3f dur=30f radius=5.6 power=0:0,.1:2.61,.18:2.88,.34:1.95,.6:1,1:0 color=#ff7b22
halo pulse pos=impact at=hit-2f dur=20f radius=0:.1,.15:.8,.32:1.14,1:1.41 power=0:0,.1:1.38,.25:.72,1:0 color=#ff480e accent=#ffe79c bias=2
sparks flare pos=impact at=hit-2f dur=34f count=29 speed=26 gravity=5.2 drag=3.16 direction=-.18,1,-.16 spread=58 width=.015 color=#ff7411 accent=#fff690 power=2.7
sparks spall pos=impact at=hit+1f dur=48f count=37 speed=15.5 gravity=11.8 drag=2.2 direction=-.34,-.16,-1 spread=60 width=.014 color=#ff9833 accent=#fffac1 power=1.5
shards grit pos=impact at=hit dur=90f count=24 speed=10 gravity=17 drag=1.9 direction=-.6,0,-.5 spread=108 width=.147 color=#cc600e accent=#ffdf73 power=1.5
wave pressure at=hit+5f dur=30f pos=-.65,.02,.03 plane=ground radius=4.53 width=.046 jitter=.09 color=#ff7423 accent=#ffed9e power=.43
dust soot pos=-.7,.05,0 at=hit+4f dur=74f count=28 speed=6.4 gravity=1.4 drag=2.26 direction=-.6,.11,-.7 spread=62 width=.29 color=#8799bf accent=#ffc98a power=.63
field scatter pos=impact at=hit+1f dur=23f radius=.1,1.39,2.24,2.79,3.2 color=#f46213 accent=#ffc13a power=0,1.8,1.41,.87,0 expr="smoothstep(.015,0,abs(r-.81-.081*cos(4*a+4*t)))*pow(saturate(cos(27*a+3*t)*cos(3*a-7*t)),2)" bias=1.6

// Cold ejecta leave through the upper left, behind the retreating moon.
point exit -7.52,7.63,-2.11
trail return at=hit+6f dur=35f from=impact to=exit sweep=.44 bend=-.17 sway=-.1 width=.24 color=#3e54ff accent=#87fbff power=0:.2,.37:1.6,.5:1.4,1:0 bias=-.84 count=5 jitter=.08
trail eject at=hit+7f dur=31f from=impact to=exit sweep=.5 bend=.53 sway=-.1 width=.067 color=#129eff accent=#d4ffff power=0:.5,.34:1.72,.5:1.32,1:0 bias=-.59 count=3 jitter=.07
sparks blue pos=impact at=hit+4f dur=49f count=32 speed=21.4 gravity=7.4 drag=3.11 direction=-.87,.87,-1 spread=29 width=.016 color=#2068ff accent=#79ffff power=1.76
shards splinters pos=impact at=hit+5f dur=85f count=20 speed=15.3 gravity=17.4 drag=2.37 direction=-.87,.35,-1 spread=61 width=.152 color=#3367c6 accent=#83e5ff power=1.41
light residual pos=impact at=hit+8f dur=43f radius=4.9 color=#4797ff power=0,1.3,.95,.48,0

// The approach. Deep pressure opens towards centre, then drops away before contact.
sfx tide rumble at=hit-96f dur=96f gain_db=-24,-16,-12,-9,-8,-6,-6 pan=-.42,-.35,-.26,-.14,-.08 width=.58 pitch=-3 highpass_hz=30 lowpass_hz=440 fade_in=220ms fade_out=72ms
sfx air wind at=hit-83f dur=83f gain_db=-21,-15,-13,-8,-6,-4 pan=-.8,-.52,-.22 width=1.35 pitch=-5 lowpass_hz=4300 fade_in=85ms fade_out=95ms
sfx pull whoosh at=hit-54f dur=55f gain_db=-13,-9,-4 pan=-.68,-.18 width=1.2 pitch=-9 lowpass_hz=1200
sfx draw metal at=hit-40f dur=32f reverse=true gain_db=-23,-17,-13 pan=.52 width=.47 pitch=3 lowpass_hz=7600 fade_out=66ms
sfx cut whoosh at=hit-12f dur=17f gain_db=-7 pan=.76,.44,.03,-.16 width=.84 pitch=6 highpass_hz=180

// The lock. These attacks share the frame and sample at the mark.
sfx catch crack at=hit dur=11f gain_db=-7 pan=.03 pitch=-2 drive=.18
sfx anvil metal at=hit dur=63f gain_db=-8 pan=.06,.18 width=.64 pitch=3 reverb=.13 decay=.47s
sfx bedrock impact at=hit dur=46f gain_db=-4 pitch=-3 drive=.12 highpass_hz=31
sfx chime glass at=hit+1f dur=35f gain_db=-11 pan=.09,-.32 width=1.38 pitch=4 highpass_hz=1100 reverb=.16 decay=.58s

// Slingshot, grit and a short room tone.
sfx throw whoosh at=hit+2f dur=24f gain_db=-10,-5,-8 pan=.04,-.63,-.96 width=.82 pitch=-2
sfx arc_air whoosh at=hit+4f dur=23f gain_db=-21,-12,-13 pan=.32,-.23,-.97 width=.66 pitch=13 highpass_hz=1250 echo=.12 echo_ms=113 feedback=.12
sfx report thunder at=hit+4f dur=87f gain_db=-10 pan=-.09,-.25 width=1.12 pitch=-3 highpass_hz=36 lowpass_hz=1700
sfx stones debris at=hit+9f dur=82f gain_db=-16,-10,-12 pan=-.17,.1,-.22 width=1.44 pitch=-3 reverb=.12 decay=.26s
sfx skitter glass at=hit+25f dur=59f gain_db=-23,-20,-17 pan=-.38,-.29,.46 width=1.43 pitch=-7 highpass_hz=1500 reverb=.19 decay=.41s
sfx hiss wind at=hit+10f dur=92f gain_db=-15,-17,-22,-31 pan=-.69,-.28,-.09 width=1.5 lowpass_hz=4200 fade_in=130ms fade_out=350ms
