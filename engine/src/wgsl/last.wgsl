// The last step for one spot: a little crispness and the scene's colours. finish.wgsl and show.wgsl follow after it.
struct S {
    w: u32, h: u32, deep: u32, seed: u32,
    crisp: f32, wide_: f32, core: f32, grain: f32,
    r: vec4<f32>,           // red, green and blue from brightness and colour, with an offset
    g: vec4<f32>,
    b: vec4<f32>,
    gamma: f32, knee: f32, pad0: f32, pad1: f32,
    cast_: vec4<f32>,       // colour cast in both colours, black, how much brightness is stretched
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;


fn hash(a: u32) -> u32 {
    let x = a * 747796405u + 2891336453u;
    let y = ((x >> ((x >> 28u) + 4u)) ^ x) * 277803737u;
    return (y >> 22u) ^ y;
}
fn unit(h: u32) -> f32 { return f32(h & 0xffffffu) / 16777216.0; }

fn shape(x: f32) -> f32 {
    // Brighter or darker middle tones; the top bends over softly instead of clipping.
    let y = pow(clamp(x, 0.0, 4.0), s.gamma);
    if (y <= s.knee) { return y; }
    let r = 1.0 - s.knee;
    let t = (y - s.knee) / r;
    return s.knee + r * (1.0 - exp(-t)) / 0.95;
}

// `k` is where this spot lies in `v`, the brightness around it, which is W samples wide.
fn finished(k: u32, tint: vec2<f32>) -> vec3<f32> {
    let m = vec3<f32>(v[k], tint);
    // Crispness: how far this spot stands out from its close and wider surroundings, held inside what is there.
    let n1 = 0.125 * (v[k - 1u] + v[k + 1u] + v[k - W] + v[k + W]) * 1.4 + 0.075 * (v[k - W - 1u] + v[k - W + 1u] + v[k + W - 1u] + v[k + W + 1u]);
    let n2 = 0.125 * (v[k - 2u] + v[k + 2u] + v[k - 2u * W] + v[k + 2u * W] + v[k - W - 1u] + v[k + W + 1u] + v[k - W + 1u] + v[k + W - 1u]);
    var lo = m.x;
    var hi = m.x;
    for (var j = 0u; j < 3u; j++) {
        for (var i = 0u; i < 3u; i++) {
            let q = v[k + (j - 1u) * W + i - 1u];
            lo = min(lo, q);
            hi = max(hi, q);
        }
    }
    let c = m.x - n1;
    let w = m.x - n2;
    let core = s.core * s.core;
    var l = m.x + s.crisp * c * (c * c / (c * c + core)) + s.wide_ * w * (w * w / (w * w + core));
    let room = 0.10 * (hi - lo) + 0.002;
    l = clamp(l, lo - room, hi + room);
    // The cast grows with brightness, but where the film was burnt out it was lost again: white stays white.
    let up = l - s.cast_.z;
    let cast_ = s.cast_.xy * up * (1.0 - smoothstep(0.78, 0.97, up * s.cast_.w));
    let yuv = vec4<f32>(l, m.y - cast_.x, m.z - cast_.y, 1.0);
    let rgb = vec3<f32>(shape(dot(s.r, yuv)), shape(dot(s.g, yuv)), shape(dot(s.b, yuv)));
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    return vec3<f32>(luma, (rgb.z - luma) / 1.8556, (rgb.x - luma) / 1.5748);
}

