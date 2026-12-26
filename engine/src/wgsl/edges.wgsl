// Which way do edges run, and how clearly? Kept in a form that can be blended between samples.
struct S { w: u32, h: u32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var outp: texture_storage_2d<rgba16float, write>;

var<workgroup> v: array<f32, 144>;       // 12 x 12: a group looks two samples further than it writes

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>, @builtin(local_invocation_index) order: u32) {
    let far = vec2<i32>(i32(s.w), i32(s.h)) - 1;
    for (var k = order; k < 144u; k += 64u) {
        v[k] = textureLoad(pic, clamp(vec2<i32>(g.xy) * 8 - 2 + vec2<i32>(i32(k % 12u), i32(k / 12u)), vec2<i32>(0), far), 0).x;
    }
    workgroupBarrier();
    if (id.x >= s.w || id.y >= s.h) { return; }
    let at = i32((l.y + 2u) * 12u + l.x + 2u);
    var a = 0.0; var b = 0.0; var c = 0.0;
    for (var j = -1; j < 2; j++) {
        for (var i = -1; i < 2; i++) {
            let k = at + j * 12 + i;
            let gx = 0.5 * (v[k + 1] - v[k - 1]);
            let gy = 0.5 * (v[k + 12] - v[k - 12]);
            let w = f32((2 - abs(i)) * (2 - abs(j))) / 16.0;
            a += w * gx * gx;
            b += w * gx * gy;
            c += w * gy * gy;
        }
    }
    // Square roots would lose the sign; a gentle scale keeps small numbers alive in half precision.
    textureStore(outp, vec2<i32>(id.xy), vec4<f32>(a, b, c, 0.0) * 64.0);
}
