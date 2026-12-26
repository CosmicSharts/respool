// Puts every line back in its place and paints over streaks.
struct S { w: u32, lines: u32, right: f32, torn: u32, streaks: f32, down: f32, iw: f32, ih: f32, part: array<vec4<u32>, 2> }    // right, down: how far colour was moved; layer of the half-picture, whose lines were pushed how far, layer to write, whether its colours are astray
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var half: texture_2d_array<f32>;
@group(0) @binding(2) var said: texture_2d_array<f32>;
@group(0) @binding(3) var<storage, read> moved: array<vec2<f32>>;
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var spots: texture_2d_array<f32>;
@group(0) @binding(6) var smooth_: sampler;
@group(0) @binding(7) var<storage, read> ripped: array<f32>;

var<private> part: vec4<u32>;

fn pick(x: i32, n: i32) -> vec4<f32> {
    return textureLoad(half, vec2<i32>(clamp(x, 0, i32(s.w) - 1), clamp(n, 0, i32(s.lines) - 1)), part.x, 0);
}

// Is there a streak here? A real one is long, so this looks along the line. Each look covers two samples.
fn streak(x: f32, n: f32, l: u32, sharp: f32) -> f32 {
    let q = vec2<f32>(s.iw, s.ih);
    let c = sharp * textureSampleLevel(spots, smooth_, vec2<f32>(x, n) * q, l, 0.0).x;
    var left = c;
    var right = c;
    var close = c;
    for (var k = 0; k < 4; k++) {
        let d = 1.5 + 2.0 * f32(k);
        let a = sharp * textureSampleLevel(spots, smooth_, vec2<f32>(x - d, n) * q, l, 0.0).x;
        let b = sharp * textureSampleLevel(spots, smooth_, vec2<f32>(x + d, n) * q, l, 0.0).x;
        left += 2.0 * a;
        right += 2.0 * b;
        if (k < 2) { close = max(close, max(a, b)); }
    }
    let long_ = max(max(left, right) / 9.0, (left + right - c) / 17.0);
    return smoothstep(0.35, 0.6, long_) * smoothstep(0.1, 0.4, close);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.lines) { return; }
    part = s.part[id.z];
    let n = i32(id.y);
    let m = moved[part.y * 640u + id.y];
    let at = f32(id.x) + m.x;
    // Six-sample sharp curve
    let i0 = floor(at);
    let f = at - i0;
    let c = i32(i0);
    var v = vec4<f32>(0.0);
    var t = 0.0;
    if (abs(m.x) < 0.02) {
        v = pick(i32(id.x), n);
    } else {
        for (var k = -2; k <= 3; k++) {
            let x = PI * (f32(k) - f);
            var w = 1.0;
            if (abs(x) > 1e-3) { w = sin(x) / x * sin(x / 3.0) / (x / 3.0); }
            v += w * pick(c + k, n);
            t += w;
        }
        v = v / t;
    }
    v.w = select(1.0, 0.0, at < -0.5 || at > f32(s.w) - 0.5);
    let rip = s.streaks * ripped[id.z * 640u + id.y];
    if (s.streaks > 0.0 || part.w == 1u) {
        // The colour of a streak was moved along with all other colour, so it is found somewhere else than its brightness.
        let line = f32(id.y) + 0.5;
        var gone = 0.0;
        var faint = 0.0;
        if (s.streaks > 0.0) {
            gone = s.streaks * streak(round(at) + 0.5, line, id.z, 1.0);
            faint = gone;
            if (abs(s.right) + abs(s.down) > 0.2) {
                let c = vec2<f32>(at + s.right, line + s.down);
                faint = s.streaks * max(streak(c.x + 0.5, c.y - 0.5, id.z, 2.0), streak(c.x + 0.5, c.y + 0.5, id.z, 2.0));
            }
        }
        gone = max(gone, rip);
        if (part.w == 1u) { faint = 1.0; }
        if (max(gone, faint) > 0.0) {
            let px = clamp(at - (m.x - m.y), 0.0, f32(s.w) - 1.0);
            let a = textureLoad(said, vec2<i32>(i32(px), n), id.z, 0);
            let b = textureLoad(said, vec2<i32>(min(i32(px) + 1, i32(s.w) - 1), n), id.z, 0);
            let p = mix(a, b, fract(px));
            v = vec4<f32>(mix(v.x, p.x, gone), mix(v.yz, p.yz, max(gone, min(faint, 1.0))), v.w * (1.0 - gone));
        }
    }
    if (id.y + s.torn >= s.lines) { v.w = 0.0; }
    textureStore(outp, vec2<i32>(id.xy), part.z, v);
}
