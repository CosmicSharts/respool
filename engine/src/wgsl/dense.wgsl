// From patches to a movement for every second sample: each spot takes the neighbouring patch that explains it best,
// so that moving things get clean outlines. Standing still is always asked as well, for a date burnt into the picture.
struct S { w: u32, h: u32, gw: u32, gh: u32, iw: f32, ih: f32, noise: f32, pad: f32, pair: array<vec4<u32>, 8> }   // here, there, on, layer to write
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var next: texture_2d_array<f32>;      // patches of the two pictures next door
@group(0) @binding(3) var away: texture_2d_array<f32>;      // and of the two after those
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var smooth_: sampler;

const N = 9;
const SPOT = array<vec3<f32>, 9>(
    vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(-1.0, -0.4, 0.9), vec3<f32>(1.0, 0.4, 0.9), vec3<f32>(0.4, -1.0, 0.9), vec3<f32>(-0.4, 1.0, 0.9),
    vec3<f32>(-1.4, 1.4, 0.6), vec3<f32>(1.4, 1.4, 0.6), vec3<f32>(-1.4, -1.4, 0.6), vec3<f32>(1.4, -1.4, 0.6));

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let pair = s.pair[id.z];
    if (pair.z == 0u) { return; }
    let q = vec2<f32>(s.iw, s.ih);
    let c = vec2<f32>(id.xy) + 0.5;
    let g = (c - 2.0) / 4.0;
    let b = vec2<i32>(floor(g));
    let f = g - floor(g);
    // The picture on the other side was filmed on the same lines as the one looked at. Thin lines that only one of two
    // half-pictures caught seem to jump between neighbours; between these two they do not.
    let next_door = (id.z & 3u) < 2u;
    let mate = s.pair[id.z ^ 1u];
    let mated = next_door && mate.z != 0u;
    var v: array<vec2<f32>, 6>;
    var near: array<f32, 6>;
    for (var i = 0; i < 4; i++) {
        let o = vec2<i32>(i & 1, i >> 1u);
        let at = clamp(b + o, vec2<i32>(0), vec2<i32>(i32(s.gw), i32(s.gh)) - 1);
        if (next_door) { v[i] = textureLoad(next, at, id.z, 0).xy; } else { v[i] = textureLoad(away, at, id.z, 0).xy; }
        near[i] = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1);
    }
    v[4] = vec2<f32>(0.0);
    near[4] = 0.0;
    // Half of the way to the picture after the next, which has the same lines as this one
    v[5] = v[0];
    near[5] = 0.0;
    if (mated) {
        let at = clamp(vec2<i32>(round(g)), vec2<i32>(0), vec2<i32>(i32(s.gw), i32(s.gh)) - 1);
        v[5] = 0.5 * textureLoad(away, at, id.z + 2u, 0).xy;
    }
    var mine: array<f32, 9>;
    for (var i = 0; i < N; i++) { mine[i] = textureSampleLevel(pics, smooth_, (c + SPOT[i].xy) * q, pair.x, 0.0).x; }
    var k: array<f32, 6>;
    var low = 1e9;
    var pick = vec2<f32>(0.0);
    for (var i = 0; i < 6; i++) {
        var same = -1;
        for (var j = 0; j < i; j++) { if (all(abs(v[i] - v[j]) < vec2<f32>(0.04))) { same = j; } }
        if (same >= 0) {
            k[i] = k[same];
        } else {
            var sum = 0.0;
            let most = 4.0 * s.noise + 0.16;
            if (mated) {
                for (var j = 0; j < N; j++) {
                    let a = textureSampleLevel(pics, smooth_, (c + SPOT[j].xy + v[i]) * q, pair.y, 0.0).x;
                    let z = textureSampleLevel(pics, smooth_, (c + SPOT[j].xy - v[i]) * q, mate.y, 0.0).x;
                    sum += SPOT[j].z * (0.4 * min(abs(mine[j] - a), most) + 0.6 * min(abs(z - a), most));
                }
            } else {
                for (var j = 0; j < N; j++) {
                    sum += SPOT[j].z * min(abs(mine[j] - textureSampleLevel(pics, smooth_, (c + SPOT[j].xy + v[i]) * q, pair.y, 0.0).x), most);
                }
            }
            k[i] = sum / 7.0;
        }
        let r = k[i] + 0.25 * s.noise * (1.0 - near[i]) + select(0.0, 0.5 * s.noise + 0.002, i == 4);
        if (r < low) { low = r; pick = v[i]; }
    }
    var t = 0.0;
    var mean = vec2<f32>(0.0);
    var e = 0.0;
    for (var i = 0; i < 6; i++) {
        let d = v[i] - pick;
        let w = (near[i] + 0.02) * exp(-max(k[i] - low, 0.0) / (0.3 * s.noise + 0.002) - 2.0 * dot(d, d));
        t += w;
        mean += w * v[i];
        e += w * k[i];
    }
    var m = mean / t * 2.0;     // in samples of the whole picture
    let l = max(abs(m.x), abs(m.y));
    m = m * smoothstep(0.03, 0.10, l);
    textureStore(outp, vec2<i32>(id.xy), pair.w, vec4<f32>(m, e / t, 0.0));
}
