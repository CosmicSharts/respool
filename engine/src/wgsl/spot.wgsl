// How much does each sample of the tape look like part of a streak? 0 to 1.
struct S { w: u32, lines: u32, noise: f32, n: u32, part: array<vec4<u32>, 2> }    // n: half-pictures at once; layer of the half-picture, whose lines were pushed how far
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var half: texture_2d_array<f32>;
@group(0) @binding(2) var said: texture_2d_array<f32>;
@group(0) @binding(3) var<storage, read> moved: array<vec2<f32>>;
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.lines) { return; }
    let part = s.part[id.z];
    let x = i32(id.x);
    let n = i32(id.y);
    let last = i32(s.lines) - 1;
    let v = textureLoad(half, vec2<i32>(x, n), part.x, 0).x;
    let m = moved[part.y * 640u + id.y];
    // Brighter than all the neighbours say, or darker than all of them: they need not agree with one another, for the
    // light may flicker.
    let p = textureLoad(said, vec2<i32>(clamp(x - i32(round(m.x - m.y)), 0, i32(s.w) - 1), n), id.z + s.n, 0);
    var e = max(v - p.y, 0.0) + min(v - p.x, 0.0);
    var sure = p.z;
    if (p.z > 1.2) {
        sure = 1.0;
        // The same place in the picture before or after may have been hit too, for a worn spot runs across the tape.
        // One such witness does not count where everything else is calm; in a fine pattern it may well be right.
        let more = max(v - (p.z - 2.0), 0.0) + min(v - p.w, 0.0);
        if (abs(more) > abs(e) + 0.01) {
            var busy = 0.0;
            for (var k = 3; k <= 6; k++) {
                for (var o = -1; o <= 1; o += 2) {
                    let l = clamp(n + o * k, 1, last - 1);
                    busy += abs(textureLoad(half, vec2<i32>(x, l), part.x, 0).x - 0.5 * (textureLoad(half, vec2<i32>(x, l - 1), part.x, 0).x + textureLoad(half, vec2<i32>(x, l + 1), part.x, 0).x));
                }
            }
            e = mix(e, more, smoothstep(2.5, 4.0, abs(more) / (busy / 8.0 + 0.5 * s.noise + 0.004)));
        }
    }
    let side = sign(e);
    // Streaks are one or two lines high: it must stand out from the lines above and below as well.
    let u1 = side * (v - textureLoad(half, vec2<i32>(x, max(n - 1, 0)), part.x, 0).x);
    let u2 = side * (v - textureLoad(half, vec2<i32>(x, max(n - 2, 0)), part.x, 0).x);
    let d1 = side * (v - textureLoad(half, vec2<i32>(x, min(n + 1, last)), part.x, 0).x);
    let d2 = side * (v - textureLoad(half, vec2<i32>(x, min(n + 2, last)), part.x, 0).x);
    let thin = max(min(u1, d1), max(min(u2, d1), min(u1, d2)));
    let low = 3.0 * s.noise + 0.03;
    textureStore(outp, vec2<i32>(id.xy), id.z, vec4<f32>(sure * smoothstep(low, 2.0 * low, abs(e)) * smoothstep(0.6 * low, 1.4 * low, thin), 0.0, 0.0, 0.0));
}
