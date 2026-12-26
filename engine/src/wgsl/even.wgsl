// On tape each line is a touch lighter or darker than the next, along its whole length. In flat places that shows as
// streaks. Here a line is brought to what the lines around it have in common, unless the picture itself changes there.
struct S { w: u32, h: u32, much: f32, pad: f32, part: array<vec4<u32>, 2> }     // the layer to write
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d_array<f32>;
@group(0) @binding(2) var along: texture_2d_array<f32>;
@group(0) @binding(3) var outp: texture_storage_2d_array<rgba16float, write>;

@compute @workgroup_size(16, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    var h: array<f32, 11>;
    let last = i32(s.h) - 1;
    for (var k = 0; k < 11; k++) {
        let y = abs(i32(id.y) + k - 5);
        h[k] = textureLoad(along, vec2<i32>(i32(id.x), select(y, 2 * last - y, y > last)), id.z, 0).x;
    }
    let around = 0.5 * ((h[4] + h[6]) + (h[3] + h[7]) + (h[2] + h[8]) + 0.7 * (h[1] + h[9]) + 0.5 * (h[0] + h[10])) / 4.2;
    let off = h[5] - around;
    // Lines that differ by more than noise can explain belong to the picture.
    var busy = 0.0;
    for (var k = 0; k < 10; k++) { busy += abs(h[k] - h[k + 1]); }
    busy *= 0.1 / (1.13 * s.much);
    let e = off / (3.3 * s.much);
    let v = textureLoad(pic, id.xy, id.z, 0);
    textureStore(outp, id.xy, s.part[id.z].x, vec4<f32>(v.x - off * exp(-e * e) * clamp((2.8 - busy) / 1.4, 0.0, 1.0), v.yzw));
}
