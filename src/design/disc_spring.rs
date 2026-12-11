//! Belleville (coned disc) springs, alone or stacked in sets (spec
//! 6.2-design-calculators §3.5d; Inventor: Belleville Spring Generator).
//!
//! Geometry only. The load–deflection relation of a coned disc is not in any
//! source we may use (spec §0): Kimball and Barr (1909) and Machinery's
//! Handbook (1924) do not treat disc springs, the classic analysis (Almen and
//! László, 1936) is not known to be in the public domain, and the DIN 2093 /
//! EN 16983 tables and method are sold. So nothing here computes a force or a
//! stress: the generator builds the disc or the set, stacks it and places it,
//! and its force rows stay off with that reason.
//!
//! A disc's section is taken as a parallelogram with vertical ends (outer
//! edge down, inner edge up), turned about the axis; the set's heights follow
//! from stacking alone: discs nested in parallel add a thickness each, groups
//! face to face in series add their heights.

use super::spring_model::Mesh;
use super::wire_mesh;

/// One disc.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Disc {
    /// Outside diameter De.
    pub outer: f64,
    /// Inside diameter Di.
    pub inner: f64,
    /// Thickness t.
    pub thickness: f64,
    /// Free (unloaded) overall height H0 = h0 + t.
    pub free_height: f64,
}

/// How the discs of a set are stacked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stacking {
    /// Nested the same way round: the force adds, the deflection is one disc's.
    #[default]
    Parallel,
    /// Face to face, each turned against the one before: the deflections add.
    Series,
    /// Nested groups stacked face to face.
    SeriesParallel,
}

impl Stacking {
    /// Every kind, in the panel's order.
    pub const ALL: [Stacking; 3] = [
        Stacking::Parallel,
        Stacking::Series,
        Stacking::SeriesParallel,
    ];
}

/// A set of discs (one disc: one in series, one in parallel).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DiscSet {
    /// The disc.
    pub disc: Disc,
    /// How they are stacked.
    pub stacking: Stacking,
    /// Groups face to face (series).
    pub series: usize,
    /// Discs nested in a group (parallel).
    pub parallel: usize,
}

impl Disc {
    /// The cone's height h0 = H0 − t.
    pub fn cone_height(&self) -> f64 {
        self.free_height - self.thickness
    }

    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.inner > 0.0 && self.outer > self.inner) {
            return Err("the outside diameter must exceed the inside diameter".into());
        }
        if self.thickness.is_nan() || self.thickness <= 0.0 {
            return Err("the thickness must be positive".into());
        }
        if self.thickness >= (self.outer - self.inner) / 2.0 {
            return Err("the thickness must be less than the disc's width".into());
        }
        if self.free_height < self.thickness - 1e-9 {
            return Err("the free height cannot be less than the thickness".into());
        }
        Ok(())
    }

    /// The disc's section in (r, z), counter-clockwise, its cone `h` high
    /// (the outer edge on z = 0).
    pub fn section(&self, h: f64) -> [[f64; 2]; 4] {
        let (ri, ro, t) = (self.inner / 2.0, self.outer / 2.0, self.thickness);
        [[ri, h], [ro, 0.0], [ro, t], [ri, h + t]]
    }

    /// The disc's volume, π (Ro² − Ri²) t (the parallelogram turned).
    pub fn volume(&self) -> f64 {
        std::f64::consts::PI * (self.outer.powi(2) - self.inner.powi(2)) / 4.0 * self.thickness
    }
}

impl DiscSet {
    /// Groups in series.
    pub fn in_series(&self) -> usize {
        match self.stacking {
            Stacking::Parallel => 1,
            _ => self.series.max(1),
        }
    }

    /// Discs nested in each group.
    pub fn in_parallel(&self) -> usize {
        match self.stacking {
            Stacking::Series => 1,
            _ => self.parallel.max(1),
        }
    }

    /// Every disc of the set.
    pub fn count(&self) -> usize {
        self.in_series() * self.in_parallel()
    }

    /// One group's height with each disc's cone `h` high: h + np·t.
    fn group_height(&self, h: f64) -> f64 {
        h + self.in_parallel() as f64 * self.disc.thickness
    }

    /// The set's height with each disc deflected by `s`: ns·(h0 − s + np·t).
    pub fn height(&self, s: f64) -> f64 {
        self.in_series() as f64 * self.group_height(self.disc.cone_height() - s)
    }

    /// The set's free height.
    pub fn free_height(&self) -> f64 {
        self.height(0.0)
    }

    /// Checks the sizes and a deflection `s` of each disc (0 … h0).
    pub fn validate(&self, s: f64) -> Result<(), String> {
        self.disc.validate()?;
        if self.count() > 400 {
            return Err("a set of more than 400 discs".into());
        }
        if s < -1e-9 || s > self.disc.cone_height() + 1e-9 {
            return Err(format!(
                "a disc's deflection must lie between 0 and its cone height {:.3} mm",
                self.disc.cone_height()
            ));
        }
        Ok(())
    }

    /// The model with each disc deflected by `s`: groups face to face from
    /// z = 0 up, each group turned against the one below; `flip` turns the
    /// whole set end for end.
    pub fn mesh(&self, s: f64, flip: bool) -> Result<Mesh, String> {
        self.validate(s)?;
        let h = self.disc.cone_height() - s;
        let gh = self.group_height(h);
        let total = self.height(s);
        let segs = 96;
        let mut parts = Vec::with_capacity(self.count());
        for g in 0..self.in_series() {
            let base = g as f64 * gh;
            let turned = g % 2 == 1;
            for j in 0..self.in_parallel() {
                let off = j as f64 * self.disc.thickness;
                let mut sec: Vec<[f64; 2]> = self
                    .disc
                    .section(h)
                    .iter()
                    .map(|q| {
                        let z = off + q[1];
                        [q[0], if turned { base + gh - z } else { base + z }]
                    })
                    .collect();
                if flip {
                    for q in &mut sec {
                        q[1] = total - q[1];
                    }
                }
                // A mirrored section runs clockwise: turn it back.
                if turned != flip {
                    sec.reverse();
                }
                parts.push(wire_mesh::revolve(&sec, segs)?);
            }
        }
        Ok(wire_mesh::join(parts))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disc() -> Disc {
        Disc {
            outer: 40.0,
            inner: 20.4,
            thickness: 2.0,
            free_height: 3.0,
        }
    }

    /// Heights by stacking: parallel h0 + n t, series ns (h0 + t), both
    /// ns (h0 + np t); each disc's deflection shortens a series by ns·s.
    #[test]
    fn set_heights() {
        let d = disc();
        let set = |stacking, series, parallel| DiscSet {
            disc: d,
            stacking,
            series,
            parallel,
        };
        let p = set(Stacking::Parallel, 4, 3);
        assert_eq!(p.count(), 3);
        assert!((p.free_height() - (1.0 + 6.0)).abs() < 1e-12);
        let s = set(Stacking::Series, 4, 3);
        assert_eq!(s.count(), 4);
        assert!((s.free_height() - 12.0).abs() < 1e-12);
        assert!((s.height(0.5) - 10.0).abs() < 1e-12);
        let b = set(Stacking::SeriesParallel, 4, 2);
        assert_eq!(b.count(), 8);
        assert!((b.free_height() - 4.0 * 5.0).abs() < 1e-12);
        assert!(s.validate(1.5).is_err());
    }

    /// The model: every disc's volume, facing out, from z = 0 to the set's
    /// height, flipped or not.
    #[test]
    fn set_model() {
        for stacking in Stacking::ALL {
            for flip in [false, true] {
                let set = DiscSet {
                    disc: disc(),
                    stacking,
                    series: 3,
                    parallel: 2,
                };
                let m = set.mesh(0.25, flip).unwrap();
                let v = wire_mesh::volume(&m);
                let want = set.count() as f64 * set.disc.volume();
                assert!(
                    v > 0.0 && (v - want).abs() / want < 0.002,
                    "{stacking:?} {flip}: {v} vs {want}"
                );
                let lo = m.0.iter().map(|q| q[2]).fold(f64::MAX, f64::min);
                let hi = m.0.iter().map(|q| q[2]).fold(f64::MIN, f64::max);
                assert!(lo.abs() < 1e-9 && (hi - set.height(0.25)).abs() < 1e-9);
            }
        }
    }

    #[test]
    fn refused_sizes() {
        let d = disc();
        assert!(d.validate().is_ok());
        assert!(Disc { inner: 41.0, ..d }.validate().is_err());
        assert!(
            Disc {
                free_height: 1.0,
                ..d
            }
            .validate()
            .is_err()
        );
        assert!(
            Disc {
                thickness: 12.0,
                ..d
            }
            .validate()
            .is_err()
        );
    }
}
