// The finished picture as plain red, green and blue for the screen.
@group(0) @binding(2) var outp: texture_storage_2d<rgba8unorm, write>;

const W = 12u;
var<workgroup> v: array<f32, 144>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) at: vec3<u32>, @builtin(local_invocation_index) order: u32) {
    let hi = vec2<i32>(i32(s.w), i32(s.h)) - 1;
    for (var k = order; k < 144u; k += 64u) {
        v[k] = textureLoad(pic, clamp(vec2<i32>(g.xy) * 8 - 2 + vec2<i32>(i32(k % W), i32(k / W)), vec2<i32>(0), hi), 0).x;
    }
    workgroupBarrier();
    if (id.x >= s.w || id.y >= s.h) { return; }
    let c = finished((at.y + 2u) * W + at.x + 2u, textureLoad(pic, vec2<i32>(id.xy), 0).yz);
    let h1 = hash((id.y * s.w + id.x) ^ hash(s.seed));
    let bell = unit(h1) + unit(hash(h1)) - 1.0;
    let l = clamp(c.x, 0.0, 1.0);
    let y = c.x + bell * (s.grain * (0.35 + 2.6 * l * (1.0 - l)) + 0.002);
    let rgb = vec3<f32>(y + 1.5748 * c.z, y - 0.1873 * c.y - 0.4681 * c.z, y + 1.8556 * c.y);
    textureStore(outp, vec2<i32>(id.xy), vec4<f32>(clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0)), 1.0));
}
