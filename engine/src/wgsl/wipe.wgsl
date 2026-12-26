// Before and after in one film: the untouched picture left of a slowly moving line, the repaired one right of it,
// and a small label for each. Works on the bytes that go into the film file.
struct S {
    w: u32, h: u32, deep: u32, words_w: u32,
    at: f32, thick: f32, scale: f32, pad: f32,
    a: vec4<f32>,       // label of the left side: x, y, width of its word, how visible it is
    b: vec4<f32>,       // the same for the right side
    from_: vec4<f32>,   // where the two words start on their sheet, height of the sheet
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var<storage, read> before: array<u32>;
@group(0) @binding(2) var<storage, read> sheet: array<u32>;
@group(0) @binding(3) var<storage, read_write> film: array<u32>;

fn ink(x: i32, y: i32) -> f32 {
    if (x < 0 || y < 0 || x >= i32(s.words_w) || y >= i32(s.from_.z)) { return 0.0; }
    let i = u32(y) * s.words_w + u32(x);
    return f32((sheet[i / 4u] >> (8u * (i & 3u))) & 255u) / 255.0;
}

// How dark the box behind a word is here, and how much of the word itself is here.
fn label(p: vec2<f32>, l: vec4<f32>, start: f32) -> vec2<f32> {
    let high = s.from_.z * s.scale;
    let q = p - l.xy;
    let edge = 0.28 * high;
    if (q.x < -edge * 1.6 || q.y < -edge * 0.4 || q.x > l.z * s.scale + edge * 1.6 || q.y > high + edge * 0.4) { return vec2<f32>(0.0); }
    let t = q / s.scale;
    var i = 0.0;
    if (t.x >= 0.0 && t.x < l.z) {
        let u = vec2<f32>(t.x + start, t.y) - 0.5;
        let f = floor(u);
        let r = u - f;
        let x = i32(f.x);
        let y = i32(f.y);
        i = mix(mix(ink(x, y), ink(x + 1, y), r.x), mix(ink(x, y + 1), ink(x + 1, y + 1), r.x), r.y);
    }
    return vec2<f32>(0.5, i) * l.w;
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let each_ = select(4u, 2u, s.deep == 1u);        // samples in one word
    let bits = 32u / each_;
    let line = s.w / each_;
    if (id.x >= line || id.y >= s.h * 3u / 2u) { return; }
    let i = id.y * line + id.x;
    let tint = id.y >= s.h;
    let y = select(f32(id.y), f32((id.y - s.h) * 2u) + 0.5, tint);
    let unit_ = select(1.0, 256.0, s.deep == 1u);
    var out_ = 0u;
    for (var k = 0u; k < each_; k++) {
        let x = select(f32(id.x * each_ + k), f32(id.x * each_ + (k & 2u)) + 0.5, tint);
        let left = x < s.at;
        let word = select(film[i], before[i], left);
        var v = f32((word >> (bits * k)) & ((1u << bits) - 1u)) / unit_;
        let rest = select(16.0, 128.0, tint);
        let full = select(235.0, 128.0, tint);
        let t = label(vec2<f32>(x, y), select(s.b, s.a, left), select(s.from_.y, s.from_.x, left));
        v = mix(v, rest, t.x);
        v = mix(v, full, t.y);
        v = mix(v, full, clamp(0.5 * s.thick + 0.5 - abs(x - s.at), 0.0, 1.0));
        out_ |= u32(clamp(v * unit_ + 0.5, 0.0, f32((1u << bits) - 1u))) << (bits * k);
    }
    film[i] = out_;
}
