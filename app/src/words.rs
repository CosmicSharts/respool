//! Turning numbers into words a person would use.

pub use restore_engine::media::clock as time;

/// "3 h 20 min", "12 min", "40 s"
pub fn span(seconds: f64) -> String {
    let s = seconds.max(0.);
    if s >= 3600. * 9.5 {
        format!("{} hours", (s / 3600.).round())
    } else if s >= 3600. {
        let m = (s / 60. / 5.).round() as u64 * 5;
        if m % 60 == 0 { format!("{} h", m / 60) } else { format!("{} h {} min", m / 60, m % 60) }
    } else if s >= 90. {
        format!("{} min", (s / 60.).round())
    } else {
        format!("{} s", s.round())
    }
}

pub fn size(b: u64) -> String {
    let g = b as f64 / 1e9;
    if g >= 9.95 {
        format!("{g:.0} GB")
    } else if g >= 0.95 {
        format!("{g:.1} GB")
    } else {
        format!("{:.0} MB", (b as f64 / 1e6).max(1.))
    }
}

pub fn many(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}
