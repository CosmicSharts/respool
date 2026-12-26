// What this half-picture should look like, judged by its neighbours alone. The middle of their opinions wins,
// so a white streak in one of them does no harm. w says how well they agree. A second picture keeps the darkest and
// the brightest opinion and how many there were; with all four, the second brightest (plus 2) and the second darkest too.
struct Part { near: vec4<u32>, on: vec4<f32>, flow: u32, first: u32, pad0: u32, pad1: u32 }     // layers of the neighbours, which exist, first layer of the movement
struct S { w: u32, h: u32, step: u32, noise: f32, iw: f32, ih: f32, pad0: f32, pad1: f32, part: array<Part, 2> }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var flow: texture_2d_array<f32>;
@group(0) @binding(3) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(4) var smooth_: sampler;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let part = s.part[id.z];
    let row = id.y * s.step + part.first;
    if (id.x >= s.w || row >= s.h) { return; }
    let p = vec2<f32>(f32(id.x), f32(row)) + 0.5;
    let q = vec2<f32>(s.iw, s.ih);
    var v: array<vec4<f32>, 4>;
    var all = 0.0;
    for (var k = 0u; k < 4u; k++) {
        v[k] = vec4<f32>(0.0);
        if (part.on[k] > 0.0) {
            let m = textureSampleLevel(flow, smooth_, p * q, part.flow + k, 0.0).xy;
            let c = textureSampleLevel(pics, smooth_, (p + m) * q, part.near[k], 0.0);
            v[k] = vec4<f32>(c.xyz, 0.12 + 0.88 * c.w);
            all += v[k].w;
        }
    }
    if (all < 0.05) {
        textureStore(outp, vec2<i32>(id.xy), id.z, vec4<f32>(0.0));
        textureStore(outp, vec2<i32>(id.xy), id.z + s.step, vec4<f32>(0.0));
        return;
    }
    // Sort by brightness.
    for (var i = 1; i < 4; i++) {
        for (var j = i; j > 0; j--) {
            if (v[j].x < v[j - 1].x) { let t = v[j]; v[j] = v[j - 1]; v[j - 1] = t; }
        }
    }
    var run = 0.0;
    var mid = v[0].x;
    for (var i = 0; i < 4; i++) {
        let w = v[i].w;
        if (run < 0.5 * all && run + w >= 0.5 * all) {
            mid = v[i].x;
            // An even split sits between two values.
            if (run + w < 0.5 * all + 0.02 && i < 3) { mid = 0.5 * (v[i].x + v[i + 1].x); }
        }
        run += w;
    }
    var sum = vec3<f32>(0.0);
    var t = 0.0;
    var apart = 0.0;
    var lo = 9.0;
    var hi = -9.0;
    var n = 0;
    for (var i = 0; i < 4; i++) {
        let e = (v[i].x - mid) / (3.0 * s.noise + 0.02);
        let w = v[i].w * (exp(-e * e) + 0.0001);      // never nothing at all, or there would be nothing to divide by
        sum += w * v[i].xyz;
        t += w;
        apart += v[i].w * min(e * e, 4.0);
        if (v[i].w > 0.0) { lo = min(lo, v[i].x); hi = max(hi, v[i].x); n++; }
    }
    var more = vec4<f32>(lo, hi, clamp(all, 0.0, 1.0), 0.0);
    if (n == 4 && all > 0.9) { more = vec4<f32>(lo, hi, 2.0 + v[2].x, v[1].x); }
    textureStore(outp, vec2<i32>(id.xy), id.z + s.step, more);
    textureStore(outp, vec2<i32>(id.xy), id.z, vec4<f32>(sum / t, clamp(t, 0.0, 1.0) * exp(-1.5 * apart / all)));
}
