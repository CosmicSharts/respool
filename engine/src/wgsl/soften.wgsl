// An even softening along one direction.
struct S { w: u32, h: u32, dx: i32, dy: i32, reach: i32, pad0: u32, pad1: u32, pad2: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var outp: texture_storage_2d<rgba16float, write>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let hi = vec2<i32>(i32(s.w), i32(s.h)) - 1;
    var a = vec4<f32>(0.0);
    var t = 0.0;
    for (var i = -s.reach; i <= s.reach; i++) {
        let w = 1.0 - abs(f32(i)) / (f32(s.reach) + 1.0);
        a += w * textureLoad(pic, clamp(vec2<i32>(id.xy) + i * vec2<i32>(s.dx, s.dy), vec2<i32>(0), hi), 0);
        t += w;
    }
    textureStore(outp, vec2<i32>(id.xy), a / t);
}
