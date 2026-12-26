// Puts the findings for all lines together: lines with nothing to hold on to follow their neighbours, and
// what the camera itself did (the same for all lines, or evenly growing) is taken out.
struct S { lines: u32, noise: f32, most: f32, pad: f32, part: array<vec4<u32>, 2> }     // whether there is anything to go by, where the answer goes
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var<storage, read> found: array<vec4<f32>>;
@group(0) @binding(2) var<storage, read_write> outp: array<vec2<f32>>;
@group(0) @binding(3) var<storage, read_write> ripped: array<f32>;      // 1 where a whole line is better taken from the neighbours

const TEAM = 64u;
const MOST = 640u;
var<workgroup> bend: array<vec2<f32>, 640>;     // how far, how sure
var<workgroup> sums: array<array<f32, 5>, 64>;
var<workgroup> fit: vec2<f32>;

@compute @workgroup_size(64)
fn main(@builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) me: u32) {
    let n = min(s.lines, MOST);
    let part = s.part[g.x];
    let on = f32(part.x);
    let from_ = g.x * MOST;
    let to = part.y * MOST;
    // Slow bending, softened over a few lines
    for (var i = me; i < n; i += TEAM) {
        var a = 0.0;
        var t = 1e-6;
        for (var j = -6; j <= 6; j++) {
            let v = found[from_ + u32(clamp(i32(i) + j, 0, i32(n) - 1))];
            let w = v.w * exp(-f32(j * j) / 14.0);
            a += w * v.z;
            t += w;
        }
        bend[i] = vec2<f32>(a / t, t / (t + 0.05));
    }
    if (me == 0u) { fit = vec2<f32>(0.0); }
    workgroupBarrier();
    // Straight line through it, then twice more without the odd ones out
    for (var turn = 0; turn < 3; turn++) {
        let q = workgroupUniformLoad(&fit);
        var m = array<f32, 5>(0.0, 0.0, 0.0, 0.0, 0.0);
        for (var i = me; i < n; i += TEAM) {
            let x = f32(i) / f32(n) - 0.5;
            let v = bend[i];
            let e = select(v.x - q.x - q.y * x, 0.0, turn == 0);
            let w = v.y * exp(-e * e / 2.0);
            m[0] += w; m[1] += w * x; m[2] += w * x * x; m[3] += w * v.x; m[4] += w * x * v.x;
        }
        sums[me] = m;
        workgroupBarrier();
        if (me == 0u) {
            var a = array<f32, 5>(0.0, 0.0, 0.0, 0.0, 0.0);
            for (var i = 0u; i < TEAM; i++) {
                for (var k = 0; k < 5; k++) { a[k] += sums[i][k]; }
            }
            let det = (a[0] + 1e-3) * (a[2] + 1e-3) - a[1] * a[1];
            fit = vec2<f32>((a[2] + 1e-3) * a[3] - a[1] * a[4], (a[0] + 1e-3) * a[4] - a[1] * a[3]) / det;
        }
        workgroupBarrier();
    }
    let q = workgroupUniformLoad(&fit);
    let keep = 6.0 * s.noise * s.noise;
    for (var i = me; i < n; i += TEAM) {
        let x = f32(i) / f32(n) - 0.5;
        let slow = (bend[i].x - q.x - q.y * x) * bend[i].y;
        // Fast part: trust a line by how much detail it holds, else ask the lines around it.
        let mine = found[from_ + i];
        var a = mine.x * mine.y;
        var t = mine.y + keep * 12.0;
        for (var j = -2; j <= 2; j++) {
            if (j == 0) { continue; }
            let v = found[from_ + u32(clamp(i32(i) + j, 0, i32(n) - 1))];
            let w = min(v.y, 1.0) * keep * 2.0;
            a += w * v.x;
            t += w;
        }
        outp[to + i] = on * vec2<f32>(clamp(a / t + slow, -s.most, s.most), slow);
        // A line that fits the neighbours far worse than the lines around it was torn or replayed.
        var around: array<f32, 12>;
        for (var j = 0; j < 12; j++) {
            let o = select(j - 7, j - 4, j > 5);
            let v = found[1280u + from_ + u32(clamp(i32(i) + o, 0, i32(n) - 1))].x;
            var k = j;
            for (; k > 0 && around[k - 1] > v; k--) { around[k] = around[k - 1]; }
            around[k] = v;
        }
        let usual = 0.25 * (around[5] + around[6] + around[7] + around[8]);
        let own = found[1280u + from_ + i];
        ripped[from_ + i] = on * smoothstep(2.0, 2.8, own.x / (usual + 0.0014)) * smoothstep(0.3, 0.5, own.y);
    }
}
