// The same down the columns, then the straight line that gives colour from brightness around each spot.
struct S { w: u32, h: u32, iw: f32, ih: f32, reach: i32, noise: f32, stain: f32, pad1: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var in_a: texture_2d<f32>;
@group(0) @binding(2) var in_b: texture_2d<f32>;
@group(0) @binding(3) var outp: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var sure: texture_storage_2d<rgba16float, write>;     // how well it fits, 0 to 1

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    let r = f32(s.reach) + 1.0;
    for (var i = -s.reach; i <= s.reach; i++) {
        let p = vec2<i32>(i32(id.x), clamp(i32(id.y) + i, 0, i32(s.h) - 1));
        let k = 1.0 - abs(f32(i)) / r;
        let w = k * k * (3.0 - 2.0 * k);
        a += w * vec4<f32>(textureLoad(in_a, p, 0).xyz, 1.0);
        b += w * textureLoad(in_b, p, 0);
    }
    let m = a.xyz / a.w;
    let q = b / a.w;
    let spread = max(q.x - m.x * m.x, 0.0);
    let both = q.yz - m.x * m.yz;
    let k = both / (spread + s.noise * s.noise);
    // Colour that brightness cannot explain, a red bow on a grey dress, is left as it is.
    let all = max(q.w - dot(m.yz, m.yz), 0.0);
    let odd = max(all - dot(both, k), 0.0) / (all + s.stain * s.stain);
    textureStore(sure, vec2<i32>(id.xy), vec4<f32>(1.0 - smoothstep(0.2, 0.7, odd), 0.0, 0.0, 0.0));
    textureStore(outp, vec2<i32>(id.xy), vec4<f32>(k, m.yz - k * m.x));
}
