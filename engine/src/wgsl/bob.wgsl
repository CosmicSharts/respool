// One half-picture to a whole picture. The lines that were filmed are kept; the ones between are drawn by
// looking which way edges run through the two lines above and the two lines below.
// A group draws 32 samples of two missing lines and reads the lines around them only once.
struct S { w: u32, h: u32, noise: f32, quick: u32, part: array<vec4<u32>, 2> }      // first line, layer from, layer to
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var half: texture_2d_array<f32>;
@group(0) @binding(2) var outp: texture_storage_2d_array<rgba16float, write>;

const REACH = 6;            // steepest slant looked for, samples to either side of the missing line
const FAR = 20;             // 3 * REACH + 2
const LONG = 72u;           // 32 + 2 * FAR
var<workgroup> row: array<array<f32, 72>, 5>;

fn pick(r: u32, c: i32, x: f32) -> f32 {
    let i = floor(x);
    let k = c + i32(i);
    return mix(row[r][clamp(k, 0, 71)], row[r][clamp(k + 1, 0, 71)], x - i);
}

// How badly the line above and the line below fit each other along a slant. The shallower the slant, the wider the
// piece that is compared, so that both sides of the edge are in it: else the end of a bar passes for a slanted edge.
fn cost(r: u32, c: i32, d: i32) -> f32 {
    let j1 = 2 + abs(d);
    var near = 0.0;
    for (var j = -j1; j <= j1; j++) { near += abs(row[r + 1u][c + d + j] - row[r + 2u][c - d + j]); }
    var far = 0.0;
    for (var j = -1; j <= 1; j++) { far += abs(row[r][c + 3 * d + j] - row[r + 1u][c + d + j]) + abs(row[r + 3u][c - 3 * d + j] - row[r + 2u][c - d + j]); }
    return near / f32(2 * j1 + 1) + far / 24.0;
}

@compute @workgroup_size(32, 2)
fn main(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_id) l: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    let part = s.part[g.z];
    // Asked, not converted: DirectX's old compiler looks in the wrong place when a value from a numbered row of the
    // settings is subtracted, and every second picture then sits a line too low.
    let first = select(0, 1, part.x == 1u);
    let hi = vec2<i32>(i32(s.w), i32(s.h / 2u)) - 1;
    let m0 = i32(g.y * 2u);
    let x0 = i32(g.x * 32u);
    // Filmed line number m - first lies above missing line m.
    for (var k = me; k < 5u * LONG; k += 64u) {
        let at = vec2<i32>(x0 - FAR + i32(k % LONG), m0 - first - 1 + i32(k / LONG));
        row[k / LONG][k % LONG] = textureLoad(half, clamp(at, vec2<i32>(0), hi), part.y, 0).x;
    }
    workgroupBarrier();
    let x = x0 + i32(l.x);
    let m = m0 + i32(l.y);
    if (x > hi.x || m > hi.y) { return; }
    textureStore(outp, vec2<i32>(x, 2 * m + first), part.z, textureLoad(half, vec2<i32>(x, m), part.y, 0));
    let r = l.y;
    let c = i32(l.x) + FAR;
    let a0 = row[r + 1u][c];
    let b0 = row[r + 2u][c];
    let plain = clamp(0.5625 * (a0 + b0) - 0.0625 * (row[r][c] + row[r + 3u][c]), min(a0, b0) - 0.02, max(a0, b0) + 0.02);
    var y = plain;
    var off = 0.0;                      // how far this guess may be from the truth
    let floor_ = 1.4 * s.noise;         // what noise alone costs
    let straight = cost(r, c, 0) - floor_;
    off = max(straight, 0.0);
    if (s.quick == 0u && straight > 0.8 * s.noise + 0.002) {
        var best = straight;
        var at = 0;
        for (var d = 1; d <= REACH; d++) {
            let pen = (0.0008 + 0.04 * s.noise) * f32(d) - floor_;
            let q = cost(r, c, d) + pen;
            let p = cost(r, c, -d) + pen;
            if (q < best) { best = q; at = d; }
            if (p < best) { best = p; at = -d; }
        }
        // A slant must fit far better than going straight down does.
        let sure = clamp((0.5 * straight - max(best, 0.0)) / (0.2 * straight + s.noise + 0.002), 0.0, 1.0);
        if (at != 0 && sure > 0.0) {
            var dir = f32(at);
            if (abs(at) < REACH) {
                // Find the lowest point between whole steps.
                let a = cost(r, c, at - 1);
                let b = cost(r, c, at);
                let e = cost(r, c, at + 1);
                let q = a - 2.0 * b + e;
                if (q > 1e-5) { dir += clamp(0.5 * (a - e) / q, -0.5, 0.5); }
            }
            let a1 = pick(r + 1u, c, dir);
            let b1 = pick(r + 2u, c, -dir);
            let slant = clamp(0.5625 * (a1 + b1) - 0.0625 * (pick(r, c, 3.0 * dir) + pick(r + 3u, c, -3.0 * dir)), min(a1, b1) - 0.02, max(a1, b1) + 0.02);
            y = mix(plain, slant, sure);
            off = mix(off, max(best, 0.0), sure);
        }
    }
    let ca = textureLoad(half, vec2<i32>(x, clamp(m - first, 0, hi.y)), part.y, 0);
    let cb = textureLoad(half, vec2<i32>(x, clamp(m + 1 - first, 0, hi.y)), part.y, 0);
    // A line whose neighbour is a streak leans on the other one.
    let wa = ca.w + 0.001;
    let wb = cb.w + 0.001;
    let v = (ca * wa + cb * wb) / (wa + wb);
    // In calm places a guess is worth half a filmed sample, in busy ones next to nothing.
    let worth = min(0.5, 1.0 / (1.0 + sq(0.6 * off / (s.noise + 0.0005)))) * min(ca.w, cb.w);
    textureStore(outp, vec2<i32>(x, 2 * m + 1 - first), part.z, vec4<f32>(mix(v.x, y, min(ca.w, cb.w)), v.yz, worth));
}
