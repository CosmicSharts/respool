// A picture as three full planes of 10-bit numbers, for looking at any step on its own.
struct S { w: u32, h: u32, pad0: u32, pad1: u32 }
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pic: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> raw: array<u32>;

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let x = id.x * 2u;
    if (x >= s.w || id.y >= s.h) { return; }
    let a = textureLoad(pic, vec2<u32>(x, id.y), 0).xyz;
    let b = textureLoad(pic, vec2<u32>(x + 1u, id.y), 0).xyz;
    let k = vec3<f32>(876.0, 896.0, 896.0);
    let o = vec3<f32>(64.5, 512.5, 512.5);
    let p = vec3<u32>(clamp(a * k + o, vec3<f32>(4.0), vec3<f32>(1019.0)));
    let q = vec3<u32>(clamp(b * k + o, vec3<f32>(4.0), vec3<f32>(1019.0)));
    let n = s.w * s.h / 2u;
    let i = id.y * (s.w / 2u) + id.x;
    raw[i] = p.x | (q.x << 16u);
    raw[n + i] = p.y | (q.y << 16u);
    raw[2u * n + i] = p.z | (q.z << 16u);
}
