// Joins this picture with its neighbours, each as far as it can be believed.
struct S {
    w: u32, h: u32, iw: f32, ih: f32,
    trust: vec4<f32>,
    noise: f32, ease: f32, slack: f32, counted: f32,      // counted: the pictures were joined before and know how many went into them
    part: array<vec4<u32>, 2>,                            // layer of this picture, layer to write, how many pictures at once
}
@group(0) @binding(0) var<uniform> s: S;
@group(0) @binding(1) var pics: texture_2d_array<f32>;
@group(0) @binding(2) var carried: texture_2d_array<f32>;
@group(0) @binding(3) var differ: texture_2d_array<f32>;
@group(0) @binding(4) var outp: texture_storage_2d_array<rgba16float, write>;
@group(0) @binding(5) var smooth_: sampler;
@group(0) @binding(6) var light: texture_2d_array<f32>;

// What both say: the smaller of the two if they agree on the direction, else nothing.
fn both(a: vec4<f32>, b: vec4<f32>) -> vec4<f32> {
    return select(vec4<f32>(0.0), min(abs(a), abs(b)), a * b > vec4<f32>(0.0));
}

@compute @workgroup_size(8, 8)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    if (id.x >= s.w || id.y >= s.h) { return; }
    let i = vec2<i32>(id.xy);
    let q = vec2<f32>(s.iw, s.ih);
    let p = vec2<f32>(id.xy) + 0.5;
    let l = id.z;
    let part = s.part[l];
    let m = textureLoad(pics, i, part.x, 0);
    // How wrong are the neighbours around here, in units of the noise?
    var wrong = vec4<f32>(0.0);
    var says = vec4<f32>(0.0);
    for (var j = -1; j <= 1; j++) {
        let y = clamp(p.y + f32(j), 0.5, f32(s.h) - 0.5);
        let k = select(1.0, 2.0, j == 0);
        for (var x = -1.0; x < 1.5; x += 2.0) {
            wrong += k * textureSampleLevel(differ, smooth_, vec2<f32>(p.x + x, y) * q, l, 0.0);
            says += k * textureSampleLevel(differ, smooth_, vec2<f32>(p.x + x, y) * q, l + part.z, 0.0);
        }
    }
    let off = max((wrong + 0.05 * 4.0) / (says + 0.05) - s.slack, vec4<f32>(0.0));
    // The less is known about this spot, the more a neighbour may be wrong and still be welcome.
    let own = clamp(m.w, 0.01, 8.0);
    // What a neighbour rightly puts between two lines is one line high. Where it is brighter or darker over several
    // lines on end, something else is seen there, or the light changed.
    let x = p.x * q.x;
    let up = both(textureSampleLevel(differ, smooth_, vec2<f32>(x, (p.y - 2.5) * q.y), l + 2u * part.z, 0.0), textureSampleLevel(differ, smooth_, vec2<f32>(x, (p.y - 0.5) * q.y), l + 2u * part.z, 0.0));
    let down = both(textureSampleLevel(differ, smooth_, vec2<f32>(x, (p.y + 0.5) * q.y), l + 2u * part.z, 0.0), textureSampleLevel(differ, smooth_, vec2<f32>(x, (p.y + 2.5) * q.y), l + 2u * part.z, 0.0));
    let far = max(max(up, down) / (1.5 * s.noise + 0.012) - 1.0, vec4<f32>(0.0));
    let agree = exp(-off * own * s.ease - far * far) * s.trust;
    let lit = vec4<f32>(1.0) + textureSampleLevel(light, smooth_, p * q, l, 0.0);
    let add = textureSampleLevel(light, smooth_, p * q, l + part.z, 0.0);
    let va = textureLoad(carried, i, 4u * l, 0) * vec4<f32>(lit.xxx, 1.0) + vec4<f32>(add.x, 0.0, 0.0, 0.0);
    let vb = textureLoad(carried, i, 4u * l + 1u, 0) * vec4<f32>(lit.yyy, 1.0) + vec4<f32>(add.y, 0.0, 0.0, 0.0);
    let vc = textureLoad(carried, i, 4u * l + 2u, 0) * vec4<f32>(lit.zzz, 1.0) + vec4<f32>(add.z, 0.0, 0.0, 0.0);
    let vd = textureLoad(carried, i, 4u * l + 3u, 0) * vec4<f32>(lit.www, 1.0) + vec4<f32>(add.w, 0.0, 0.0, 0.0);
    let has = vec4<f32>(va.w, vb.w, vc.w, vd.w);
    var w0 = own;
    var w = select(agree * max(has, vec4<f32>(0.01)), vec4<f32>(0.0), has < vec4<f32>(-0.5));
    if (s.counted < 0.5) {
        // Where something was really filmed, guesses that say otherwise are dropped.
        let film = agree * smoothstep(vec4<f32>(0.55), vec4<f32>(0.95), has);
        let mine = smoothstep(0.55, 0.95, m.w);
        let t = mine + dot(film, vec4<f32>(1.0));
        if (t > 0.05) {
            let y = vec4<f32>(va.x, vb.x, vc.x, vd.x);
            let r = (mine * m.x + dot(film, y)) / t;
            let k = smoothstep(0.2, 0.8, t) / (3.0 * s.noise * s.noise + 0.00001);
            w0 *= mix(exp(-sq(m.x - r) * k), 1.0, mine);
            w *= mix(exp(-(y - r) * (y - r) * k), vec4<f32>(1.0), smoothstep(vec4<f32>(0.55), vec4<f32>(0.95), has));
        }
    }
    let t = w0 + dot(w, vec4<f32>(1.0));
    let v = (w0 * m.xyz + w.x * va.xyz + w.y * vb.xyz + w.z * vc.xyz + w.w * vd.xyz) / t;
    textureStore(outp, i, part.y, vec4<f32>(v, t));
}
