// Carries another picture over to where things are now.
struct Pair { there: u32, flow: u32, on: u32, far: u32, first: u32, first_there: u32, moved: u32, moved_there: u32 }     // layers, and which picture's lines were pushed how far
struct S { w: u32, h: u32, iw: f32, ih: f32, bent: u32, pad0: u32, pad1: u32, pad2: u32, pair: array<Pair, 8> }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var there: texture_2d_array<f32>;
@group(0) @binding(2) var flow: texture_2d_array<f32>;
@group(0) @binding(3) var flow_far: texture_2d_array<f32>;
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var smooth_: sampler;
@group(0) @binding(6) var<storage, read> moved: array<vec2<f32>>;

var<private> pair: Pair;

fn sharp(p: vec2<f32>) -> vec4<f32> {
    // Smooth curve through 4 x 4 samples, done with nine looks.
    let q = vec2<f32>(s.iw, s.ih);
    let c = floor(p - 0.5) + 0.5;
    let f = p - c;
    let a = curve(f.x);
    let b = curve(f.y);
    let mx = a.y + a.z;
    let my = b.y + b.z;
    let x = vec3<f32>(c.x - 1.0, c.x + a.z / mx, c.x + 2.0) * q.x;
    let y = vec3<f32>(c.y - 1.0, c.y + b.z / my, c.y + 2.0) * q.y;
    let wx = vec3<f32>(a.x, mx, a.w);
    let wy = vec3<f32>(b.x, my, b.w);
    // The four corners carry next to nothing and are left out.
    let k = vec4<f32>(wx.x * wy.y, wx.z * wy.y, wx.y * wy.x, wx.y * wy.z);
    let m = wx.y * wy.y;
    return (m * textureSampleLevel(there, smooth_, vec2<f32>(x.y, y.y), pair.there, 0.0)
        + k.x * textureSampleLevel(there, smooth_, vec2<f32>(x.x, y.y), pair.there, 0.0)
        + k.y * textureSampleLevel(there, smooth_, vec2<f32>(x.z, y.y), pair.there, 0.0)
        + k.z * textureSampleLevel(there, smooth_, vec2<f32>(x.y, y.x), pair.there, 0.0)
        + k.w * textureSampleLevel(there, smooth_, vec2<f32>(x.y, y.z), pair.there, 0.0)) / (m + k.x + k.y + k.z + k.w);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let q = vec2<f32>(s.iw, s.ih);
    let c = vec2<f32>(id.xy) + 0.5;
    pair = s.pair[id.z];
    if (pair.on == 0u) {
        textureStore(outp, vec2<i32>(id.xy), id.z, vec4<f32>(0.0, 0.0, 0.0, -1.0));
        return;
    }
    var m: vec4<f32>;
    if (pair.far == 0u) { m = textureSampleLevel(flow, smooth_, c * q, pair.flow, 0.0); } else { m = textureSampleLevel(flow_far, smooth_, c * q, pair.flow, 0.0); }
    if (s.bent == 1u) {
        // The movement was measured on bent lines; both pictures have been straightened since.
        let hi = i32(s.h / 2u) - 1;
        let a = clamp((i32(id.y) - select(0, 1, pair.first == 1u)) >> 1u, 0, hi);
        let b = clamp((i32(floor(c.y + m.y)) - select(0, 1, pair.first_there == 1u)) >> 1u, 0, hi);
        m.x += moved[pair.moved * 640u + u32(a)].y - moved[pair.moved_there * 640u + u32(b)].y;
        m.x = m.x * smoothstep(0.03, 0.10, max(abs(m.x), abs(m.y)));
    }
    let p = c + m.xy;
    var v: vec4<f32>;
    if (m.x == 0.0 && m.y == 0.0) {
        v = textureLoad(there, vec2<i32>(id.xy), pair.there, 0);
    } else {
        v = sharp(p);
        v.w = textureSampleLevel(there, smooth_, p * q, pair.there, 0.0).w;
    }
    let inside = p.x > 0.0 && p.y > 0.0 && p.x < f32(s.w) && p.y < f32(s.h);
    v.w = select(-1.0, max(v.w, 0.0), inside);
    textureStore(outp, vec2<i32>(id.xy), id.z, v);
}
