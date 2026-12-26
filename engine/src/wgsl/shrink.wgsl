// Brightness at half size, softly.
struct S { w: u32, h: u32, iw: f32, ih: f32, part: array<vec4<u32>, 2> }      // layer from, layer to
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var big: texture_2d_array<f32>;
@group(0) @binding(2) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(3) var smooth_: sampler;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let part = s.part[id.z];
    // Weights 1 3 3 1 both ways from four in-between looks.
    let c = vec2<f32>(id.xy) * 2.0 + 1.0;
    let q = vec2<f32>(s.iw, s.ih);
    let v = textureSampleLevel(big, smooth_, (c + vec2<f32>(-0.75, -0.75)) * q, part.x, 0.0)
        + textureSampleLevel(big, smooth_, (c + vec2<f32>(0.75, -0.75)) * q, part.x, 0.0)
        + textureSampleLevel(big, smooth_, (c + vec2<f32>(-0.75, 0.75)) * q, part.x, 0.0)
        + textureSampleLevel(big, smooth_, (c + vec2<f32>(0.75, 0.75)) * q, part.x, 0.0);
    textureStore(outp, vec2<i32>(id.xy), part.y, 0.25 * v);
}
