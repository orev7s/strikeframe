"""Lantern · 48 frames at 24 Hz. Usage: shot.py -- OUT [frame ...]"""
import sys
from pathlib import Path
from math import sin, cos, exp, radians, pi, sqrt
import bpy
from mathutils import Vector, Matrix

root = Path(__file__).resolve().parent
args = sys.argv[sys.argv.index('--') + 1:]
out = Path(args[0]).resolve()
out.mkdir(parents=True, exist_ok=True)
frames = list(map(int, args[1:])) or range(48)
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.frame_start, scene.frame_end = 0, 47
r = scene.render
r.resolution_x, r.resolution_y, r.resolution_percentage = 720, 480, 100
r.fps = 24
r.engine = 'CYCLES'
r.threads_mode, r.threads = 'FIXED', 4
r.film_transparent = True
r.use_motion_blur = False
r.compositor_device = 'CPU'
r.compositor_precision = 'FULL'
r.image_settings.file_format = 'PNG'
r.image_settings.color_mode, r.image_settings.color_depth = 'RGB', '8'
r.dither_intensity = 0
scene.view_settings.view_transform = 'Standard'
scene.view_settings.look = 'None'
cy = scene.cycles
cy.device = 'CPU'
cy.use_denoising = cy.use_animated_seed = False
cy.use_adaptive_sampling = True
cy.adaptive_min_samples, cy.adaptive_threshold = 12, .020
cy.samples, cy.seed = 512, 43
cy.filter_width = 1.28
cy.max_bounces, cy.transparent_max_bounces = 0, 20

def obj(name, data):
    ob = bpy.data.objects.new(name, data)
    scene.collection.objects.link(ob)
    return ob

eye = Vector((-10.23141164, -11.91633781, 12.25130411))
right = Vector((.76153831, -.64811990, 0))
up = Vector((.35299140, .41476349, .83867057))
back = Vector((-.54355909, -.63867976, .54463904))
vertical = Vector((0, 0, 1))
origin = Vector((-.56, .48, 0))
cam = obj('Front', bpy.data.cameras.new('Front'))
cam.data.sensor_fit = 'HORIZONTAL'
cam.data.sensor_width, cam.data.lens = 36, 51.683368
cam.data.shift_x, cam.data.shift_y = -.048245614, -.009649123
cam.matrix_world = Matrix((right, up, back)).transposed().to_4x4()
cam.location = eye
scene.camera = cam

# Composite only after native geometry, keeping the backplate out of the lighting.
tree = bpy.data.node_groups.new('Lantern | plate and halation', 'CompositorNodeTree')
scene.compositing_node_group = tree
tree.interface.new_socket(name='Image', in_out='OUTPUT', socket_type='NodeSocketColor')
plate = tree.nodes.new('CompositorNodeImage')
plate.image = bpy.data.images.load(str(root.parent / 'plate.png'))
layers = tree.nodes.new('CompositorNodeRLayers')
over = tree.nodes.new('CompositorNodeAlphaOver')
tree.links.new(plate.outputs['Image'], over.inputs['Background'])
tree.links.new(layers.outputs['Image'], over.inputs['Foreground'])
glow = tree.nodes.new('CompositorNodeGlare')
for pin, val in [('Type','Fog Glow'), ('Quality','High'), ('Threshold',.46),
                 ('Smoothness',.2), ('Strength',.28), ('Size',.19)]:
    glow.inputs[pin].default_value = val
tree.links.new(over.outputs[0], glow.inputs['Image'])
tree.links.new(glow.outputs['Image'], tree.nodes.new('NodeGroupOutput').inputs['Image'])

# The jewel has a neutral, satin-polished finish. All chromatic keys are lights.
bpy.ops.import_scene.gltf(filepath=str(root.parent / 'jewel.glb'))
gem = next(o for o in bpy.context.selected_objects if o.type == 'MESH')
for face in gem.data.polygons:
    face.use_smooth = False
stone = bpy.data.materials.new('Pearl quartz')
bs = stone.node_tree.nodes['Principled BSDF']
bs.inputs['Base Color'].default_value = (.67,.67,.67,1)
bs.inputs['Roughness'].default_value = .415
bs.inputs['Metallic'].default_value = .043
bs.inputs['Emission Color'].default_value = (1,1,1,1)
gem.data.materials.clear()
gem.data.materials.append(stone)

def sun(name, color, direction):
    lamp = obj(name, bpy.data.lights.new(name, 'SUN'))
    lamp.data.color = color
    lamp.data.angle = 0
    lamp.rotation_euler = direction.to_track_quat('Z','Y').to_euler()
    return lamp

copper = sun('Copper kicker', (1,.34,.085), right + .32*back + .29*vertical)
jade = sun('Lagoon key', (.074,1,.86), -right + .36*back + .76*vertical)
sky = sun('Porcelain fill', (.77,.86,1), vertical + .34*back)
rim = sun('Edge', (.45,.77,1), -.68*back + .82*right + .36*vertical)
bounce = sun('Low fill', (.12,.57,.98), back - .66*vertical - .28*right)
# Reflect the viewing ray at the upper facet as it reaches the crown.
crest = Matrix.Rotation(radians(53), 3, 'Z') @ gem.data.polygons[76].normal
glint_dir = (origin + vertical*3.34 - eye).normalized().reflect(crest)
catch = sun('Cut glint', (1,.95,.76), glint_dir)

# Mesh colors carry linear radiance and coverage separately. This lets a
# filament add light at its edge while its opaque center hides the far side.
ink = bpy.data.materials.new('Lantern | luminous silk')
ink.cycles.emission_sampling = 'NONE'
nt = ink.node_tree
nt.nodes.clear()
a = nt.nodes.new('ShaderNodeAttribute')
a.attribute_name = 'Silk'
em = nt.nodes.new('ShaderNodeEmission')
nt.links.new(a.outputs['Color'], em.inputs[0])
inv = nt.nodes.new('ShaderNodeMath')
inv.operation = 'SUBTRACT'
inv.inputs[0].default_value = 1
nt.links.new(a.outputs['Alpha'], inv.inputs[1])
tr = nt.nodes.new('ShaderNodeBsdfTransparent')
nt.links.new(inv.outputs[0], tr.inputs[0])
add = nt.nodes.new('ShaderNodeAddShader')
nt.links.new(em.outputs[0], add.inputs[0])
nt.links.new(tr.outputs[0], add.inputs[1])
nt.links.new(add.outputs[0], nt.nodes.new('ShaderNodeOutputMaterial').inputs['Surface'])

def clamp(v):
    return max(0., min(1., v))

def ease(t, start, end):
    u = clamp((t-start)/(end-start))
    return u*u*(3-2*u)

def path(t, pts):
    """Monotone cubic Hermite easing between the supplied poses."""
    if t <= pts[0][0]:
        return pts[0][1]
    if t >= pts[-1][0]:
        return pts[-1][1]
    slopes = [(y1-y0)/(x1-x0) for (x0,y0),(x1,y1) in zip(pts,pts[1:])]
    tangents = [0.] + [2*a*b/(a+b) if a*b>0 else 0 for a,b in zip(slopes, slopes[1:])] + [0.]
    for i, ((x,y),(xx,yy)) in enumerate(zip(pts,pts[1:])):
        if t <= xx:
            u = (t-x)/(xx-x)
            return y+(yy-y)*u*u*(3-2*u)+(xx-x)*u*(1-u)*((1-u)*tangents[i]-u*tangents[i+1])

def shade(rgb, strength=1., alpha=0.):
    return (rgb[0]*strength, rgb[1]*strength, rgb[2]*strength, alpha)

class Silk:
    """Batch the tessellated strips, plumes and cut rays in one mesh."""
    def __init__(self):
        self.verts, self.faces, self.colors = [], [], []

    def vertex(self, p, c):
        self.verts.append(p)
        self.colors.extend(c)
        return len(self.verts)-1

    def ribbon(self, rows):
        prev = None
        for row in rows:
            cur = [self.vertex(p,c) for p,c in row]
            if prev:
                for j in range(len(cur)-1):
                    self.faces.append((prev[j],prev[j+1],cur[j+1],cur[j]))
            prev = cur

    def pool(self, center, u, v, color, power, opacity=0., falloff=5., count=40):
        if power <= 0 and opacity <= 0:
            return
        middle = self.vertex(center, shade(color,power,opacity))
        prev = None
        for k in range(1,16):
            f = k/15
            g = exp(-falloff*f*f)*(1-ease(f,.73,1.))
            ring = [self.vertex(center + (u*cos(2*pi*j/count)+v*sin(2*pi*j/count))*f,
                                shade(color,power*g,opacity*g)) for j in range(count)]
            for j in range(count):
                if prev:
                    self.faces.append((prev[j-1],ring[j-1],ring[j],prev[j]))
                else:
                    self.faces.append((middle,ring[j-1],ring[j]))
            prev = ring

    def ray(self, base, tip, cross, waist, hot, flank, opacity):
        p = base.lerp(tip,waist)
        b = self.vertex(base,hot)
        t = self.vertex(tip,shade(flank[:3],.74,opacity*.84))
        l = self.vertex(p+cross,flank)
        h = self.vertex(p,hot)
        r = self.vertex(p-cross, shade(flank[:3],.63,opacity))
        self.faces.extend([(b,h,l),(l,h,t),(b,r,h),(h,r,t)])

    def build(self):
        mesh = bpy.data.meshes.new('Silk')
        mesh.from_pydata(self.verts, [], self.faces)
        colors = mesh.color_attributes.new(name='Silk',type='FLOAT_COLOR',domain='POINT')
        colors.data.foreach_set('color', self.colors)
        mesh.materials.append(ink)
        mesh.update()
        fx = obj('Seal, spill and splinters', mesh)
        fx.visible_shadow = False
        return fx

aqua, pearl = (.019,.66,.54), (.62,1.28,1.08)
gold, ember = (1.38,.60,.13), (1.3,.24,.043)

def seal(s, f):
    radius = path(f, [(5,0),(6,.065),(9,.31),(12,.92),(15,1.35),(16,1.62),
                      (19,2.65),(23,3.18),(28,3.44),(32,3.56)])
    z = path(f, [(5,.033),(12,.08),(15,.094),(16,.16),(19,.85),(23,1.65),(28,1.97),(32,2.08)])
    center = origin+vertical*z
    strength = (.30+.70*ease(f,5,11))*(1-ease(f,23.5,32))
    width = min(1,radius*2.4)*(.74+.26*sqrt(strength))
    pulse = exp(-((f-16.4)/1.7)**2)
    for seg in range(8):
        def band(inner):
            for k in range(37):
                q = k/36
                theta = radians(seg*45+4+37*q)
                unit = Vector((cos(theta),-sin(theta),0))
                sheen = exp(-((q-((.115*f+.123*seg)%1.7-.34))/.115)**2)
                light = strength*(.89+.23*pulse+.99*sheen+.15*cos(4*q+f*.32+seg))
                c = center + unit*(radius*(.87 if inner else 1.))
                if inner:
                    c -= vertical*.007
                    w = width*(.012+.0035*sin(q*pi))
                    yield [(c-unit*w,shade(aqua,light*1.25,strength*.79)),
                           (c+unit*w,shade(pearl,light*.86,strength*.79))]
                else:
                    edge = shade(aqua,light*.95,strength*.95)
                    core = shade(pearl,light*1.20,strength)
                    dim = shade((.005,.30,.30),light,strength*.8)
                    halo = shade((.002,.57,.48),light*(.22+.12*sheen)*sin(q*pi)**.32)
                    clear = shade(aqua,0)
                    yield [(c+unit*(w*width),color) for w,color in
                           [(-.20,clear),(-.086,shade(halo,.27)),(-.056,halo),
                            (-.052,dim),(-.039,edge),(-.017,edge),(-.014,core),
                            (.014,core),(.018,edge),(.044,edge),(.052,dim),
                            (.056,halo),(.086,shade(halo,.27)),(.20,clear)]]
        s.ribbon(band(False))
        s.ribbon(band(True))
    # Soft light trapped under the rising seal.
    s.pool(origin+vertical*.009, Vector((1,0,0))*min(3.9,radius*2.42),
           Vector((0,1,0))*min(3.9,radius*2.42), (.009,.112,.091),
           strength*(.8+.34*pulse)*(1-.66*ease(z,.25,1.95)))
    if f < 16:
        s.pool(center+vertical*.03, right*.48, up*.41, (.09,1,.8),strength*.58)
        s.pool(center+vertical*.032, right*.125, up*.112, pearl,strength*2.4)

def impact(s, f):
    t = f-16
    strength = [1.,.64,.29,.09,.041,.014][t]
    center = origin + vertical*1.2
    # The heart starts in front of the stone, then passes behind it.
    center += (eye-center).normalized()*[.49,.10,-.41,-.60,-.68,-.71][t]
    factor = (eye-center).dot(back)/1033.667368
    axis = radians(10)
    a = right*cos(axis)+up*sin(axis)
    b = up*cos(axis)-right*sin(axis)
    s.pool(center-back*.018, a*2.28, b*1.76, (1,.115,.010), strength*.57)
    s.pool(center-back*.008, a*2.7, b*.32, (1,.152,.017), strength*.65)
    s.pool(center+back*.011, a*.68, b*.65, (1,.27,.045),strength*2.1)
    length = (1+.055*sin(t*1.5)-.032*t)
    for j,span in enumerate([123,50,85,46,121,53,83,49]):
        theta = j*pi/4
        along = a*cos(theta)+b*sin(theta)
        cross = b*cos(theta)-a*sin(theta)
        p = center + back*(.002*j)
        thick = (9.4 if j%2==0 else 6.7)*factor*(.6+.4*strength)
        tip = p+along*(span*factor*length)
        s.ray(p,tip,cross*thick,.115,shade((2.5,.57,.065),strength,strength),
              shade(ember,strength,strength),strength)
        p += back*.019
        s.ray(p,p+along*(span*.93*factor*length),cross*thick*.39,.12,
              shade((3.9,3.2,1.39),strength,strength),shade((1.63,.96,.29),strength,strength),strength)
    s.pool(center+back*.05, a*.35, b*.32, (1.,.92,.51), strength*4)
    s.pool(origin+vertical*.018, right*2.84, Vector((.648,.762,0))*2.22,
           (1.,.186,.038),strength*.265)

# Azimuth, throw distance, cut length, width, and initial downward drift.
fan = [(-10,1.066,23,2.6,9),(34,1.09,18,2.0,4),(65,1.01,19,2.3,5),
       (109,1.06,17,2.3,0),(140,1.07,21,2.5,4),(168,1.04,24,2.2,8),
       (201,1.071,20,2.45,0),(239,.937,16,2.0,3),(292,1.045,19,2.2,2),(321,.935,21,2.3,9)]

def splinters(s,f):
    t = f-16
    center = origin+vertical*1.80
    for i, (angle,radius,length,width,drop) in enumerate(fan):
        phase = t + .38*sin(i*3.4)
        fade = (1-ease(phase,22.8-16,14.65))
        if fade<=0:
            continue
        d = 1+.10*sin(i*2)
        def flight(u):
            k = radians(angle+1.5*sin(.32*u+i))
            q = (1-.445*exp(-.171*u)+.445*exp(-.171*7))*radius
            x = 181*cos(k)*q
            y = 120*sin(k)*q + .31*u*(7-u)*d - drop
            return right*x+up*y
        # The lower splinters cross in front as the seal overtakes them.
        reach = .63+.34*sin(i) + max(0,-sin(radians(angle)))*2.42*ease(phase,0,7)
        p = center + (eye-center).normalized()*reach
        scale = (eye-p).dot(back)/1033.667368
        pos = p + flight(phase)*scale
        tangent = (flight(phase+.02)-flight(phase-.02)).normalized()
        radial = flight(phase).normalized()
        tangent = radial.lerp(tangent,.17+.73*ease(phase,7.,14.)).normalized()
        cross = back.cross(tangent)
        extent = length*scale*(.50+.50*fade)*(1+.13*sin(phase*.83+i))
        half = width*scale*sqrt(fade)*(.89+.16*sin(i+.89*t))
        root = pos-tangent*extent
        s.ray(root,pos,cross*half,.75,shade((1.81,1.00,.30),fade,fade),
              shade(gold,fade,fade),fade)
        s.pool(pos-tangent*extent*.28+back*.005, tangent*extent*.88, cross*half*3.2,
               (1.,.43,.076),fade*.21,count=16)
        # Hairline wake curves with the ballistic trajectory.
        def wake():
            for k in range(12):
                u = k/11
                point = root + (flight(phase-1.8*u)-flight(phase))*scale
                side = cross*scale*.54*(1-.87*u)
                c = shade((1.,.30,.042),fade*.55*(1-u)**2)
                yield [(point-side,c),(point+side,c)]
        s.ribbon(wake())

def jewel(s, f):
    z = path(f,[(16,1.20),(19,1.85),(23,2.50),(24,2.53),
                (28,2.35),(34,1.85),(39,1.13),(43,.50)])
    size = path(f,[(16,.32),(19,.84),(23,1),(28,.96),(34,.78),(39,.40),(43,0)])
    yaw = path(f,[(15,-23),(16,-15),(19,12),(23,53),(28,97),(34,131),(39,150),(43,161)])
    gem.location = origin + vertical*z
    gem.rotation_euler.z = radians(yaw)
    gem.scale = (size,)*3
    energy = (1-.29*ease(f,28,34))*(1-.75*ease(f,35,43))
    blue = ease(f,18,23)
    copper.data.energy = (5.43-4.12*blue)*energy
    jade.data.energy = (1.16+2.76*blue)*energy
    sky.data.energy = 1.34*energy
    bounce.data.energy = 1.03*energy
    rim.data.energy = 1.55*energy
    catch.data.energy = 1.58*exp(-((f-23)/1.5)**2)
    bs.inputs['Alpha'].default_value = 1-ease(f, 38, 42.55)
    bs.inputs['Emission Strength'].default_value = .010*energy
    depth = 1.23+.23*z
    s.pool(origin-right*.155+vertical*.024, right*depth, Vector((.648,.762,0))*depth*.99,
           (0,0,0), 0, (.89-.118*z)*ease(size,.08,.65),falloff=5.8)
    s.pool(gem.location-back*.87, right*size*1.44, up*size*1.72,
           (.04,.66,.60),blue*energy*.081)

for f in frames:
    scene.frame_set(f)
    silk = Silk()
    gem.hide_render = not (16<=f<43)
    if 6<=f<32:
        seal(silk,f)
    if 16<=f<43:
        jewel(silk,f)
    if 16<=f<22:
        impact(silk,f)
    if 16<=f<31:
        splinters(silk,f)
    effect = silk.build() if silk.faces else None
    r.filepath = str(out / f'{f:05d}.png')
    bpy.ops.render.render(write_still=True)
    if effect:
        old = effect.data
        bpy.data.objects.remove(effect,do_unlink=True)
        bpy.data.meshes.remove(old)
