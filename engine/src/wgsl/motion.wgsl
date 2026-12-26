// Where did each small patch come from? Runs from the smallest picture up to half size.
// Each patch tries a handful of guesses, keeps the best and then slides it to a fraction of a sample.
struct S {
    w: u32, h: u32, gw: u32, gh: u32,
    pw: u32, ph: u32, iw: f32, ih: f32,
    noise: f32, same: u32, reach: i32, turns: u32,
    pull: f32, close: f32, grow: f32, pad: u32,      // grow: what a guess is multiplied by
    pair: array<vec4<u32>, 8>,      // layer here, layer there, layer to write (0 = nothing to compare, else one more), layer with the guesses
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var here: texture_2d_array<f32>;
@group(0) @binding(2) var there: texture_2d_array<f32>;
@group(0) @binding(3) var guess: texture_2d_array<f32>;
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var smooth_: sampler;

// The samples a group of 4 x 4 patches needs of its own picture, 22 x 22, read only once.
var<workgroup> win: array<f32, 484>;
var<private> at: u32;                // where the 8 x 8 samples of this patch start in there
var<private> corner: vec2<f32>;      // place of the first of the 8 x 8 samples
var<private> pair: vec4<u32>;

fn other(q: vec2<f32>) -> f32 {
    return textureSampleLevel(there, smooth_, q * vec2<f32>(s.iw, s.ih), pair.y, 0.0).x;
}

// A white streak in one of them may not drag a patch away: no single sample says more than this.
fn most_() -> f32 { return 4.0 * s.noise + 0.16; }

fn cost(v: vec2<f32>) -> f32 {
    var sum = 0.0;
    for (var j = 0u; j < 8u; j++) {
        for (var i = j & 1u; i < 8u; i += 2u) {
            sum += min(abs(win[at + j * 22u + i] - other(corner + vec2<f32>(f32(i), f32(j)) + v)), most_());
        }
    }
    return sum / 32.0;
}

fn parent(x: i32, y: i32) -> vec2<f32> {
    let q = vec2<i32>(clamp(x, 0, i32(s.pw) - 1), clamp(y, 0, i32(s.ph) - 1));
    return textureLoad(guess, q, pair.w, 0).xy * s.grow;
}

@compute @workgroup_size(4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) g: vec3<u32>, @builtin(local_invocation_index) order: u32) {
    pair = s.pair[id.z];
    let me = pair.z - 1u;
    let c = vec2<i32>(id.xy) * 4 + 2;
    // Keep the whole patch inside the picture so that edges get honest answers.
    let most = max(vec2<i32>(i32(s.w), i32(s.h)) - 9, vec2<i32>(1, 1));
    let a = clamp(c - 4, vec2<i32>(1, 1), most);
    let first = clamp(vec2<i32>(g.xy) * 16 - 2, vec2<i32>(1, 1), most) - 1;
    for (var k = order; k < 484u; k += 16u) {
        win[k] = textureLoad(here, min(first + vec2<i32>(i32(k % 22u), i32(k / 22u)), vec2<i32>(i32(s.w), i32(s.h)) - 1), pair.x, 0).x;
    }
    // Nobody may leave before this: DirectX refuses a program whose groups might not all arrive.
    workgroupBarrier();
    if (pair.z == 0u || id.x >= s.gw || id.y >= s.gh) { return; }
    corner = vec2<f32>(a) + 0.5;
    at = u32(a.y - first.y) * 22u + u32(a.x - first.x);
    var best = vec2<f32>(0.0);
    var before = cost(best);
    var low = before * 0.96 - 0.15 * s.noise;    // standing still wins when in doubt
    var settled = false;
    var lean = vec2<f32>(0.0);
    if (s.reach > 0) {
        for (var y = -s.reach; y <= s.reach; y++) {
            for (var x = -s.reach; x <= s.reach; x++) {
                let v = vec2<f32>(f32(x), f32(y));
                let c0 = cost(v);
                let k = c0 + 0.05 * s.noise * (abs(v.x) + abs(v.y));
                if (k < low) { low = k; best = v; before = c0; }
            }
        }
    } else {
        var g: array<vec2<f32>, 9>;
        var n = 0u;
        if (s.same == 1u) {
            let b = vec2<i32>(id.xy);
            for (var y = -1; y <= 1; y++) {
                for (var x = -1; x <= 1; x++) {
                    g[n] = parent(b.x + x, b.y + y);
                    n++;
                }
            }
        } else {
            let b = vec2<i32>(id.xy) >> vec2<u32>(1u);
            let o = vec2<i32>(id.xy & vec2<u32>(1u)) * 2 - 1;
            g[0] = parent(b.x, b.y);
            g[1] = parent(b.x + o.x, b.y);
            g[2] = parent(b.x, b.y + o.y);
            g[3] = parent(b.x + o.x, b.y + o.y);
            g[4] = parent(b.x - o.x, b.y);
            g[5] = parent(b.x, b.y - o.y);
            n = 6u;
        }
        for (var i = 0u; i < n; i++) { lean += g[i]; }
        lean = lean / f32(n);
        for (var i = 0u; i < n; i++) {
            let v = g[i];
            // Neighbours mostly say the same thing; ask only once.
            var known = all(abs(v) < vec2<f32>(s.close));
            for (var j = 0u; j < i; j++) { known = known || all(abs(v - g[j]) < vec2<f32>(s.close)); }
            if (known) { continue; }
            let c0 = cost(v);
            let k = c0 + s.pull * s.noise * min(length(v - lean), 4.0);
            if (k < low) { low = k; best = v; before = c0; settled = s.same == 1u && s.grow == 1.0 && i == 4u; }
        }
    }
    if (settled) {
        // Its own answer from the last round is still the best one, and it was exact already.
        textureStore(outp, vec2<i32>(id.xy), me, textureLoad(guess, vec2<i32>(id.xy), pair.w, 0));
        return;
    }
    // Slide to the exact place.
    var hxx = 0.0; var hxy = 0.0; var hyy = 0.0; var sx = 0.0; var sy = 0.0;
    for (var j = 0u; j < 8u; j++) {
        for (var i = 0u; i < 8u; i++) {
            let k = at + j * 22u + i;
            let x = 0.5 * (win[k + 1u] - win[k - 1u]);
            let y = 0.5 * (win[k + 22u] - win[k - 22u]);
            hxx += x * x; hxy += x * y; hyy += y * y; sx += x; sy += y;
        }
    }
    hxx -= sx * sx / 64.0; hxy -= sx * sy / 64.0; hyy -= sy * sy / 64.0;
    let soft = 64.0 * (0.35 * s.noise * s.noise + 1e-6);
    let det = (hxx + soft) * (hyy + soft) - hxy * hxy;
    let start = best;
    var v = start;
    for (var t = 0u; t < s.turns; t++) {
        var bx = 0.0; var by = 0.0; var m = 0.0;
        for (var j = 0u; j < 8u; j++) {
            for (var i = 0u; i < 8u; i++) {
                let k = at + j * 22u + i;
                let e = clamp(other(corner + vec2<f32>(f32(i), f32(j)) + v) - win[k], -most_(), most_());
                bx += 0.5 * (win[k + 1u] - win[k - 1u]) * e;
                by += 0.5 * (win[k + 22u] - win[k - 22u]) * e;
                m += e;
            }
        }
        bx -= sx * m / 64.0;
        by -= sy * m / 64.0;
        let d = vec2<f32>((hyy + soft) * bx - hxy * by, (hxx + soft) * by - hxy * bx) / det;
        let l = length(d);
        v -= d * min(1.0, 1.0 / max(l, 1e-6));
        if (l < 0.01) { break; }
    }
    let after = cost(v);
    if (after > before + 0.02 * s.noise || any(abs(v - start) > vec2<f32>(2.5))) { v = start; }
    textureStore(outp, vec2<i32>(id.xy), me, vec4<f32>(v, min(after, before), sqrt(max(min(hxx, hyy), 0.0) / 64.0)));
}
