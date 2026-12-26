//! A few pictures kept at hand, each known by its number in the film. They lie on top of each other in one
//! stack, so that a program can look at any of them.

use crate::gpu::{Gpu, Pic};

pub struct Ring {
    /// The whole stack.
    pub all: Pic,
    each: Vec<Pic>,
    holds: Vec<i64>,
    /// Layers that belong to one picture.
    per: u32,
}

impl Ring {
    pub fn new(g: &Gpu, n: usize, per: u32, w: u32, h: u32) -> Self {
        let all = g.pics(w, h, n as u32 * per);
        Self { each: (0..n as u32).map(|i| all.layer(i * per)).collect(), all, holds: vec![i64::MIN; n], per }
    }
    fn slot(&self, p: i64) -> usize {
        p.rem_euclid(self.holds.len() as i64) as usize
    }
    /// The first layer for picture `p`, which replaces the oldest one.
    pub fn put(&mut self, p: i64) -> u32 {
        let i = self.slot(p);
        self.holds[i] = p;
        i as u32 * self.per
    }
    /// Where picture `p` lies.
    pub fn at(&self, p: i64) -> u32 {
        let i = self.slot(p);
        assert_eq!(self.holds[i], p, "picture {p} is no longer (or not yet) at hand");
        i as u32 * self.per
    }
    /// Picture `p` on its own.
    pub fn get(&self, p: i64) -> &Pic {
        self.at(p);
        &self.each[self.slot(p)]
    }
}
