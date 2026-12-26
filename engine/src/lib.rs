//! Repairs family tapes on any graphics chip.

pub mod clean;
pub mod dates;
pub mod dv;
pub mod finish;
pub mod gpu;
pub mod media;
pub mod plan;
pub mod render;
pub mod repair;
pub mod ring;
pub mod sound;
mod stain;
pub mod survey;
pub mod view;

/// Every program for the graphics chip, by name.
pub const PROGRAMS: &[(&str, &str)] = &[
    ("unpack", include_str!("wgsl/unpack.wgsl")),
    ("along", include_str!("wgsl/along.wgsl")),
    ("even", include_str!("wgsl/even.wgsl")),
    ("bob", include_str!("wgsl/bob.wgsl")),
    ("shrink", include_str!("wgsl/shrink.wgsl")),
    ("motion", include_str!("wgsl/motion.wgsl")),
    ("dense", include_str!("wgsl/dense.wgsl")),
    ("carry", include_str!("wgsl/carry.wgsl")),
    ("light", include_str!("wgsl/light.wgsl")),
    ("spot", include_str!("wgsl/spot.wgsl")),
    ("differ", include_str!("wgsl/differ.wgsl")),
    ("fuse", include_str!("wgsl/fuse.wgsl")),
    ("chain", include_str!("wgsl/chain.wgsl")),
    ("predict", include_str!("wgsl/predict.wgsl")),
    ("lines", include_str!("wgsl/lines.wgsl")),
    ("settle", include_str!("wgsl/settle.wgsl")),
    ("mend", include_str!("wgsl/mend.wgsl")),
    ("tint_across", include_str!("wgsl/tint_across.wgsl")),
    ("tint_fit", include_str!("wgsl/tint_fit.wgsl")),
    ("soften", include_str!("wgsl/soften.wgsl")),
    ("clean", include_str!("wgsl/clean.wgsl")),
    ("edges", include_str!("wgsl/edges.wgsl")),
    ("enlarge", include_str!("wgsl/enlarge.wgsl")),
    ("finish", concat!(include_str!("wgsl/last.wgsl"), include_str!("wgsl/finish.wgsl"))),
    ("show", concat!(include_str!("wgsl/last.wgsl"), include_str!("wgsl/show.wgsl"))),
    ("wipe", include_str!("wgsl/wipe.wgsl")),
    ("pack444", include_str!("wgsl/pack444.wgsl")),
];
