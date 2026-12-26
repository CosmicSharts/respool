// How far was each line pushed sideways? One team of workers a line: first a rough look over whole steps,
// then a slide to the exact place against what the neighbours say, then the slow bending from the movement itself.
struct S {
    w: u32, h: u32, lines: u32, edge: u32,
    noise: f32, many: u32, pad1: f32, pad2: f32,
    part: array<vec4<f32>, 2>,      // layer of the half-picture, first layer of its movement, whether the neighbours one and two away are there on both sides
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var half: texture_2d_array<f32>;
@group(0) @binding(2) var said: texture_2d_array<f32>;
@group(0) @binding(3) var flow: texture_2d_array<f32>;
@group(0) @binding(4) var<storage, read_write> outp: array<vec4<f32>>;

const TEAM = 64u;
const REACH = 6;            // furthest whole step tried
const STEPS = 13;
const ROOM = 10;            // samples read to either side of a worker's own
var<workgroup> rough: array<array<vec2<f32>, 13>, 64>;
var<workgroup> best: array<vec2<f32>, 13>;
var<workgroup> tally: array<vec4<f32>, 64>;
var<workgroup> place: f32;
var<workgroup> lean: f32;
var<workgroup> sure: vec2<f32>;
var<private> f: array<f32, 56>;             // the line as it was filmed: at most 32 of its own samples, with room around
var<private> p: array<vec2<f32>, 40>;       // what the neighbours say, and how surely
var<private> b: array<vec2<f32>, 20>;       // movement against both neighbours, and what it is worth

@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    let n = i32(g.x);
    let part = s.part[g.y];
    let wide = s.w - 2u * s.edge;
    let from_ = i32(s.edge + me * wide / TEAM);
    let count = min(i32(s.edge + (me + 1u) * wide / TEAM) - from_, 32);
    let hi = i32(s.w) - 1;
    let give = 2.5 * s.noise + 0.01;
    for (var i = 0; i < count + 2 * ROOM; i++) {
        f[i] = textureLoad(half, vec2<i32>(clamp(from_ - ROOM + i, 0, hi), n), i32(part.x), 0).x;
    }
    for (var i = 0; i < count + 2; i++) {
        p[i] = textureLoad(said, vec2<i32>(from_ - 1 + i, n), i32(g.y), 0).xw;
    }
    // Rough look
    for (var k = 0; k < STEPS; k++) {
        var v = vec2<f32>(0.0);
        for (var i = 0; i < count; i += 2) {
            let q = p[i + 1];
            v += vec2<f32>(q.y * min(abs(f[i + ROOM + k - REACH] - q.x), 4.0 * give), q.y);
        }
        rough[me][k] = v;
    }
    workgroupBarrier();
    if (me < 13u) {
        var r = vec2<f32>(0.0);
        for (var i = 0u; i < TEAM; i++) { r += rough[i][me]; }
        best[me] = r;
    }
    workgroupBarrier();
    if (me == 0u) {
        var at = REACH;
        var low = best[REACH].x / (best[REACH].y + 1.0) * 0.97;
        for (var k = 0; k < STEPS; k++) {
            let v = best[k].x / (best[k].y + 1.0) + 0.0004 * abs(f32(k - REACH));
            if (v < low) { low = v; at = k; }
        }
        place = f32(at - REACH);
        lean = 0.0;
    }
    workgroupBarrier();
    // Exact place
    for (var t = 0; t < 4; t++) {
        let at = clamp(workgroupUniformLoad(&place), -8.0, 8.0);
        let whole = floor(at);
        let k = curve(at - whole);
        let j = ROOM + i32(whole);
        var v = vec3<f32>(0.0);
        for (var i = 0; i < count; i++) {
            let e = k.x * f[i + j - 1] + k.y * f[i + j] + k.z * f[i + j + 1] + k.w * f[i + j + 2] - p[i + 1].x;
            let slope = 0.5 * (p[i + 2].x - p[i].x);
            let q = e / give;
            let w = p[i].y * p[i + 1].y * p[i + 2].y * exp(-q * q);
            v += w * slope * vec3<f32>(e, slope, 0.0);
        }
        tally[me] = vec4<f32>(v, 0.0);
        workgroupBarrier();
        if (me == 0u) {
            var sum = vec4<f32>(0.0);
            for (var i = 0u; i < TEAM; i++) { sum += tally[i]; }
            place = at - clamp(sum.x / (sum.y + 0.002), -1.0, 1.0);
            sure.x = sum.y;
        }
        workgroupBarrier();
    }
    // Slow bending: against the average of its neighbours before and after, does the whole line sit to one side?
    let first = i32(part.y);
    let start = (from_ + 1) / 2;
    var m = 0;
    for (var x = start; 2 * x < from_ + count; x++) {
        let i = vec2<i32>(x, n);
        let near = textureLoad(flow, i, first, 0).x + textureLoad(flow, i, first + 1, 0).x;
        let far = textureLoad(flow, i, first + 2, 0).x + textureLoad(flow, i, first + 3, 0).x;
        let l = p[2 * x - from_];
        let r = p[2 * x - from_ + 2];
        let slope = r.x - l.x;
        b[m] = vec2<f32>(0.5 * (part.z * near + part.w * far) / max(part.z + part.w, 1.0), l.y * r.y * slope * slope);
        m++;
    }
    for (var t = 0; t < 4; t++) {
        let at = workgroupUniformLoad(&lean);
        var v = vec3<f32>(0.0);
        for (var i = 0; i < m; i++) {
            let e = (b[i].x - at) / select(0.7, 2.5, t < 2);
            let w = b[i].y * exp(-e * e);
            v += vec3<f32>(w * b[i].x, w, b[i].y);
        }
        tally[me] = vec4<f32>(v, 0.0);
        workgroupBarrier();
        if (me == 0u) {
            var sum = vec4<f32>(0.0);
            for (var i = 0u; i < TEAM; i++) { sum += tally[i]; }
            lean = sum.x / (sum.y + 1e-5);
            sure.y = sum.y * smoothstep(0.35, 0.7, sum.y / (sum.z + 1e-5));
        }
        workgroupBarrier();
    }
    // How far does the line lie outside of what the neighbours say, now that it is in its best place?
    let at = clamp(workgroupUniformLoad(&place), -8.0, 8.0);
    let whole = floor(at);
    let k = curve(at - whole);
    let j = ROOM + i32(whole);
    var off = vec2<f32>(0.0);
    for (var i = 0; i < count; i++) {
        let v = k.x * f[i + j - 1] + k.y * f[i + j] + k.z * f[i + j + 1] + k.w * f[i + j + 2];
        var r = textureLoad(said, vec2<i32>(from_ + i, n), i32(g.y + s.many), 0);
        if (r.z > 1.2) { r = vec4<f32>(r.w, r.z - 2.0, 1.0, 0.0); }
        off += r.z * vec2<f32>(min(max(v - r.y, 0.0) + max(r.x - v, 0.0), 0.15), 1.0);
    }
    tally[me] = vec4<f32>(off, 0.0, 0.0);
    workgroupBarrier();
    if (me == 0u) {
        // x: fast part, y: how sure (sum of slopes), z: slow part, w: how sure
        outp[g.y * 640u + g.x] = vec4<f32>(place, sure.x, -lean, sure.y);
        var sum = vec4<f32>(0.0);
        for (var i = 0u; i < TEAM; i++) { sum += tally[i]; }
        outp[1280u + g.y * 640u + g.x] = vec4<f32>(sum.x / max(sum.y, 1.0), sum.y / f32(wide), 0.0, 0.0);
    }
}
