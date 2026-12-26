// The mean brightness of the stretch of line around each sample.
struct S { w: u32, h: u32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d_array<f32>;
@group(0) @binding(2) var outp: texture_storage_2d_array<rgba16float, write>;

const REACH = 24u;
var<workgroup> v: array<f32, 112>;      // 64 samples of a line and 24 on either side

@compute @workgroup_size(64, 1)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    for (var k = me; k < 112u; k += 64u) {
        v[k] = textureLoad(pic, vec2<i32>(clamp(i32(g.x * 64u + k) - i32(REACH), 0, i32(s.w) - 1), i32(g.y)), g.z, 0).x;
    }
    workgroupBarrier();
    if (id.x >= s.w) { return; }
    var sum = 0.0;
    for (var k = 0u; k <= 2u * REACH; k++) { sum += v[me + k]; }
    textureStore(outp, id.xy, id.z, vec4<f32>(sum / f32(2u * REACH + 1u), 0.0, 0.0, 0.0));
}
