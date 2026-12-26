// Candles flicker, flashes go off and cameras open their eye: by how much must each carried picture be made brighter or
// darker around here to match this one? Without this, lines from a darker moment would lie between lines from a brighter one.
struct S { w: u32, h: u32, iw: f32, ih: f32, noise: f32, n: u32, pad0: u32, pad1: u32, part: array<vec4<u32>, 2> }     // w, h: size of this small picture, one sample for 8 x 8
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var carried: texture_2d_array<f32>;
@group(0) @binding(3) var outp: texture_storage_2d_array<rgba16float, write>;       // times one more than this; then plus this
@group(0) @binding(4) var smooth_: sampler;

// What a group of 8 x 8 needs, every fourth sample both ways, read only once: 21 x 21.
var<workgroup> mine: array<f32, 441>;
var<workgroup> theirs: array<vec4<f32>, 441>;
const NOTHING = -8.0;

struct Look { m: f32, v: vec4<f32>, near: vec4<f32> }

fn look(at: u32, i: i32, j: i32) -> Look {
    let k = u32(i32(at) + j * 21 + i);
    let near = f32((4 - abs(i)) * (4 - abs(j)));
    let v = theirs[k];
    let there = v > vec4<f32>(NOTHING + 1.0);
    return Look(mine[k], select(vec4<f32>(0.0), v, there), select(vec4<f32>(0.0), vec4<f32>(near), there));
}

fn seen(p: vec2<f32>, l: u32) -> f32 {
    let v = textureSampleLevel(carried, smooth_, p, l, 0.0);
    return select(v.x, NOTHING, v.w < 0.0);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g_: vec3<u32>, @builtin(local_invocation_id) me: vec3<u32>, @builtin(local_invocation_index) order: u32) {
    for (var k = order; k < 441u; k += 64u) {
        let p = (vec2<f32>(g_.xy) * 64.0 + (vec2<f32>(f32(k % 21u), f32(k / 21u)) - 2.0) * 4.0) * vec2<f32>(s.iw, s.ih);
        mine[k] = textureSampleLevel(pics, smooth_, p, s.part[id.z].x, 0.0).x;
        theirs[k] = vec4<f32>(seen(p, id.z * 4u), seen(p, id.z * 4u + 1u), seen(p, id.z * 4u + 2u), seen(p, id.z * 4u + 3u));
    }
    workgroupBarrier();
    if (id.x >= s.w || id.y >= s.h) { return; }
    let c = (me.y * 2u + 3u) * 21u + me.x * 2u + 3u;
    var all = vec4<f32>(0.001);
    var sm = vec4<f32>(0.0); var sv = vec4<f32>(0.0); var smv = vec4<f32>(0.0); var svv = vec4<f32>(0.0);
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            let t = look(c, i, j);
            all += t.near;
            sm += t.near * t.m;
            sv += t.near * t.v;
            smv += t.near * t.m * t.v;
            svv += t.near * t.v * t.v;
        }
    }
    // Three ideas: nothing changed; everything here is so many times as bright; dark and light changed differently.
    // Around each, only what fits it is counted, for places where something else is seen say nothing about the light.
    let am = sm / all;
    let av = sv / all;
    let g = clamp((max(am, vec4<f32>(0.0)) + 0.02) / (max(av, vec4<f32>(0.0)) + 0.02), vec4<f32>(0.4), vec4<f32>(2.5));
    let ease = 0.0004 + s.noise * s.noise;
    let f = clamp((smv / all - am * av + ease * g) / (max(svv / all - av * av, vec4<f32>(0.0)) + ease), vec4<f32>(0.4), vec4<f32>(2.5));
    let fo = am - f * av;
    let u = 1.0 / (0.03 + 3.0 * s.noise);
    var o0 = vec4<f32>(0.0); var h0 = vec4<f32>(0.0); var k0 = vec4<f32>(0.0);
    var o1 = vec4<f32>(0.0); var h1 = vec4<f32>(0.0); var k1 = vec4<f32>(0.0);
    var o2 = vec4<f32>(0.0); var k2 = vec4<f32>(0.0);
    for (var j = -3; j <= 3; j++) {
        for (var i = -3; i <= 3; i++) {
            let t = look(c, i, j);
            let d0 = (t.v - t.m) * u;
            let d1 = (g * t.v - t.m) * u;
            let d2 = (f * t.v + fo - t.m) * u;
            let w0 = t.near / (1.0 + d0 * d0);
            let w1 = t.near / (1.0 + d1 * d1);
            let w2 = t.near / (1.0 + d2 * d2);
            o0 += w0 * t.m; h0 += w0 * t.v; k0 += w0;
            o1 += w1 * t.m; h1 += w1 * t.v; k1 += w1;
            o2 -= w2 * d2; k2 += w2;
        }
    }
    let changed = k1 > 1.25 * k0 + 0.05 * all;
    let bent = k2 > 1.10 * max(k0, k1) + 0.05 * all;
    let k = max(select(k0, k1, changed), vec4<f32>(0.001));
    let mean = max(select(h0, h1, changed) / k, vec4<f32>(0.0)) + 0.02;
    let r = (select(o0, o1, changed) - select(h0, h1, changed)) / k / mean;
    // What noise alone could do is left alone.
    let doubt = (0.10 * s.noise + 0.0012) / mean;
    let plain = clamp(r, vec4<f32>(-0.6), vec4<f32>(1.5)) * smoothstep(doubt, 2.0 * doubt, abs(r));
    textureStore(outp, vec2<i32>(id.xy), id.z, select(plain, f - 1.0, bent));
    textureStore(outp, vec2<i32>(id.xy), id.z + s.n, select(vec4<f32>(0.0), fo + o2 / max(k2, vec4<f32>(0.001)) / u, bent));
}
