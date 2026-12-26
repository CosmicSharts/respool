// Raw bytes from the file to one half-picture (or a whole one), with the colour laid exactly over the brightness.
struct S {
    w: u32, h: u32, step: u32, wide: u32,
    off_u: u32, off_v: u32, cw: u32, ch: u32,
    y0: f32, ky: f32, c0: f32, kc: f32,
    csx: f32, cox: f32, csy: f32, spot: f32,
    part: array<vec4<f32>, 2>,      // first line, where the two colours sit, layer to write
    stain: array<vec4<f32>, 12>,    // colour that leaked in along the left edge, two spots in each
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var<storage, read> raw: array<u32>;
@group(0) @binding(2) var outp: texture_storage_2d_array<rgba16float, write>;

fn at(i: u32) -> f32 {
    if (s.wide == 1u) {
        return f32((raw[i >> 1u] >> ((i & 1u) * 16u)) & 0xffffu);
    }
    return f32((raw[i >> 2u] >> ((i & 3u) * 8u)) & 0xffu);
}

fn stain(k: u32) -> vec2<f32> {
    let v = s.stain[min(k, 23u) / 2u];
    return select(v.xy, v.zw, (k & 1u) == 1u);
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let part = s.part[id.z];
    let first = u32(part.x);
    let row = id.y * s.step + first;
    if (id.x >= s.w || row >= s.h) { return; }
    let y = (at(row * s.w + id.x) - s.y0) * s.ky;
    let x = f32(id.x) * s.csx + s.cox;
    let xi = floor(x);
    let kx = curve(x - xi);
    let rows = i32((s.ch - first + s.step - 1u) / s.step);
    var c = vec2<f32>(0.0);
    for (var k = 0u; k < 2u; k++) {
        let l = f32(id.y) * s.csy + part[k + 1u];
        let li = floor(l);
        let ky = curve(l - li);
        let off = select(s.off_u, s.off_v, k == 1u);
        var sum = 0.0;
        for (var j = 0; j < 4; j++) {
            let r = off + (u32(clamp(i32(li) + j - 1, 0, rows - 1)) * s.step + first) * s.cw;
            var line = 0.0;
            for (var i = 0; i < 4; i++) {
                line += kx[i] * at(r + u32(clamp(i32(xi) + i - 1, 0, i32(s.cw) - 1)));
            }
            sum += ky[j] * line;
        }
        c[k] = (sum - s.c0) * s.kc;
    }
    let spot = x / s.csx * s.spot;
    if (s.spot > 0.0 && spot < 23.0) {
        // The brighter the line begins, the more of it got into the colours.
        var light = 0.0;
        for (var k = 8u; k < 16u; k++) { light += (at(row * s.w + u32(f32(k) / s.spot)) - s.y0) * s.ky; }
        let k = u32(max(spot, 0.0));
        c -= mix(stain(k), stain(k + 1u), fract(max(spot, 0.0))) * clamp(light / 8.0, 0.0, 0.8);
    }
    textureStore(outp, vec2<i32>(id.xy), u32(part.w), vec4<f32>(y, c, 1.0));
}
