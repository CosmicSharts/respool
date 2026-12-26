// The last of the noise, only where the neighbours in time could not help, and colour laid back over its shapes.
struct S {
    w: u32, h: u32, iw: f32, ih: f32,
    noise: f32, strength: f32, tint: f32, halo: f32,
    crisp: f32, pad0: f32, pad1: f32, pad2: f32,
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var coef: texture_2d<f32>;
@group(0) @binding(3) var outp: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var smooth_: sampler;
@group(0) @binding(5) var sure: texture_2d<f32>;

var<workgroup> near: array<f32, 196>;       // 14 x 14: brightness of the 8 x 8 samples of a group and three around them
var<workgroup> soft: array<f32, 196>;       // the same, softened

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    let first = vec2<i32>(g.xy) * 8 - 3;
    let edge = vec2<i32>(i32(s.w), i32(s.h)) - 1;
    for (var k = me; k < 196u; k += 64u) {
        near[k] = textureLoad(pic, clamp(first + vec2<i32>(i32(k % 14u), i32(k / 14u)), vec2<i32>(0), edge), 0).x;
    }
    workgroupBarrier();
    for (var k = me; k < 196u; k += 64u) {
        let x = k % 14u;
        let y = k / 14u;
        if (x > 0u && x < 13u && y > 0u && y < 13u) {
            soft[k] = 0.25 * near[k] + 0.125 * (near[k - 1u] + near[k + 1u] + near[k - 14u] + near[k + 14u])
                + 0.0625 * (near[k - 15u] + near[k - 13u] + near[k + 13u] + near[k + 15u]);
        }
    }
    workgroupBarrier();
    if (id.x >= s.w || id.y >= s.h) { return; }
    let p = vec2<f32>(id.xy) + 0.5;
    let m = textureLoad(pic, vec2<i32>(id.xy), 0);
    let at = i32((l.y + 3u) * 14u + l.x + 3u);
    // Noise still in this spot: less where many pictures were joined.
    let left = s.noise / sqrt(max(m.w, 0.3));
    var v = m.x;
    let h = s.strength * left;
    if (h > 0.0012) {
        let g0 = soft[at];
        var sum = 0.0;
        var t = 0.0;
        let r = select(1, 2, h > 0.004);
        let k = 1.0 / (2.0 * h * h + 1e-7);
        for (var j = -r; j <= r; j++) {
            for (var i = -r; i <= r; i++) {
                let o = vec2<f32>(f32(i), f32(j));
                let e = soft[at + j * 14 + i] - g0;
                let q = near[at + j * 14 + i];
                let d = q - m.x;
                let w = exp(-dot(o, o) * 0.22 - e * e * k * 4.0 - d * d * k * 0.16);
                sum += w * q;
                t += w;
            }
        }
        v = sum / t;
    }
    if (s.tint <= 0.0) {
        textureStore(outp, vec2<i32>(id.xy), vec4<f32>(v, m.yz, m.w));
        return;
    }
    // Colour
    let c = textureSampleLevel(coef, smooth_, p * vec2<f32>(s.iw, s.ih), 0.0);
    var tint = c.xy * v + c.zw;
    var lo = vec2<f32>(9.0);
    var hi = vec2<f32>(-9.0);
    for (var j = -1; j <= 1; j++) {
        for (var i = -3; i <= 3; i++) {
            let q = textureSampleLevel(pic, smooth_, (p + vec2<f32>(f32(i) * 3.0, f32(j) * 2.0)) * vec2<f32>(s.iw, s.ih), 0.0).yz;
            lo = min(lo, q);
            hi = max(hi, q);
        }
    }
    tint = clamp(tint, lo, hi);
    let col = mix(m.yz, tint, s.tint * textureSampleLevel(sure, smooth_, p * vec2<f32>(s.iw, s.ih), 0.0).x);
    textureStore(outp, vec2<i32>(id.xy), vec4<f32>(v, col, m.w));
}
