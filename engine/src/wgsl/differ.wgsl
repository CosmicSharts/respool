// How wrong is each carried picture around here? Compares what was really filmed with what was really filmed: a
// neighbour with this picture, and the one before with the one after, for those hold the lines that this one lacks.
// Writes three numbers for each neighbour: how much further apart they are than noise explains, how much that says,
// and how much brighter the neighbour is, plainly.
struct S { w: u32, h: u32, iw: f32, ih: f32, ny: f32, nc: f32, n: u32, pad: f32, part: array<vec4<u32>, 2> }     // layer of this picture; its four carried ones lie together
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var carried: texture_2d_array<f32>;
@group(0) @binding(3) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(4) var smooth_: sampler;
@group(0) @binding(5) var light: texture_2d_array<f32>;       // what makes each neighbour as bright as this picture

// Softened along the line only: the lines above and below may be guesses.
fn soft(t: texture_2d_array<f32>, p: vec2<f32>, l: u32) -> vec4<f32> {
    let q = vec2<f32>(s.iw, s.ih);
    return 0.5 * (textureSampleLevel(t, smooth_, (p + vec2<f32>(-0.75, 0.0)) * q, l, 0.0) + textureSampleLevel(t, smooth_, (p + vec2<f32>(0.75, 0.0)) * q, l, 0.0));
}

// How far apart, less what noise and guessing explain, in units of the noise; and how much it says.
fn apart(a: vec4<f32>, b: vec4<f32>) -> vec2<f32> {
    if (a.w < 0.0 || b.w < 0.0) { return vec2<f32>(0.0); }
    let wa = clamp(a.w, 0.01, 8.0);
    let wb = clamp(b.w, 0.01, 8.0);
    let e = a.xyz - b.xyz;
    let y = e.x / s.ny;
    let c = e.yz / s.nc;
    let much = min(y * y + 0.35 * dot(c, c), 400.0) - 0.7 * (1.0 / wa + 1.0 / wb);
    let says = min(wa, 1.0) * min(wb, 1.0);
    return vec2<f32>(says * max(much, -1.4), says);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let p = vec2<f32>(id.xy) + 0.5;
    let i = vec2<i32>(id.xy);
    let l = id.z * 4u;
    let m = soft(pics, p, s.part[id.z].x);
    let lit = vec4<f32>(1.0) + textureSampleLevel(light, smooth_, p * vec2<f32>(s.iw, s.ih), id.z, 0.0);
    let add = textureSampleLevel(light, smooth_, p * vec2<f32>(s.iw, s.ih), id.z + s.n, 0.0);
    let a = soft(carried, p, l) * vec4<f32>(lit.xxx, 1.0) + vec4<f32>(add.x, 0.0, 0.0, 0.0);
    let b = soft(carried, p, l + 1u) * vec4<f32>(lit.yyy, 1.0) + vec4<f32>(add.y, 0.0, 0.0, 0.0);
    let ab = apart(a, b);
    let ma = apart(m, a) + ab;
    let mb = apart(m, b) + ab;
    let c = soft(carried, p, l + 2u) * vec4<f32>(lit.zzz, 1.0) + vec4<f32>(add.z, 0.0, 0.0, 0.0);
    let d = soft(carried, p, l + 3u) * vec4<f32>(lit.www, 1.0) + vec4<f32>(add.w, 0.0, 0.0, 0.0);
    let mc = apart(m, c);
    let md = apart(m, d);
    textureStore(outp, i, id.z, vec4<f32>(ma.x, mb.x, mc.x, md.x));
    textureStore(outp, i, id.z + s.n, vec4<f32>(ma.y, mb.y, mc.y, md.y));
    textureStore(outp, i, id.z + 2u * s.n, select(vec4<f32>(a.x, b.x, c.x, d.x) - m.x, vec4<f32>(0.0), vec4<f32>(a.w, b.w, c.w, d.w) < vec4<f32>(0.0)));
}
