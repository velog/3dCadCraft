//! Limits and Fits (spec 6.2-calculators §4): a hole and a shaft tolerance
//! of ISO 286 at a basic size, their limits, the fit's clearance or
//! interference and its kind. The deviations are `drawing::fits` (the
//! widely published ISO 286 numbers the drawings use).

use crate::drawing::fits;

/// The fit's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FitKind {
    /// Always a clearance.
    Clearance,
    /// A clearance or an interference.
    Transition,
    /// Always an interference.
    Interference,
}

impl FitKind {
    /// The kind's name.
    pub fn name(self) -> &'static str {
        match self {
            FitKind::Clearance => "Clearance fit",
            FitKind::Transition => "Transition fit",
            FitKind::Interference => "Interference fit",
        }
    }
}

/// The hole-basis or shaft-basis system.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum System {
    /// The hole is H; the shaft varies.
    #[default]
    HoleBasis,
    /// The shaft is h; the hole varies.
    ShaftBasis,
}

/// A fit's numbers (mm).
#[derive(Clone, Debug, PartialEq)]
pub struct Fit {
    /// Basic size.
    pub size: f64,
    /// Hole code, shaft code.
    pub codes: (String, String),
    /// Hole deviations (ES, EI).
    pub hole: (f64, f64),
    /// Shaft deviations (es, ei).
    pub shaft: (f64, f64),
    /// Largest clearance ES − ei (negative: the smallest interference).
    pub max_clearance: f64,
    /// Smallest clearance EI − es (negative: the largest interference).
    pub min_clearance: f64,
    /// Its kind.
    pub kind: FitKind,
}

impl Fit {
    /// Hole limits (largest, smallest).
    pub fn hole_limits(&self) -> (f64, f64) {
        (self.size + self.hole.0, self.size + self.hole.1)
    }

    /// Shaft limits (largest, smallest).
    pub fn shaft_limits(&self) -> (f64, f64) {
        (self.size + self.shaft.0, self.size + self.shaft.1)
    }

    /// The fit's tolerance (the spread of the clearance) = IT hole + IT shaft.
    pub fn tolerance(&self) -> f64 {
        self.max_clearance - self.min_clearance
    }

    /// The mean clearance (negative: interference).
    pub fn mean(&self) -> f64 {
        (self.max_clearance + self.min_clearance) / 2.0
    }
}

/// The fit of `hole` on `shaft` at `size` (mm).
pub fn fit(size: f64, hole: &str, shaft: &str) -> Result<Fit, String> {
    if !(size > 0.0 && size <= 500.0) {
        return Err("the basic size must lie in (0, 500] mm".into());
    }
    let h = fits::deviations(hole, size)
        .filter(|_| fits::parse(hole).is_some_and(|p| p.2))
        .ok_or_else(|| format!("{hole} is no hole tolerance our ISO 286 table has at Ø{size}"))?;
    let s = fits::deviations(shaft, size)
        .filter(|_| fits::parse(shaft).is_some_and(|p| !p.2))
        .ok_or_else(|| format!("{shaft} is no shaft tolerance our ISO 286 table has at Ø{size}"))?;
    let max_clearance = h.0 - s.1;
    let min_clearance = h.1 - s.0;
    let kind = if min_clearance >= 0.0 {
        FitKind::Clearance
    } else if max_clearance <= 0.0 {
        FitKind::Interference
    } else {
        FitKind::Transition
    };
    Ok(Fit {
        size,
        codes: (hole.to_owned(), shaft.to_owned()),
        hole: h,
        shaft: s,
        max_clearance,
        min_clearance,
        kind,
    })
}

/// The preferred fits of a system (ISO 286-1's usual list), loosest first.
pub fn preferred(system: System) -> &'static [(&'static str, &'static str)] {
    match system {
        System::HoleBasis => &[
            ("H11", "c11"),
            ("H9", "d9"),
            ("H8", "f7"),
            ("H7", "g6"),
            ("H7", "h6"),
            ("H7", "k6"),
            ("H7", "n6"),
            ("H7", "p6"),
            ("H7", "s6"),
            ("H7", "u6"),
        ],
        System::ShaftBasis => &[
            ("C11", "h11"),
            ("D9", "h9"),
            ("F8", "h7"),
            ("G7", "h6"),
            ("H7", "h6"),
            ("K7", "h6"),
            ("N7", "h6"),
            ("P7", "h6"),
        ],
    }
}

/// The preferred fits whose clearance lies within `[lo, hi]` (mm; negative =
/// interference), at `size`.
pub fn fits_within(system: System, size: f64, lo: f64, hi: f64) -> Vec<Fit> {
    preferred(system)
        .iter()
        .filter_map(|(h, s)| fit(size, h, s).ok())
        .filter(|f| f.min_clearance >= lo - 1e-12 && f.max_clearance <= hi + 1e-12)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn um(v: f64) -> i64 {
        (v * 1000.0).round() as i64
    }

    /// H7/g6 on Ø20 (ISO 286: H7 +21/0, g6 −7/−20): clearance 7 … 41 µm.
    #[test]
    fn h7_g6() {
        let f = fit(20.0, "H7", "g6").unwrap();
        assert_eq!((um(f.min_clearance), um(f.max_clearance)), (7, 41));
        assert_eq!(f.kind, FitKind::Clearance);
        assert_eq!(um(f.tolerance()), 34);
        assert_eq!(um(f.hole_limits().0 - 20.0), 21);
    }

    /// H7/k6 on Ø25 is a transition, H7/p6 on Ø40 an interference.
    #[test]
    fn kinds() {
        assert_eq!(fit(25.0, "H7", "k6").unwrap().kind, FitKind::Transition);
        let p = fit(40.0, "H7", "p6").unwrap();
        assert_eq!(p.kind, FitKind::Interference);
        assert_eq!((um(p.min_clearance), um(p.max_clearance)), (-42, -1));
        assert!(fit(20.0, "g6", "H7").is_err());
        assert!(fit(600.0, "H7", "g6").is_err());
    }

    #[test]
    fn within() {
        let f = fits_within(System::HoleBasis, 50.0, 0.0, 0.2);
        assert!(f.iter().all(|f| f.kind == FitKind::Clearance) && !f.is_empty());
    }
}
