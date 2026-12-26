// Shared by every program. Pictures hold brightness in x (0 = black, 1 = white), colour differences in
// y and z (around 0), and in w how much a sample can be trusted (1 = really on the tape, 0 = made up).

const PI = 3.14159265;

fn sq(a: f32) -> f32 { return a * a; }

// Weights for a smooth curve through four samples (sharper than straight lines).
fn curve(t: f32) -> vec4<f32> {
    let t2 = t * t;
    let t3 = t2 * t;
    return vec4<f32>(-0.5 * t3 + t2 - 0.5 * t, 1.5 * t3 - 2.5 * t2 + 1.0, -1.5 * t3 + 2.0 * t2 + 0.5 * t, 0.5 * t3 - 0.5 * t2);
}
