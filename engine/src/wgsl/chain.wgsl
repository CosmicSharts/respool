// Follows one movement and then another.
struct S { w: u32, h: u32, iw: f32, ih: f32, pair: array<vec4<u32>, 4> }     // layer of the first, of the second, of the answer, on
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(3) var smooth_: sampler;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let pair = s.pair[id.z];
    if (pair.w == 0u) { return; }
    let a = textureLoad(pics, vec2<i32>(id.xy), pair.x, 0);
    let c = (vec2<f32>(id.xy) + 0.5) * 2.0;
    let b = textureSampleLevel(pics, smooth_, (c + a.xy) * vec2<f32>(s.iw, s.ih), pair.y, 0.0);
    textureStore(outp, vec2<i32>(id.xy), pair.z, vec4<f32>(a.xy + b.xy, max(a.z, b.z), 0.0));
}
