// Draws the picture at its new size in one go: crop, shape, steadying and enlargement together.
// The looking glass stretches along edges and stays short across them, so slants come out as clean lines.
struct S {
    w: u32, h: u32, sw: f32, sh: f32,
    m0: vec4<f32>,          // x = m0.x X + m0.y Y + m0.z; w: 1 for a picture that keeps its size
    m1: vec4<f32>,          // y = m1.x X + m1.y Y + m1.z
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var edge: texture_2d<f32>;
@group(0) @binding(3) var outp: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var smooth_: sampler;

// The curve of a fine lens (two lobes) from squared distances, without a single root or sine.
fn lens(u: vec4<f32>) -> vec4<f32> {
    let a = 1.0 - 0.25 * u;
    let v = (1.0 - u) * a * a * (1.0 + u * (-0.5510092 + u * (0.1277676 - 0.0123068 * u)));
    return select(v, vec4<f32>(0.0), u >= vec4<f32>(4.0));
}

// Colour on a curve through four samples each way, in five looks: straight lines between them would fade fine colours.
fn colour(q: vec2<f32>, one: vec2<f32>) -> vec2<f32> {
    let c = floor(q - 0.5) + 0.5;
    let f = q - c;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w = 1.0 - w0 - w3;                  // the two in the middle together
    let mid = (c + w2 / w) * one;
    let a = (c - 1.0) * one;
    let b = (c + 2.0) * one;
    var v = w.x * w.y * textureSampleLevel(pic, smooth_, mid, 0.0).yz;
    v += w0.x * w.y * textureSampleLevel(pic, smooth_, vec2<f32>(a.x, mid.y), 0.0).yz;
    v += w3.x * w.y * textureSampleLevel(pic, smooth_, vec2<f32>(b.x, mid.y), 0.0).yz;
    v += w.x * w0.y * textureSampleLevel(pic, smooth_, vec2<f32>(mid.x, a.y), 0.0).yz;
    v += w.x * w3.y * textureSampleLevel(pic, smooth_, vec2<f32>(mid.x, b.y), 0.0).yz;
    return v / (w.x * w.y + (w0.x + w3.x) * w.y + w.x * (w0.y + w3.y));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let o = vec2<f32>(id.xy) + 0.5;
    let p = vec2<f32>(dot(s.m0.xyz, vec3<f32>(o, 1.0)), dot(s.m1.xyz, vec3<f32>(o, 1.0)));
    let size = vec2<f32>(s.sw, s.sh);
    let one = 1.0 / size;
    let q = clamp(p, vec2<f32>(0.5), size - 0.5);
    let t = textureSampleLevel(edge, smooth_, q * one, 0.0).xyz;
    // Direction across the edge
    let half_ = 0.5 * (t.x - t.z);
    let r = sqrt(half_ * half_ + t.y * t.y);
    let sum = t.x + t.z;
    let clear = r / (0.5 * sum + 0.0006);
    var g = vec2<f32>(1.0, 0.0);
    if (r > 1e-7) {
        let c2 = half_ / r;
        let c = sqrt(max(0.5 * (1.0 + c2), 0.0));
        let n = sqrt(max(0.5 * (1.0 - c2), 0.0));
        g = vec2<f32>(c, select(n, -n, t.y < 0.0));
    }
    let ga = g / (1.0 + 0.75 * clear * clear);      // along the edge
    let gc = g * (1.0 + 0.10 * clear);              // across it
    let base = floor(q - 0.5);
    let f = q - 0.5 - base;
    var v = 0.0;
    var total = 0.0;
    var lo = 0.0;
    var hi = 0.0;
    // Four samples at a time: upper row last, as the chip hands them over.
    for (var j = -2; j <= 2; j += 2) {
        let ky = vec4<f32>(1.0, 1.0, 0.0, 0.0) + f32(j) - f.y;
        for (var i = -2; i <= 2; i += 2) {
            let z = textureGather(0, pic, smooth_, (base + vec2<f32>(f32(i), f32(j)) + 1.0) * one);
            let kx = vec4<f32>(0.0, 1.0, 1.0, 0.0) + f32(i) - f.x;
            var w: vec4<f32>;
            if (s.m0.w > 0.5) {
                // Leaves a picture that is not moved exactly as it is
                w = lens(kx * kx) * lens(ky * ky);
            } else {
                let u = kx * gc.x + ky * gc.y;
                let a = ky * ga.x - kx * ga.y;
                w = lens(u * u + a * a);
            }
            v += dot(w, z);
            total += dot(w, vec4<f32>(1.0));
            if (i == 0 && j == 0) {
                lo = min(min(z.x, z.y), min(z.z, z.w));
                hi = max(max(z.x, z.y), max(z.z, z.w));
            }
        }
    }
    v = v / total;
    let room = 0.12 * (hi - lo) + 0.004;
    v = clamp(v, lo - room, hi + room);
    textureStore(outp, vec2<i32>(id.xy), vec4<f32>(v, colour(q, one), 1.0));
}
