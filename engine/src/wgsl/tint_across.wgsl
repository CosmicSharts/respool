// Colour follows brightness: gathers how the two go together along each line, at half size.
struct S { w: u32, h: u32, iw: f32, ih: f32, reach: i32, noise: f32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var out_a: texture_storage_2d<rgba16float, write>;   // Y U V weight
@group(0) @binding(3) var out_b: texture_storage_2d<rgba16float, write>;   // YY YU YV, and U and V squared together
@group(0) @binding(4) var smooth_: sampler;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let c = (vec2<f32>(id.xy) * 2.0 + 1.0) * vec2<f32>(s.iw, s.ih);
    let m = textureSampleLevel(pic, smooth_, c, 0.0).x;
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    let r = f32(s.reach) + 1.0;
    for (var i = -s.reach; i <= s.reach; i++) {
        let v = textureSampleLevel(pic, smooth_, c + vec2<f32>(2.0 * f32(i) * s.iw, 0.0), 0.0);
        let k = 1.0 - abs(f32(i)) / r;
        let w = k * k * (3.0 - 2.0 * k);
        a += w * vec4<f32>(v.xyz, 1.0);
        b += w * vec4<f32>(v.x * v.xyz, dot(v.yz, v.yz));
    }
    textureStore(out_a, vec2<i32>(id.xy), vec4<f32>(a.xyz / a.w, m));
    textureStore(out_b, vec2<i32>(id.xy), b / a.w);
}
