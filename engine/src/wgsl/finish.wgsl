// The bytes a film file wants, with a breath of grain: brightness first, then the colours in pairs.
@group(0) @binding(2) var<storage, read_write> raw: array<u32>;

const W = 36u;
var<workgroup> v: array<f32, 720>;      // 36 x 20: a group finishes 32 x 16 samples and looks two further

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>, @builtin(local_invocation_index) order: u32) {
    let hi = vec2<i32>(i32(s.w), i32(s.h)) - 1;
    let first = vec2<i32>(i32(g.x) * 32, i32(g.y) * 16) - 2;
    for (var k = order; k < 720u; k += 64u) {
        v[k] = textureLoad(pic, clamp(first + vec2<i32>(i32(k % W), i32(k / W)), vec2<i32>(0), hi), 0).x;
    }
    workgroupBarrier();
    let x0 = id.x * 4u;
    let y0 = id.y * 2u;
    if (x0 >= s.w || y0 >= s.h) { return; }
    var o: array<vec3<f32>, 8>;
    for (var y = 0u; y < 2u; y++) {
        for (var x = 0u; x < 4u; x++) { o[y * 4u + x] = finished((l.y * 2u + y + 2u) * W + l.x * 4u + x + 2u, textureLoad(pic, min(vec2<i32>(i32(x0 + x), i32(y0 + y)), hi), 0).yz); }
    }
    let top = select(1.0, 4.0, s.deep == 1u);
    var bytes: array<u32, 8>;
    for (var i = 0u; i < 8u; i++) {
        let at = (y0 + (i >> 2u)) * s.w + x0 + (i & 3u);
        let h1 = hash(at ^ hash(s.seed));
        let h2 = hash(h1);
        // Two throws make a bell-like spread; grain is strongest in the middle tones, as on film.
        let bell = unit(h1) + unit(h2) - 1.0;
        let light = clamp(o[i].x, 0.0, 1.0);
        let g = bell * (s.grain * (0.35 + 2.6 * light * (1.0 - light)) + 0.5 / 219.0 / top);
        bytes[i] = u32(clamp((16.0 + 219.0 * (o[i].x + g)) * top + 0.5, 1.0 * top, 254.0 * top));
    }
    var tint: array<vec2<u32>, 2>;
    for (var i = 0u; i < 2u; i++) {
        let c = 0.25 * (o[2u * i].yz + o[2u * i + 1u].yz + o[2u * i + 4u].yz + o[2u * i + 5u].yz);
        let h1 = hash((y0 * s.w + x0 + 2u * i) ^ hash(s.seed + 77u));
        let d = vec2<f32>(unit(h1), unit(hash(h1))) - 0.5;
        tint[i] = vec2<u32>(clamp((128.0 + 224.0 * c) * top + d + 0.5, vec2<f32>(top), vec2<f32>(254.0 * top)));
    }
    if (s.deep == 1u) {
        let line = s.w / 2u;
        for (var y = 0u; y < 2u; y++) {
            for (var i = 0u; i < 2u; i++) {
                raw[(y0 + y) * line + x0 / 2u + i] = (bytes[y * 4u + 2u * i] << 6u) | (bytes[y * 4u + 2u * i + 1u] << 22u);
            }
        }
        let base = s.h * line + id.y * line + x0 / 2u;
        raw[base] = (tint[0].x << 6u) | (tint[0].y << 22u);
        raw[base + 1u] = (tint[1].x << 6u) | (tint[1].y << 22u);
    } else {
        let line = s.w / 4u;
        for (var y = 0u; y < 2u; y++) {
            raw[(y0 + y) * line + id.x] = bytes[y * 4u] | (bytes[y * 4u + 1u] << 8u) | (bytes[y * 4u + 2u] << 16u) | (bytes[y * 4u + 3u] << 24u);
        }
        raw[s.h * line + id.y * line + id.x] = tint[0].x | (tint[0].y << 8u) | (tint[1].x << 16u) | (tint[1].y << 24u);
    }
}
