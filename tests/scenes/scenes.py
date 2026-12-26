"""Draws the clean films that the pretend tapes are made from.

    blender -b --factory-startup -P scenes.py -- birthday|garden|lounge OUTDIR [first last] [--still N] [--size W H]

Everything is built here from plain shapes: no outside models, pictures or textures.
The films are 50 pictures a second, 4:3, so a camcorder's 50 half-pictures can be cut out of them exactly.
"""
import bpy, bmesh, math, random, sys, os
from mathutils import Vector, noise, Euler, Matrix

args = sys.argv[sys.argv.index("--") + 1:]
WHICH, OUT = args[0], args[1]
nums = [a for a in args[2:] if a.lstrip("-").isdigit()]
W, H = 1440, 1080
if "--size" in args:
    i = args.index("--size")
    W, H = int(args[i + 1]), int(args[i + 2])
    nums = [a for a in args[2:i] if a.isdigit()]
STILL = int(args[args.index("--still") + 1]) if "--still" in args else None
FPS, LENGTH = 50, 400
rnd = random.Random({"birthday": 5, "garden": 9, "lounge": 14}[WHICH])

bpy.ops.wm.read_factory_settings(use_empty=True)
S = bpy.context.scene
COL = S.collection


# ---------------------------------------------------------------- materials
def mat(name, color=(0.8, 0.8, 0.8), rough=0.6, sss=0.0, emit=None, power=1.0, metal=0.0, build=None, bump=None):
    m = bpy.data.materials.get(name)
    if m:
        return m
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    nt = m.node_tree
    p = next(n for n in nt.nodes if n.type == "BSDF_PRINCIPLED")
    p.inputs["Base Color"].default_value = (*color, 1)
    p.inputs["Roughness"].default_value = rough
    p.inputs["Metallic"].default_value = metal
    if sss and "Subsurface Weight" in p.inputs:
        p.inputs["Subsurface Weight"].default_value = sss
        p.inputs["Subsurface Radius"].default_value = (0.012, 0.005, 0.003)
    if emit:
        p.inputs["Emission Color"].default_value = (*emit, 1)
        p.inputs["Emission Strength"].default_value = power
    if build:
        c = build(nt)
        nt.links.new(c, p.inputs["Base Color"])
    if bump:
        scale, strength, detail = bump
        t = nt.nodes.new("ShaderNodeTexNoise")
        t.inputs["Scale"].default_value = scale
        t.inputs["Detail"].default_value = detail
        co = nt.nodes.new("ShaderNodeTexCoord")
        nt.links.new(co.outputs["Object"], t.inputs["Vector"])
        b = nt.nodes.new("ShaderNodeBump")
        b.inputs["Strength"].default_value = strength
        b.inputs["Distance"].default_value = 0.01
        nt.links.new(t.outputs[0], b.inputs["Height"])
        nt.links.new(b.outputs[0], p.inputs["Normal"])
    return m


def coords(nt, scale=(1, 1, 1), kind="Object", rot=(0, 0, 0)):
    co = nt.nodes.new("ShaderNodeTexCoord")
    mp = nt.nodes.new("ShaderNodeMapping")
    mp.inputs["Scale"].default_value = scale
    mp.inputs["Rotation"].default_value = rot
    nt.links.new(co.outputs[kind], mp.inputs["Vector"])
    return mp.outputs[0]


def ramp(nt, fac, stops, mode="LINEAR"):
    r = nt.nodes.new("ShaderNodeValToRGB")
    r.color_ramp.interpolation = mode
    e = r.color_ramp.elements
    while len(e) < len(stops):
        e.new(0.5)
    for el, (pos, c) in zip(e, stops):
        el.position = pos
        el.color = (*c, 1)
    nt.links.new(fac, r.inputs[0])
    return r.outputs[0]


def mix(nt, a, b, f):
    m = nt.nodes.new("ShaderNodeMix")
    m.data_type = "RGBA"
    for v, s in ((f, m.inputs[0]), (a, m.inputs[6]), (b, m.inputs[7])):
        if hasattr(v, "node"):
            nt.links.new(v, s)
        else:
            s.default_value = v if not isinstance(v, tuple) else (*v, 1)
    return m.outputs[2]


def stripes(c1, c2, n, axis=2):
    def f(nt):
        s = [0.001, 0.001, 0.001]
        s[axis] = n * 0.314
        w = nt.nodes.new("ShaderNodeTexWave")
        w.wave_type = "BANDS"
        w.bands_direction = "XYZ"[axis]
        w.inputs["Scale"].default_value = 1
        w.inputs["Distortion"].default_value = 0
        nt.links.new(coords(nt, tuple(s)), w.inputs["Vector"])
        return ramp(nt, w.outputs[1], [(0.0, c1), (0.49, c1), (0.51, c2), (1.0, c2)])
    return f


def plaid(c1, c2, c3, n):
    def f(nt):
        out = None
        for ax, (a, b) in ((0, (c1, c2)), (2, (c1, c3))):
            s = [0.001, 0.001, 0.001]
            s[ax] = n * 0.314
            w = nt.nodes.new("ShaderNodeTexWave")
            w.wave_type = "BANDS"
            w.bands_direction = "XYZ"[ax]
            w.inputs["Scale"].default_value = 1
            nt.links.new(coords(nt, tuple(s)), w.inputs["Vector"])
            c = ramp(nt, w.outputs[1], [(0, a), (0.55, a), (0.62, b), (0.9, b), (0.94, (0.9, 0.85, 0.6))])
            out = c if out is None else mix(nt, out, c, 0.5)
        return out
    return f


def spots(c1, c2, n):
    def f(nt):
        v = nt.nodes.new("ShaderNodeTexVoronoi")
        v.inputs["Scale"].default_value = n
        v.inputs["Randomness"].default_value = 0.0
        nt.links.new(coords(nt), v.inputs["Vector"])
        return ramp(nt, v.outputs[0], [(0.0, c2), (0.27, c2), (0.31, c1), (1, c1)])
    return f


def mottled(c1, c2, n, detail=6, stretch=(1, 1, 1)):
    def f(nt):
        t = nt.nodes.new("ShaderNodeTexNoise")
        t.inputs["Scale"].default_value = n
        t.inputs["Detail"].default_value = detail
        nt.links.new(coords(nt, stretch), t.inputs["Vector"])
        return ramp(nt, t.outputs[0], [(0.32, c1), (0.68, c2)])
    return f


def bricks(nt):
    b = nt.nodes.new("ShaderNodeTexBrick")
    b.inputs["Color1"].default_value = (0.38, 0.13, 0.08, 1)
    b.inputs["Color2"].default_value = (0.26, 0.085, 0.06, 1)
    b.inputs["Mortar"].default_value = (0.55, 0.51, 0.46, 1)
    b.inputs["Scale"].default_value = 4.4
    b.inputs["Mortar Size"].default_value = 0.018
    nt.links.new(coords(nt, rot=(math.pi / 2, 0, 0)), b.inputs["Vector"])
    t = nt.nodes.new("ShaderNodeTexNoise")
    t.inputs["Scale"].default_value = 30
    t.inputs["Detail"].default_value = 8
    return mix(nt, b.outputs[0], ramp(nt, t.outputs[0], [(0.3, (0.2, 0.09, 0.06)), (0.7, (0.6, 0.35, 0.25))]), 0.25)


def wallpaper(base, line, flower):
    def f(nt):
        a = stripes(base, line, 38, 0)(nt)
        v = nt.nodes.new("ShaderNodeTexVoronoi")
        v.inputs["Scale"].default_value = 9
        v.inputs["Randomness"].default_value = 0.0
        nt.links.new(coords(nt, (1, 0.001, 1), rot=(0, 0.6, 0)), v.inputs["Vector"])
        k = ramp(nt, v.outputs[0], [(0, (1, 1, 1)), (0.16, (1, 1, 1)), (0.19, (0, 0, 0)), (1, (0, 0, 0))])
        return mix(nt, a, flower, k)
    return f


def knit(c1, c2, c3):
    def f(nt):
        ch = nt.nodes.new("ShaderNodeTexChecker")
        ch.inputs["Scale"].default_value = 42
        nt.links.new(coords(nt), ch.inputs["Vector"])
        ch.inputs["Color1"].default_value = (*c2, 1)
        ch.inputs["Color2"].default_value = (*c1, 1)
        w = stripes((0, 0, 0), (1, 1, 1), 15, 2)(nt)
        return mix(nt, c1, mix(nt, ch.outputs[0], c3, 0.25), w)
    return f


# ---------------------------------------------------------------- shapes
def add(name, me, m=None, parent=None, loc=(0, 0, 0), rot=(0, 0, 0), scale=(1, 1, 1), smooth=True):
    o = bpy.data.objects.new(name, me)
    COL.objects.link(o)
    if m:
        me.materials.clear()
        me.materials.append(m)
    o.location, o.rotation_euler, o.scale = loc, rot, scale
    if parent:
        o.parent = parent
    if smooth:
        for p in me.polygons:
            p.use_smooth = True
    return o


def mesh(name, fn):
    me = bpy.data.meshes.new(name)
    b = bmesh.new()
    fn(b)
    b.to_mesh(me)
    b.free()
    return me


def ball(name, m, parent=None, loc=(0, 0, 0), scale=(1, 1, 1), rot=(0, 0, 0), seg=32):
    return add(name, mesh(name, lambda b: bmesh.ops.create_uvsphere(b, u_segments=seg, v_segments=seg // 2, radius=1)), m, parent, loc, rot, scale)


def box(name, m, parent=None, loc=(0, 0, 0), size=(1, 1, 1), rot=(0, 0, 0), bevel=0.0):
    def f(b):
        bmesh.ops.create_cube(b, size=1)
        bmesh.ops.scale(b, vec=size, verts=b.verts)
        if bevel:
            bmesh.ops.bevel(b, geom=b.edges[:], offset=bevel, segments=3, profile=0.6, affect="EDGES")
    return add(name, mesh(name, f), m, parent, loc, rot, smooth=bool(bevel))


def limb(name, m, parent, length, r1, r2, loc=(0, 0, 0), rot=(0, 0, 0)):
    """A soft tapering limb hanging down from its joint."""
    def f(b):
        rings, seg = 14, 20
        vs = []
        for i in range(rings + 1):
            t = i / rings
            r = (r1 + (r2 - r1) * t) * (1 + 0.10 * math.sin(math.pi * t))
            z = -length * t
            if i == 0:
                r *= 0.55
                z += r1 * 0.45
            if i == rings:
                r *= 0.55
                z -= r2 * 0.45
            vs.append([b.verts.new((r * math.cos(a), r * math.sin(a), z)) for a in (2 * math.pi * k / seg for k in range(seg))])
        for i in range(rings):
            for k in range(seg):
                b.faces.new((vs[i][k], vs[i][(k + 1) % seg], vs[i + 1][(k + 1) % seg], vs[i + 1][k]))
        b.faces.new(list(reversed(vs[0])))
        b.faces.new(vs[-1])
        bmesh.ops.recalc_face_normals(b, faces=b.faces)
    return add(name, mesh(name, f), m, parent, loc, rot)


def empty(name, parent=None, loc=(0, 0, 0), rot=(0, 0, 0)):
    o = bpy.data.objects.new(name, None)
    COL.objects.link(o)
    o.location, o.rotation_euler = loc, rot
    if parent:
        o.parent = parent
    return o


HEAD = {}


def head_mesh(seed, child):
    """A soft face: several rounded shapes melted into one."""
    key = (seed, child)
    if key in HEAD:
        return HEAD[key].copy()
    r = random.Random(seed)
    parts = [((0, 0.0, 0.035), (0.082, 0.098, 0.098)), ((0, -0.022, -0.035), (0.062 + (0.006 if child else 0), 0.070, 0.078)),
             ((0, -0.070, -0.088), (0.026, 0.024, 0.020)), ((0.034, -0.062, -0.030), (0.026, 0.024, 0.026)), ((-0.034, -0.062, -0.030), (0.026, 0.024, 0.026)),
             ((0, -0.093, -0.004), (0.010, 0.016, 0.030)), ((0, -0.106, -0.022), (0.0135 + r.uniform(0, 0.004), 0.013, 0.011)),
             ((0.011, -0.098, -0.025), (0.0095, 0.010, 0.008)), ((-0.011, -0.098, -0.025), (0.0095, 0.010, 0.008)),
             ((0, -0.083, 0.036), (0.055, 0.016, 0.012)), ((0.084, 0.008, -0.002), (0.010, 0.020, 0.030)), ((-0.084, 0.008, -0.002), (0.010, 0.020, 0.030)),
             ((0, 0.01, -0.13), (0.042, 0.044, 0.075))]

    def f(b):
        for loc, sc in parts:
            m = Matrix.Translation(loc) @ Matrix.Diagonal((*sc, 1))
            bmesh.ops.create_uvsphere(b, u_segments=28, v_segments=18, radius=1, matrix=m)
    me = mesh("headraw", f)
    o = add("tmp", me)
    rm = o.modifiers.new("r", "REMESH")
    rm.mode = "VOXEL"
    rm.voxel_size = 0.0042
    sm = o.modifiers.new("s", "SMOOTH")
    sm.factor, sm.iterations = 0.6, 6
    dg = bpy.context.evaluated_depsgraph_get()
    done = bpy.data.meshes.new_from_object(o.evaluated_get(dg))
    bpy.data.objects.remove(o)
    HEAD[key] = done
    return done.copy()


def hair_mesh(style, seed):
    """Hair as thousands of thin strands lying over the skull, so there is real fine detail to keep or lose."""
    r = random.Random(seed)

    def f(b):
        n = {"short": 5200, "long": 7600, "bun": 5600, "grey": 5200}[style]
        for _ in range(n):
            u, v = r.uniform(-math.pi, math.pi), r.uniform(-0.25, 1.0)
            el = math.asin(max(-1, min(1, v)))
            d = Vector((math.cos(el) * math.sin(u), math.cos(el) * math.cos(u), math.sin(el)))
            if d.y < -0.42 and d.z < 0.50 + 0.12 * math.sin(3 * u):
                continue
            root = Vector((d.x * 0.085, d.y * 0.101, d.z * 0.102 + 0.036))
            fall = {"short": 0.052, "long": 0.20, "bun": 0.05, "grey": 0.05}[style] * r.uniform(0.7, 1.15)
            side = Vector((d.x, d.y * 0.6, 0))
            p, w = root + d * 0.004, 0.0011 * r.uniform(0.7, 1.5)
            steps = 5 if style == "long" else 4
            t = (d.cross(Vector((0, 0, 1)))).normalized() * w
            last = None
            for i in range(steps + 1):
                k = i / steps
                q = p + side * (0.045 * k * (1 - 0.35 * k)) + Vector((0, 0, -fall * k * k)) + d * 0.012 * math.sin(math.pi * k)
                q += Vector((r.gauss(0, 1), r.gauss(0, 1), r.gauss(0, 1))) * 0.0016 * k
                a, c = b.verts.new(q - t * (1 - 0.7 * k)), b.verts.new(q + t * (1 - 0.7 * k))
                if last:
                    b.faces.new((last[0], last[1], c, a))
                last = (a, c)
        if style == "bun":
            bmesh.ops.create_uvsphere(b, u_segments=24, v_segments=16, radius=0.042, matrix=Matrix.Translation((0, 0.10, 0.085)))
        bmesh.ops.create_uvsphere(b, u_segments=32, v_segments=20, radius=1, matrix=Matrix.Translation((0, 0.012, 0.042)) @ Matrix.Diagonal((0.084, 0.095, 0.099, 1)))
    return mesh("hair", f)


def person(name, at, facing, shirt, trousers, hair, hair_color, skin, seed, height=1.0, seated=False, child=False, hat=None, glasses=False):
    """Returns the joints by name, so each film can move them."""
    j = {}
    root = j["root"] = empty(name, None, at, (0, 0, facing))
    root.scale = (height,) * 3
    sk = mat("skin%d" % seed, skin, 0.55, 0.25, build=mottled(tuple(c * 0.93 for c in skin), tuple(min(1, c * 1.06) for c in skin), 55, 8), bump=(420, 0.10, 6))
    hr = mat("hair" + name, hair_color, 0.42, build=mottled(tuple(c * 0.6 for c in hair_color), tuple(min(1, c * 1.5) for c in hair_color), 90, 3))
    hip = 0.50 if seated else 0.92
    j["hips"] = hips = empty(name + "hips", root, (0, 0, hip))
    # Body
    def torso(b):
        rings, seg = 22, 40
        prof = [(0, .135, .10), (.12, .15, .108), (.3, .165, .112), (.42, .175, .11), (.5, .165, .095), (.55, .11, .075), (.60, .055, .052)]
        vs = []
        for i in range(rings + 1):
            z = 0.60 * i / rings
            for a, c in zip(prof, prof[1:]):
                if a[0] <= z <= c[0] + 1e-6:
                    t = (z - a[0]) / (c[0] - a[0])
                    t = t * t * (3 - 2 * t)
                    rx, ry = a[1] + (c[1] - a[1]) * t, a[2] + (c[2] - a[2]) * t
                    break
            ring = []
            for k in range(seg):
                an = 2 * math.pi * k / seg
                n = 1 + 0.028 * noise.noise(Vector((math.cos(an) * 2, math.sin(an) * 2, z * 9 + seed)))
                ring.append(b.verts.new((rx * n * math.copysign(abs(math.cos(an)) ** 0.85, math.cos(an)), ry * n * math.copysign(abs(math.sin(an)) ** 0.85, math.sin(an)), z)))
            vs.append(ring)
        for i in range(rings):
            for k in range(seg):
                b.faces.new((vs[i][k], vs[i][(k + 1) % seg], vs[i + 1][(k + 1) % seg], vs[i + 1][k]))
        b.faces.new(list(reversed(vs[0])))
        b.faces.new(vs[-1])
        bmesh.ops.recalc_face_normals(b, faces=b.faces)
    j["body"] = body = empty(name + "body", hips)
    add(name + "torso", mesh("torso", torso), shirt, body)
    # Head
    j["neck"] = neck = empty(name + "neck", body, (0, 0, 0.62))
    add(name + "head", head_mesh(seed, child), sk, neck, (0, -0.012, 0.135))
    h = empty(name + "headc", neck, (0, -0.012, 0.135))
    white, iris, black = mat("eyewhite", (0.86, 0.85, 0.82), 0.15), mat("iris%d" % (seed % 3), [(0.10, 0.20, 0.32), (0.13, 0.07, 0.03), (0.10, 0.18, 0.08)][seed % 3], 0.2), mat("black", (0.004, 0.004, 0.004), 0.15)
    lip = mat("lip%d" % seed, (skin[0] * 0.80, skin[1] * 0.48, skin[2] * 0.48), 0.4, 0.15)
    for s in (-1, 1):
        e = (s * 0.0315, -0.0755, 0.0135)
        ball(name + "eye", white, h, e, (0.0145, 0.0125, 0.0100), seg=24)
        ball(name + "iris", iris, h, (e[0], e[1] - 0.0100, e[2]), (0.0062, 0.0036, 0.0064), seg=20)
        ball(name + "pupil", black, h, (e[0], e[1] - 0.0125, e[2]), (0.0030, 0.0018, 0.0031), seg=16)
        ball(name + "lid", sk, h, (e[0], e[1] + 0.0008, e[2] + 0.0062), (0.0165, 0.0135, 0.0066), seg=24)
        ball(name + "lid2", sk, h, (e[0], e[1] + 0.0012, e[2] - 0.0085), (0.0155, 0.0125, 0.0045), seg=24)
        ball(name + "brow", hr, h, (s * 0.033, -0.0905, 0.0400), (0.0175, 0.0040, 0.0036), (0, s * 0.18, s * -0.25), seg=16)
        if glasses:
            g = mat("specs", (0.02, 0.02, 0.025), 0.3)
            bpy.ops.mesh.primitive_torus_add(major_radius=0.0215, minor_radius=0.0016, major_segments=40, minor_segments=8)
            t = bpy.context.object
            t.data.materials.append(g)
            t.parent, t.location, t.rotation_euler = h, (e[0], e[1] - 0.026, e[2] + 0.001), (math.pi / 2, 0, 0)
            limb(name + "arm of glasses", g, h, 0.095, 0.0014, 0.0014, (s * 0.054, -0.100, 0.016), (-math.pi / 2, 0, 0.16 * s))
    ball(name + "lip1", lip, h, (0, -0.0905, -0.0505), (0.0195, 0.0070, 0.0036), seg=24)
    ball(name + "lip2", lip, h, (0, -0.0890, -0.0585), (0.0165, 0.0075, 0.0046), seg=24)
    ball(name + "mouth", mat("mouthline", (0.12, 0.02, 0.02), 0.6), h, (0, -0.0945, -0.0545), (0.0170, 0.0040, 0.0011), seg=20)
    add(name + "hair", hair_mesh(hair, seed), hr, h)
    if hat:
        def cone(b):
            bmesh.ops.create_cone(b, segments=36, radius1=0.062, radius2=0.002, depth=0.17, cap_ends=False)
        add(name + "hat", mesh("hat", cone), hat, h, (0, 0.012, 0.215), (0.06, 0, 0))
        ball(name + "pom", mat("pom", (0.9, 0.9, 0.85), 0.9), h, (0, 0.005, 0.302), (0.013,) * 3, seg=12)
    # Arms and legs
    for s, side in ((-1, "l"), (1, "r")):
        j["shoulder" + side] = sh = empty(name + "sh" + side, body, (s * 0.172, 0, 0.475), (0, -s * 0.16, 0))
        limb(name + "uparm", shirt, sh, 0.25, 0.058, 0.044)
        j["elbow" + side] = el = empty(name + "el" + side, sh, (0, 0, -0.25))
        limb(name + "forearm", shirt if seed % 2 else sk, el, 0.215, 0.043, 0.030)
        ha = empty(name + "hand" + side, el, (0, 0, -0.225))
        ball(name + "palm", sk, ha, (0, 0, -0.035), (0.034, 0.017, 0.044), seg=20)
        for k in range(4):
            limb(name + "finger", sk, ha, 0.058 - abs(k - 1.4) * 0.006, 0.0082, 0.0062, ((k - 1.5) * 0.0165, 0, -0.070), (0.22, (k - 1.5) * 0.10, 0))
        limb(name + "thumb", sk, ha, 0.046, 0.0095, 0.0070, (-s * 0.030, -0.006, -0.026), (0.25, s * 0.65, 0))
        j["hip" + side] = hp = empty(name + "hp" + side, hips, (s * 0.085, 0, 0.02), (-1.5 if seated else 0, 0, 0))
        limb(name + "thigh", trousers, hp, 0.42, 0.083, 0.058)
        j["knee" + side] = kn = empty(name + "kn" + side, hp, (0, 0, -0.42), (1.5 if seated else 0, 0, 0))
        limb(name + "shin", trousers, kn, 0.40, 0.056, 0.040)
        ball(name + "shoe", mat("shoe%d" % (seed % 4), [(0.02, 0.02, 0.02), (0.75, 0.75, 0.72), (0.18, 0.08, 0.03), (0.35, 0.03, 0.03)][seed % 4], 0.35), kn, (0, -0.045, -0.445), (0.045, 0.115, 0.042), seg=24)
    return j


# ---------------------------------------------------------------- movement
def key(o, path, frame, value, index=-1):
    setattr(o, path, value) if index < 0 else getattr(o, path).__setitem__(index, value)
    o.keyframe_insert(path, frame=frame, index=index)


def sway(o, path, index, base, amount, seconds, phase=0.0, step=4, wob=0.35):
    """Gentle living movement, never exactly repeating."""
    for f in range(-10, LENGTH + 12, step):
        t = f / FPS
        v = base + amount * (math.sin(2 * math.pi * t / seconds + phase) + wob * noise.noise(Vector((t * 1.3, phase * 7.1, 3.3))) * 2)
        key(o, path, f, v, index)


def handheld(cam, target, path, size, seed):
    """A camera held by a person: `path(t)` gives where it stands and `target(t)` where it looks."""
    cam.rotation_mode = "QUATERNION"
    last = None
    for f in range(-4, LENGTH + 6):
        t = f / FPS
        n = [noise.noise(Vector((t * 1.1, seed + k, 0.5))) + 0.45 * noise.noise(Vector((t * 4.2, seed + k, 7.5))) + 0.14 * noise.noise(Vector((t * 11.0, seed + k, 2.5))) for k in range(6)]
        p = Vector(path(t)) + Vector(n[:3]) * size * 0.35
        q = (Vector(target(t)) + Vector(n[3:]) * size - p).to_track_quat("-Z", "Y")
        if last and last.dot(q) < 0:
            q.negate()
        last = q.copy()
        key(cam, "location", f, p)
        key(cam, "rotation_quaternion", f, q)


def camera(lens):
    c = bpy.data.cameras.new("cam")
    c.lens = lens
    o = bpy.data.objects.new("cam", c)
    COL.objects.link(o)
    S.camera = o
    return o


def light(kind, at, power, color=(1, 1, 1), size=0.3, rot=(0, 0, 0), parent=None):
    l = bpy.data.lights.new("l", kind)
    l.energy, l.color = power, color
    if kind == "SUN":
        l.angle = 0.01
    elif kind == "AREA":
        l.size = size
    else:
        l.shadow_soft_size = size
    o = bpy.data.objects.new("l", l)
    COL.objects.link(o)
    o.location, o.rotation_euler = at, rot
    if parent:
        o.parent = parent
    return o


def world(color, power):
    w = bpy.data.worlds.new("w")
    S.world = w
    w.use_nodes = True
    b = next(n for n in w.node_tree.nodes if n.type == "BACKGROUND")
    b.inputs[0].default_value = (*color, 1)
    b.inputs[1].default_value = power
    return w


WOOD = mat("wood", (0.24, 0.12, 0.055), 0.4, build=mottled((0.13, 0.055, 0.022), (0.33, 0.17, 0.08), 7, 9, (1, 9, 9)))
SKINS = [(0.62, 0.38, 0.27), (0.70, 0.46, 0.35), (0.42, 0.23, 0.14), (0.66, 0.42, 0.31), (0.30, 0.155, 0.09)]


def room(paper, floor_color=((0.28, 0.17, 0.10), (0.42, 0.27, 0.17))):
    box("floor", mat("floor", build=mottled(*floor_color, 60, 10), rough=0.8, bump=(200, 0.5, 8)), None, (0, 0, -0.05), (9, 9, 0.1))
    box("back wall", mat("paper", rough=0.8, build=paper), None, (0, 2.6, 1.9), (9, 0.1, 4.0))
    box("side wall", mat("paper2", (0.42, 0.36, 0.28), 0.85), None, (-3.6, 0, 1.9), (0.1, 9, 4.0))
    box("skirting", mat("skirting", (0.75, 0.72, 0.66), 0.4), None, (0, 2.54, 0.07), (9, 0.03, 0.14))
    box("rail", mat("skirting"), None, (0, 2.54, 2.35), (9, 0.03, 0.06))


def picture(at, size, seed):
    r = random.Random(seed)
    box("frame", WOOD, None, at, (size[0] + 0.07, 0.03, size[1] + 0.07), bevel=0.008)
    c = [tuple(r.uniform(0.05, 0.8) for _ in range(3)) for _ in range(2)]
    box("print", mat("print%d" % seed, build=mottled(c[0], c[1], 6 + r.random() * 6, 5), rough=0.3), None, (at[0], at[1] - 0.012, at[2]), (size[0], 0.02, size[1]))


def date_stamp(cam, text):
    """The camcorder's own date, burnt into the picture."""
    c = bpy.data.curves.new("date", "FONT")
    c.body = text
    c.size = 0.052
    c.space_character = 1.12
    o = bpy.data.objects.new("date", c)
    COL.objects.link(o)
    c.materials.append(mat("stamp", (1, 1, 1), emit=(1, 1, 1), power=1.4))
    o.parent = cam
    return o


# ---------------------------------------------------------------- the three films
def birthday():
    world((0.02, 0.022, 0.03), 0.5)
    room(wallpaper((0.36, 0.30, 0.20), (0.30, 0.24, 0.15), (0.46, 0.16, 0.12)))
    picture((-1.35, 2.52, 1.72), (0.5, 0.38), 1)
    picture((1.55, 2.52, 1.65), (0.36, 0.5), 2)
    table = box("table", WOOD, None, (0, 0.35, 0.72), (2.1, 1.05, 0.05), bevel=0.012)
    box("cloth", mat("cloth", rough=0.85, build=plaid((0.75, 0.73, 0.68), (0.55, 0.06, 0.06), (0.60, 0.10, 0.08), 11)), None, (0, 0.35, 0.752), (1.9, 0.92, 0.012), bevel=0.005)
    # Cake
    def cyl(r, h):
        return mesh("cyl", lambda b: bmesh.ops.create_cone(b, segments=72, radius1=r, radius2=r, depth=h, cap_ends=True))
    icing = mat("icing", (0.86, 0.72, 0.70), 0.45, 0.3, bump=(38, 0.4, 3))
    add("cake", cyl(0.185, 0.115), icing, None, (0, 0.30, 0.822))
    add("plate", cyl(0.25, 0.012), mat("china", (0.82, 0.82, 0.80), 0.15), None, (0, 0.30, 0.764))
    for k in range(30):
        a = 2 * math.pi * k / 30
        ball("cream", mat("cream", (0.92, 0.88, 0.80), 0.4, 0.3), None, (0.175 * math.cos(a), 0.30 + 0.175 * math.sin(a), 0.886), (0.020, 0.020, 0.017), seg=16)
    flame = mat("flame", (1, 0.6, 0.2), emit=(1.0, 0.50, 0.13), power=26)
    core = mat("core", (1, 0.9, 0.6), emit=(1.0, 0.80, 0.45), power=60)
    for k in range(9):
        a = 2 * math.pi * k / 9 + 0.2
        x, y = 0.115 * math.cos(a), 0.30 + 0.115 * math.sin(a)
        add("candle", cyl(0.0062, 0.085), mat("candle%d" % (k % 3), rough=0.4, build=stripes([(0.75, 0.10, 0.10), (0.1, 0.25, 0.7), (0.1, 0.5, 0.2)][k % 3], (0.9, 0.9, 0.88), 90, 2)), None, (x, y, 0.918))
        e = empty("wick", None, (x, y, 0.968))
        ball("flame", flame, e, (0, 0, 0.012), (0.0068, 0.0068, 0.019), seg=16)
        ball("core", core, e, (0, 0, 0.008), (0.0036, 0.0036, 0.009), seg=12)
        l = light("POINT", (0, 0, 0.03), 5.0, (1.0, 0.55, 0.22), 0.02, parent=e)
        for f in range(-4, LENGTH + 6, 2):
            t = f / FPS
            n = noise.noise(Vector((t * 7, k * 3.7, 1))) + 0.6 * noise.noise(Vector((t * 17, k * 3.7, 9)))
            key(e, "scale", f, (1 - 0.12 * n, 1 - 0.12 * n, 1 + 0.45 * n))
            key(e, "rotation_euler", f, (0.35 * noise.noise(Vector((t * 5, k, 4))), 0.35 * noise.noise(Vector((t * 5, k, 8))), 0))
            key(l.data, "energy", f, 5.0 * (1 + 0.35 * n))
    # Family
    hats = [mat("hat%d" % i, rough=0.35, build=stripes(a, b, 28, 2)) for i, (a, b) in enumerate([((0.75, 0.08, 0.1), (0.9, 0.8, 0.2)), ((0.08, 0.2, 0.65), (0.85, 0.85, 0.85)), ((0.05, 0.45, 0.2), (0.9, 0.75, 0.1))])]
    jeans = mat("jeans", (0.05, 0.08, 0.18), 0.8, bump=(300, 0.3, 4))
    kid = person("kid", (0, 1.12, 0.10), 0, mat("s1", rough=0.8, build=stripes((0.75, 0.72, 0.65), (0.62, 0.07, 0.06), 24)), jeans, "short", (0.20, 0.10, 0.04), SKINS[1], 11, 0.86, True, True, hats[0])
    mum = person("mum", (-0.72, 1.02, 0.12), 0.45, mat("s2", rough=0.85, build=spots((0.07, 0.22, 0.24), (0.75, 0.72, 0.6), 24)), jeans, "long", (0.09, 0.045, 0.02), SKINS[0], 22, 0.98, True)
    dad = person("dad", (0.76, 1.10, 0.12), -0.42, mat("s3", rough=0.85, build=plaid((0.09, 0.16, 0.10), (0.35, 0.06, 0.05), (0.05, 0.08, 0.20), 16)), jeans, "short", (0.06, 0.04, 0.03), SKINS[3], 33, 1.05, True, glasses=True)
    girl = person("girl", (-1.18, 0.30, 0.10), 1.25, mat("s4", rough=0.85, build=knit((0.60, 0.15, 0.30), (0.85, 0.8, 0.8), (0.9, 0.7, 0.2))), jeans, "bun", (0.36, 0.20, 0.07), SKINS[1], 44, 0.84, True, True, hats[1])
    gran = person("gran", (1.22, 0.36, 0.10), -1.2, mat("s5", rough=0.9, build=knit((0.26, 0.20, 0.42), (0.7, 0.68, 0.72), (0.5, 0.45, 0.6))), jeans, "grey", (0.55, 0.54, 0.52), SKINS[0], 55, 0.95, True, glasses=True)
    for i, p in enumerate((kid, mum, dad, girl, gran)):
        sway(p["neck"], "rotation_euler", 2, [0, -0.25, 0.22, -0.3, 0.3][i], 0.20, 3.1 + i * 0.7, i * 1.9)
        sway(p["neck"], "rotation_euler", 0, 0.22, 0.09, 2.3 + i * 0.5, i)
        sway(p["body"], "rotation_euler", 0, 0.10, 0.045, 2.9 + i * 0.4, i * 2.3)
        sway(p["body"], "rotation_euler", 1, 0, 0.05, 3.7 + i * 0.3, i * 1.2)
        for s, k in (("l", 1), ("r", -1)):
            sway(p["shoulder" + s], "rotation_euler", 0, -0.75 if i else -0.95, 0.10 if i else 0.28, 2.6 + i * 0.3, i + k)
            sway(p["elbow" + s], "rotation_euler", 0, -0.95 if i else -1.5, 0.12 if i else 0.45, 0.62 if not i else 2.2, i if i else (0 if k > 0 else math.pi))
    # Decorations
    for k in range(7):
        c = [(0.7, 0.06, 0.08), (0.08, 0.2, 0.65), (0.85, 0.6, 0.05), (0.06, 0.42, 0.2)][k % 4]
        o = ball("balloon", mat("balloon%d" % (k % 4), c, 0.12, 0.1), None, (-2.1 + k * 0.7, 2.25, 2.05 + 0.12 * math.sin(k * 2)), (0.115, 0.115, 0.145))
        sway(o, "location", 2, o.location[2], 0.012, 2.4 + k * 0.2, k)
        sway(o, "rotation_euler", 1, 0, 0.10, 3.1 + k * 0.17, k * 2)
    for k in range(46):
        x = -2.2 + k * 0.1
        z = 2.28 - 0.17 * (1 - math.cos(2 * math.pi * (k % 15.33) / 15.33))
        box("flag", mat("flag%d" % (k % 5), [(0.75, 0.1, 0.1), (0.1, 0.3, 0.7), (0.9, 0.7, 0.1), (0.1, 0.5, 0.25), (0.8, 0.8, 0.8)][k % 5], 0.7), None, (x, 2.40, z), (0.066, 0.004, 0.085), (0, 0.1 * math.sin(k), 0))
    light("POINT", (-2.6, 1.6, 2.2), 34, (1.0, 0.72, 0.45), 0.25)
    light("AREA", (1.8, -2.6, 2.4), 42, (0.75, 0.82, 1.0), 1.2, (0.95, 0, 0.6))
    cam = camera(41)
    handheld(cam, lambda t: (0.10 * math.sin(t * 0.5), 0.75, 1.02 + 0.03 * math.sin(t * 0.8)), lambda t: (0.32 - 0.07 * t, -2.35 + 0.075 * t, 1.42), 0.028, 3.1)
    o = date_stamp(cam, "14. 6.1992")
    o.location = (0.105, -0.262, -1.0)


def leaves(name, m, n, spread, at, size, seed, parent=None):
    r = random.Random(seed)

    def f(b):
        for _ in range(n):
            while True:
                p = Vector([r.uniform(-1, 1) for _ in range(3)])
                if 0.25 < p.length < 1:
                    break
            p = Vector((p.x * spread[0], p.y * spread[1], p.z * spread[2]))
            p *= 0.8 + 0.35 * noise.noise(p * 2.2 + Vector((seed, 0, 0)))
            u = Vector([r.gauss(0, 1) for _ in range(3)]).normalized()
            v = u.cross(Vector([r.gauss(0, 1) for _ in range(3)])).normalized()
            s = size * r.uniform(0.6, 1.4)
            vs = [b.verts.new(p + u * a * s + v * c * s * 0.55) for a, c in ((-1, 0), (0, -0.7), (1, 0), (0, 0.7))]
            b.faces.new(vs)
    return add(name, mesh(name, f), m, parent, at, smooth=False)


def garden():
    world((0.42, 0.60, 0.95), 0.95)
    grass = mat("grass", rough=0.95, build=mottled((0.045, 0.10, 0.018), (0.14, 0.24, 0.05), 55, 12), bump=(150, 1.0, 10))
    box("lawn", grass, None, (0, 4, -0.05), (40, 26, 0.1))
    r = random.Random(4)

    def blades(b):
        for _ in range(42000):
            x, y = r.uniform(-7, 9), r.uniform(-3.0, 4.6)
            h, a, l = r.uniform(0.018, 0.055), r.uniform(0, math.pi), r.gauss(0, 0.014)
            dx, dy = 0.0035 * math.cos(a), 0.0035 * math.sin(a)
            b.faces.new((b.verts.new((x - dx, y - dy, 0)), b.verts.new((x + dx, y + dy, 0)), b.verts.new((x + l, y + l * 0.6, h))))
    add("blades", mesh("blades", blades), mat("blade", rough=0.8, build=mottled((0.06, 0.15, 0.02), (0.22, 0.34, 0.08), 3, 4)), smooth=False)
    box("house", mat("brick", rough=0.9, build=bricks, bump=(60, 0.5, 6)), None, (-3.2, 8.2, 1.9), (7.0, 0.3, 3.8))
    for x in (-5.2, -2.6):
        box("window", mat("glass", (0.05, 0.08, 0.12), 0.05), None, (x, 8.03, 2.0), (1.2, 0.04, 1.3))
        for k in (-0.6, 0, 0.6):
            box("bar", mat("paint", (0.85, 0.85, 0.82), 0.4), None, (x + k, 8.0, 2.0), (0.05, 0.05, 1.35))
        for k in (-0.65, 0, 0.65):
            box("bar", mat("paint"), None, (x, 8.0, 2.0 + k), (1.25, 0.05, 0.05))
    # A fence with fine slats: the classic cause of shimmer
    for k in range(150):
        box("slat", mat("slat%d" % (k % 3), [(0.62, 0.60, 0.55), (0.55, 0.53, 0.48), (0.68, 0.66, 0.60)][k % 3], 0.7), None, (-7 + k * 0.115, 6.1, 0.62), (0.078, 0.02, 1.24))
    for z in (0.35, 0.95):
        box("rail", mat("slat0"), None, (1.6, 6.14, z), (17.4, 0.04, 0.09))
    leaf = [mat("leaf%d" % i, rough=0.6, build=mottled(a, b, 2.2, 4)) for i, (a, b) in enumerate([((0.05, 0.13, 0.02), (0.17, 0.30, 0.05)), ((0.09, 0.17, 0.02), (0.26, 0.36, 0.07)), ((0.03, 0.09, 0.025), (0.10, 0.20, 0.05))])]
    for i, (x, y, z, s) in enumerate([(3.4, 7.6, 3.1, 1.7), (6.6, 8.4, 3.5, 2.1), (9.4, 7.2, 2.7, 1.5), (0.9, 9.6, 3.6, 1.9), (-7.4, 7.0, 2.6, 1.4)]):
        limb("trunk", mat("bark", rough=0.95, build=mottled((0.06, 0.04, 0.025), (0.17, 0.12, 0.08), 12, 8, (3, 3, 0.7))), None, z, 0.16, 0.11, (x, y, z), (0, 0, i))
        t = leaves("tree", leaf[i % 3], 9000, (s, s, s * 0.85), (x, y, z + 0.3), 0.075, i + 1)
        sway(t, "rotation_euler", 0, 0, 0.010, 2.9 + i * 0.3, i)
        sway(t, "rotation_euler", 1, 0, 0.012, 3.7 + i * 0.2, i * 2)
    for i in range(5):
        leaves("bush", leaf[(i + 1) % 3], 2600, (0.55, 0.4, 0.42), (4.2 + i * 1.15, 5.7, 0.35), 0.045, 20 + i)
    flowers = [mat("fl%d" % i, c, 0.6) for i, c in enumerate([(0.8, 0.06, 0.08), (0.9, 0.7, 0.05), (0.8, 0.8, 0.85), (0.55, 0.1, 0.5)])]
    for k in range(150):
        ball("flower", flowers[k % 4], None, (r.uniform(-5.5, 8.5), r.uniform(5.2, 5.75), r.uniform(0.12, 0.36)), (0.032, 0.032, 0.022), seg=10)
    jeans = mat("jeans", (0.06, 0.10, 0.22), 0.8, bump=(300, 0.3, 4))
    khaki = mat("khaki", (0.36, 0.29, 0.17), 0.85, bump=(300, 0.3, 4))
    runners = [
        ("sam", 3.6, mat("g1", rough=0.8, build=stripes((0.80, 0.78, 0.72), (0.08, 0.16, 0.50), 20)), khaki, "short", (0.30, 0.17, 0.06), SKINS[1], 61, 0.74, 0.0, 1.62),
        ("ana", 2.7, mat("g2", (0.72, 0.10, 0.12), 0.8, bump=(250, 0.3, 4)), jeans, "long", (0.10, 0.05, 0.02), SKINS[2], 72, 0.70, -1.15, 1.56),
        ("leo", 4.4, mat("g3", rough=0.8, build=plaid((0.75, 0.62, 0.15), (0.10, 0.10, 0.12), (0.60, 0.25, 0.08), 15)), jeans, "short", (0.05, 0.035, 0.03), SKINS[4], 83, 0.78, -2.1, 1.66),
    ]
    for i, (n, y, s, tr, hr, hc, sk, seed, hgt, start, speed) in enumerate(runners):
        p = person(n, (0, y, 0), math.pi / 2, s, tr, hr, hc, sk, seed, hgt, child=True)
        for f in range(-6, LENGTH + 8, 2):
            t = f / FPS
            ph = 2 * math.pi * t * (1.55 + 0.1 * i) + i * 2
            key(p["root"], "location", f, (-3.1 + start + speed * t, y + 0.12 * math.sin(t * 1.3 + i), 0.045 * abs(math.sin(ph)) - 0.02))
            key(p["body"], "rotation_euler", f, (0.20, 0.05 * math.sin(ph), 0.14 * math.sin(ph)))
            key(p["neck"], "rotation_euler", f, (-0.14, 0, -0.75 * (0.5 + 0.5 * math.sin(t * 0.9 + i * 1.7))))
            for side, k in (("l", 1), ("r", -1)):
                a = math.sin(ph) * k
                key(p["hip" + side], "rotation_euler", f, (0.75 * a - 0.15, 0, 0))
                key(p["knee" + side], "rotation_euler", f, (0.55 + 0.6 * math.cos(ph) * k, 0, 0))
                key(p["shoulder" + side], "rotation_euler", f, (-0.85 * a, -k * -0.16, 0))
                key(p["elbow" + side], "rotation_euler", f, (-1.35 - 0.25 * a, 0, 0))
    b = ball("ball", mat("beach", rough=0.25, build=stripes((0.85, 0.08, 0.08), (0.9, 0.9, 0.88), 7, 0)), None, (0, 3.0, 0.16), (0.16,) * 3)
    for f in range(-6, LENGTH + 8, 2):
        t = f / FPS
        key(b, "location", f, (-1.6 + 1.62 * t, 3.05 + 0.2 * math.sin(t), 0.16 + 0.62 * abs(math.sin(t * 3.1))))
        key(b, "rotation_euler", f, (0.4, t * 6.5, 0.2))
    light("SUN", (0, 0, 10), 4.6, (1.0, 0.94, 0.84), rot=(0.80, 0.22, 0.55))
    cam = camera(52)
    handheld(cam, lambda t: (-2.9 + 1.35 * max(0.0, t - 0.5) * min(1, max(0.0, t - 0.5)), 3.9, 0.98), lambda t: (0.6 + 0.10 * t, -2.9, 1.42), 0.075, 8.4)


def lounge():
    world((0.55, 0.62, 0.75), 0.16)
    room(wallpaper((0.52, 0.47, 0.36), (0.46, 0.41, 0.30), (0.25, 0.34, 0.26)), ((0.30, 0.22, 0.15), (0.40, 0.30, 0.21)))
    picture((-0.55, 2.52, 1.75), (0.42, 0.55), 3)
    picture((0.25, 2.52, 1.82), (0.34, 0.26), 4)
    picture((2.05, 2.52, 1.70), (0.62, 0.45), 5)
    # Tree
    r = random.Random(2)
    needle = mat("needle", rough=0.7, build=mottled((0.012, 0.05, 0.016), (0.05, 0.14, 0.04), 6, 5))

    def tree(b):
        for _ in range(30000):
            z = r.random() ** 1.25
            a = r.uniform(0, 2 * math.pi)
            tier = 0.80 + 0.20 * ((z * 8.0) % 1.0)
            rad = (1 - z) * 0.62 * tier * (r.random() ** 0.35)
            p = Vector((rad * math.cos(a), rad * math.sin(a), 0.32 + z * 1.72 - 0.14 * rad))
            d = Vector((math.cos(a + r.gauss(0, 0.6)), math.sin(a + r.gauss(0, 0.6)), r.uniform(-0.5, 0.35))).normalized() * r.uniform(0.035, 0.075)
            s = Vector((-d.y, d.x, 0)).normalized() * 0.0028
            b.faces.new((b.verts.new(p - s), b.verts.new(p + s), b.verts.new(p + d)))
    add("tree", mesh("tree", tree), needle, None, (-1.75, 1.75, 0), smooth=False)
    lamps = [mat("bulb%d" % i, c, emit=c, power=9) for i, c in enumerate([(1, 0.10, 0.06), (0.12, 0.9, 0.2), (0.15, 0.3, 1.0), (1, 0.65, 0.12)])]
    balls = [mat("bauble%d" % i, c, 0.08, metal=0.7) for i, c in enumerate([(0.7, 0.05, 0.06), (0.75, 0.55, 0.12), (0.10, 0.22, 0.55)])]
    for k in range(120):
        z = (k + 0.5) / 120
        a = k * 2.39996
        rad = (1 - z) * 0.60
        ball("bulb", lamps[k % 4], None, (-1.75 + rad * math.cos(a), 1.75 + rad * math.sin(a), 0.36 + z * 1.68), (0.0105,) * 3, seg=10)
        if k % 3 == 0:
            ball("bauble", balls[(k // 3) % 3], None, (-1.75 + rad * 0.98 * math.cos(a + 1.1), 1.75 + rad * 0.98 * math.sin(a + 1.1), 0.33 + z * 1.65), (0.034,) * 3, seg=20)
    ball("star", mat("star", (1, 0.8, 0.3), emit=(1, 0.75, 0.3), power=5), None, (-1.75, 1.75, 2.12), (0.05, 0.02, 0.05), seg=8)
    # Presents
    for k in range(8):
        c = [(0.65, 0.06, 0.07), (0.07, 0.35, 0.16), (0.75, 0.62, 0.2), (0.1, 0.16, 0.5)][k % 4]
        s = (r.uniform(0.18, 0.36), r.uniform(0.16, 0.3), r.uniform(0.08, 0.22))
        at = (-2.35 + (k % 4) * 0.38, 0.75 + (k // 4) * 0.42, s[2] / 2)
        box("gift", mat("gift%d" % k, rough=0.35, build=[spots, stripes][k % 2](c, (0.85, 0.82, 0.75), [30, 26][k % 2])), None, at, s, (0, 0, r.uniform(-0.5, 0.5)))
    # Sofa and lamp
    sofa = mat("sofa", rough=0.95, build=plaid((0.30, 0.24, 0.15), (0.17, 0.22, 0.14), (0.36, 0.16, 0.08), 9), bump=(260, 0.4, 5))
    box("seat", sofa, None, (0.85, 1.95, 0.25), (2.0, 0.8, 0.42), bevel=0.06)
    box("rest", sofa, None, (0.85, 2.32, 0.62), (2.0, 0.22, 0.72), bevel=0.07)
    for x in (-0.23, 1.93):
        box("arm", sofa, None, (x, 1.95, 0.42), (0.2, 0.82, 0.60), bevel=0.06)
    limb("lampstand", mat("brass", (0.45, 0.32, 0.12), 0.3, metal=0.8), None, 1.35, 0.013, 0.016, (2.45, 2.15, 1.35))
    add("shade", mesh("shade", lambda b: bmesh.ops.create_cone(b, segments=48, radius1=0.21, radius2=0.12, depth=0.26, cap_ends=False)), mat("shade", (0.9, 0.78, 0.55), emit=(1.0, 0.72, 0.40), power=2.4), None, (2.45, 2.15, 1.45))
    light("POINT", (2.45, 2.15, 1.42), 34, (1.0, 0.74, 0.47), 0.10)
    light("AREA", (-3.2, -0.9, 1.9), 110, (0.80, 0.88, 1.0), 1.6, (0, -1.25, 0.35))
    light("AREA", (0.6, -2.4, 2.7), 22, (1.0, 0.86, 0.70), 1.4, (0.75, 0, 0))
    jeans = mat("jeans", (0.05, 0.08, 0.18), 0.8, bump=(300, 0.3, 4))
    cord = mat("cord", rough=0.9, build=stripes((0.20, 0.13, 0.07), (0.26, 0.17, 0.10), 110, 0))
    a = person("jumper", (0.35, 1.78, 0.02), 0.12, mat("n1", rough=0.95, build=knit((0.66, 0.63, 0.55), (0.10, 0.10, 0.16), (0.45, 0.08, 0.08)), bump=(220, 0.5, 4)), cord, "short", (0.07, 0.045, 0.03), SKINS[3], 101, 1.0, True, glasses=True)
    b = person("pink", (1.32, 1.78, 0.02), -0.22, mat("n2", (0.60, 0.26, 0.33), 0.85, bump=(240, 0.4, 4)), jeans, "long", (0.13, 0.06, 0.025), SKINS[1], 112, 0.95, True)
    c = person("floorkid", (-0.62, 0.95, -0.40), -0.15, mat("n3", rough=0.85, build=stripes((0.08, 0.36, 0.30), (0.75, 0.74, 0.68), 22)), jeans, "bun", (0.42, 0.25, 0.09), SKINS[0], 123, 0.74, True, True)
    for i, p in enumerate((a, b, c)):
        sway(p["neck"], "rotation_euler", 2, [-0.25, 0.35, 0.15][i], 0.28, 3.6 + i * 0.8, i * 2.1)
        sway(p["neck"], "rotation_euler", 0, 0.12, 0.10, 2.4 + i * 0.6, i * 1.3)
        sway(p["body"], "rotation_euler", 0, 0.08, 0.05, 3.3 + i * 0.5, i)
        for s, k in (("l", 1), ("r", -1)):
            sway(p["shoulder" + s], "rotation_euler", 0, -0.62, 0.16 if i != 2 else 0.30, 2.1 + 0.4 * i, i * 1.7 + k)
            sway(p["elbow" + s], "rotation_euler", 0, -1.15, 0.24 if i != 2 else 0.45, 1.5 + 0.35 * i, i + k * 1.2)
    g = box("opening", mat("gift0"), None, (-0.60, 0.42, 0.33), (0.30, 0.24, 0.16))
    sway(g, "rotation_euler", 2, 0.2, 0.25, 1.7, 0.4)
    sway(g, "location", 2, 0.33, 0.03, 1.3, 1.4)
    # Somebody walks past, close to the camera
    w = person("walker", (0, -0.55, 0), math.pi / 2, mat("n4", (0.10, 0.20, 0.17), 0.9, bump=(240, 0.5, 4)), cord, "short", (0.05, 0.03, 0.02), SKINS[0], 134, 1.02)
    for f in range(-6, LENGTH + 8, 2):
        t = f / FPS
        ph = 2 * math.pi * t * 0.95
        key(w["root"], "location", f, (-5.9 + 1.55 * t, -0.55, 0.018 * abs(math.sin(ph))))
        for side, k in (("l", 1), ("r", -1)):
            key(w["hip" + side], "rotation_euler", f, (0.42 * math.sin(ph) * k, 0, 0))
            key(w["knee" + side], "rotation_euler", f, (0.28 + 0.28 * math.cos(ph) * k, 0, 0))
            key(w["shoulder" + side], "rotation_euler", f, (-0.35 * math.sin(ph) * k, k * 0.12, 0))
            key(w["elbow" + side], "rotation_euler", f, (-0.35, 0, 0))
    cam = camera(32)
    for f in (-4, 90, 330, LENGTH + 6):
        key(cam.data, "lens", f, 37 if f <= 90 else 56)
    handheld(cam, lambda t: (0.12 + 0.05 * t, 1.7, 0.98), lambda t: (0.45, -2.75, 1.38), 0.030, 5.7)


{"birthday": birthday, "garden": garden, "lounge": lounge}[WHICH]()

# ---------------------------------------------------------------- drawing it
S.render.engine = "BLENDER_EEVEE" if "BLENDER_EEVEE" in {e.identifier for e in type(S.render).bl_rna.properties["engine"].enum_items} else "BLENDER_EEVEE_NEXT"
ee = S.eevee
for k, v in dict(taa_render_samples=40, use_raytracing=True, use_shadows=True, shadow_ray_count=1, shadow_step_count=4, motion_blur_steps=1).items():
    if hasattr(ee, k):
        try:
            setattr(ee, k, v)
        except Exception as e:
            print("setting", k, e)
S.render.use_motion_blur = True
S.render.motion_blur_shutter = 0.65
S.render.resolution_x, S.render.resolution_y, S.render.resolution_percentage = W, H, 100
S.render.fps = FPS
S.render.film_transparent = False
S.view_settings.view_transform = "AgX"
for look in ("AgX - Medium High Contrast", "Medium High Contrast"):
    try:
        S.view_settings.look = look
        break
    except Exception:
        pass
S.view_settings.exposure = {"birthday": 0.95, "garden": -0.35, "lounge": 0.35}[WHICH]
S.render.image_settings.file_format = "PNG"
S.render.image_settings.color_mode = "RGB"
S.render.image_settings.compression = 10
S.render.use_overwrite = False
os.makedirs(OUT, exist_ok=True)
if STILL is not None:
    S.frame_set(STILL)
    S.render.use_overwrite = True
    S.render.filepath = os.path.join(OUT, "%s_%04d.png" % (WHICH, STILL))
    bpy.ops.render.render(write_still=True)
else:
    S.frame_start, S.frame_end = (int(nums[0]), int(nums[1])) if len(nums) >= 2 else (0, LENGTH - 1)
    S.render.filepath = os.path.join(OUT, WHICH + "_")
    bpy.ops.render.render(animation=True)
