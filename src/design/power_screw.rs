//! Power screws (spec 6.2-calculators §3): a screw and nut that turn a
//! torque into a thrust (or back). Calculator only: nothing is modelled.
//!
//! Kimball and Barr, *Elements of Machine Design* (1909), §54–55 and §64–67:
//! the thread is an inclined plane of lead `l` wound on the mean diameter
//! `d2`; with the friction factor μ on a square thread (a flank of half angle
//! β presses `sec β` harder: `μ' = μ / cos β`, eq. 11–13) the torque to
//! raise the load `F` is
//! `Tr = F d2/2 · (l + π μ' d2) / (π d2 − μ' l) + μc F dc/2` (eq. 6 / 12, the
//! second term the thrust collar of mean diameter `dc`), to lower it
//! `Tl = F d2/2 · (π μ' d2 − l) / (π d2 + μ' l) + μc F dc/2` (eq. 6'); the
//! efficiency `η = F l / (2π Tr)` (eq. 9); the screw holds its load by itself
//! while `Tl ≥ 0` (eq. 7, without the collar `tan λ ≤ μ'`). Driven backwards
//! (Shift to Rotation) the thread gives `η' = tan(λ − φ') / tan λ`.
//!
//! The core (minor diameter `d3`) carries `σ = 4F / (π d3²)` and the thread's
//! torque `τ = 16 T / (π d3³)`, combined by distortion energy (NASA RP-1123's
//! √(σ² + 3τ²)); the nut's threads bear `p = F / (π d2 h1 z)` over `z = H / P`
//! turns of engaged depth `h1` (§67's crushing check). A long screw in
//! compression is a column (Kimball and Barr §18–20): Euler's
//! `Fcr = m π² E I / L²` (eq. 1, m for the end conditions) and, short of
//! Euler's range, J. B. Johnson's parabola `σcr = Sy (1 − Sy (L/i)² / (4 m π²
//! E))` (eq. 3).
//!
//! Thread sizes: the ISO trapezoidal (ISO 2904) and Acme sizes are widely
//! published single numbers (diameter, pitch); depths follow the profiles'
//! published proportions.
//!
//! Units: mm, N, N·mm, MPa, radians unless a field says degrees.

use std::f64::consts::PI;

/// The thread's profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Profile {
    /// ISO metric trapezoidal, 30° (β = 15°).
    #[default]
    Trapezoidal,
    /// Acme, 29° (β = 14.5°), inch sizes.
    Acme,
    /// Square thread (β = 0).
    Square,
}

impl Profile {
    /// Half the thread angle β, radians.
    pub fn half_angle(self) -> f64 {
        match self {
            Profile::Trapezoidal => 15f64.to_radians(),
            Profile::Acme => 14.5f64.to_radians(),
            Profile::Square => 0.0,
        }
    }

    /// The standard sizes (diameter, pitch) in mm.
    pub fn sizes(self) -> &'static [(f64, f64)] {
        match self {
            Profile::Trapezoidal => TRAPEZOIDAL,
            Profile::Acme => ACME,
            Profile::Square => &[],
        }
    }

    /// Minor diameter of the screw d3 (trapezoidal: d − 2 h3, h3 = P/2 +
    /// ac; Acme: d − P − 2c; square: d − P).
    pub fn minor(self, d: f64, p: f64) -> f64 {
        match self {
            Profile::Trapezoidal => {
                let ac = if p <= 1.5 {
                    0.15
                } else if p <= 5.0 {
                    0.25
                } else if p <= 12.0 {
                    0.5
                } else {
                    1.0
                };
                d - 2.0 * (p / 2.0 + ac)
            }
            Profile::Acme => d - p - 0.508,
            Profile::Square => d - p,
        }
    }

    /// The thread's engaged depth h1 (half the pitch for all three).
    pub fn engaged_depth(self, p: f64) -> f64 {
        p / 2.0
    }
}

/// ISO trapezoidal sizes of the first choice (d, P), mm.
pub const TRAPEZOIDAL: &[(f64, f64)] = &[
    (8.0, 1.5),
    (10.0, 2.0),
    (12.0, 3.0),
    (16.0, 4.0),
    (20.0, 4.0),
    (24.0, 5.0),
    (28.0, 5.0),
    (32.0, 6.0),
    (36.0, 6.0),
    (40.0, 7.0),
    (44.0, 7.0),
    (50.0, 8.0),
    (60.0, 9.0),
    (70.0, 10.0),
    (80.0, 10.0),
    (90.0, 12.0),
    (100.0, 12.0),
];

/// General-purpose Acme sizes (diameter in, threads per inch) in mm.
pub const ACME: &[(f64, f64)] = &[
    (6.35, 25.4 / 16.0),
    (9.525, 25.4 / 12.0),
    (12.7, 25.4 / 10.0),
    (15.875, 25.4 / 8.0),
    (19.05, 25.4 / 6.0),
    (25.4, 25.4 / 5.0),
    (31.75, 25.4 / 5.0),
    (38.1, 25.4 / 4.0),
    (50.8, 25.4 / 4.0),
    (63.5, 25.4 / 3.0),
    (76.2, 25.4 / 2.0),
];

/// How the screw's ends are held (Euler's m).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Ends {
    /// One end fixed, the other free (m = 1/4).
    FixedFree,
    /// Both ends pinned (m = 1).
    #[default]
    Pinned,
    /// One fixed, one pinned (m = 2).
    FixedPinned,
    /// Both fixed (m = 4).
    FixedFixed,
}

impl Ends {
    /// Every case, in the panel's order.
    pub const ALL: [Ends; 4] = [
        Ends::FixedFree,
        Ends::Pinned,
        Ends::FixedPinned,
        Ends::FixedFixed,
    ];

    /// Euler's coefficient m (Kimball and Barr, Table 3).
    pub fn m(self) -> f64 {
        match self {
            Ends::FixedFree => 0.25,
            Ends::Pinned => 1.0,
            Ends::FixedPinned => 2.0,
            Ends::FixedFixed => 4.0,
        }
    }
}

/// Which way the power goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Transmission {
    /// A torque moves the nut.
    #[default]
    RotationToShift,
    /// A thrust turns the screw.
    ShiftToRotation,
}

/// A power screw and its load.
#[derive(Clone, Debug, PartialEq)]
pub struct PowerScrew {
    /// The profile.
    pub profile: Profile,
    /// Nominal (major) diameter d, mm.
    pub d: f64,
    /// Pitch P, mm.
    pub pitch: f64,
    /// Number of starts n (lead = n P).
    pub starts: f64,
    /// Axial force F, N.
    pub force: f64,
    /// A torque applied to the screw, N·mm (0: the torque to raise the load).
    pub torque: f64,
    /// Thread friction factor μ.
    pub friction: f64,
    /// Collar friction factor μc.
    pub collar_friction: f64,
    /// Collar mean diameter dc, mm (0: no collar or a rolling bearing).
    pub collar: f64,
    /// Nut height H, mm.
    pub nut: f64,
    /// Loaded (unsupported) length L, mm.
    pub length: f64,
    /// End conditions.
    pub ends: Ends,
    /// Whether the screw is in compression (buckling checked).
    pub compression: bool,
    /// Which way the power goes.
    pub transmission: Transmission,
    /// Yield strength Sy, MPa.
    pub yield_strength: f64,
    /// Modulus E, MPa.
    pub e: f64,
    /// Allowed thread pressure, MPa.
    pub allowed_pressure: f64,
    /// Required safety.
    pub safety: f64,
}

impl Default for PowerScrew {
    fn default() -> Self {
        PowerScrew {
            profile: Profile::Trapezoidal,
            d: 24.0,
            pitch: 5.0,
            starts: 1.0,
            force: 10_000.0,
            torque: 0.0,
            friction: 0.1,
            collar_friction: 0.1,
            collar: 0.0,
            nut: 40.0,
            length: 400.0,
            ends: Ends::Pinned,
            compression: true,
            transmission: Transmission::RotationToShift,
            yield_strength: 355.0,
            e: 210_000.0,
            allowed_pressure: 10.0,
            safety: 2.0,
        }
    }
}

/// A power screw's results.
#[derive(Clone, Debug, PartialEq)]
pub struct ScrewResult {
    /// Mean (pitch) diameter d2, mm.
    pub d2: f64,
    /// Minor diameter d3, mm.
    pub d3: f64,
    /// Lead l = n P, mm.
    pub lead: f64,
    /// Lead angle λ, rad.
    pub lead_angle: f64,
    /// Friction angle φ' = atan(μ / cos β), rad.
    pub friction_angle: f64,
    /// Torque to raise the load, N·mm (collar included).
    pub raise: f64,
    /// Torque to lower it, N·mm (negative: the load runs down by itself).
    pub lower: f64,
    /// Efficiency of rotation to shift (collar included).
    pub efficiency: f64,
    /// Efficiency of shift to rotation (0: the thread locks).
    pub back_efficiency: f64,
    /// The thread alone holds the load.
    pub self_locking: bool,
    /// The force a torque produces (the typed torque, or `raise`), N.
    pub thrust: f64,
    /// Compressive / tensile stress in the core, MPa.
    pub axial_stress: f64,
    /// Torsional stress in the core, MPa.
    pub torsion: f64,
    /// Reduced stress √(σ² + 3τ²), MPa.
    pub reduced: f64,
    /// Safety against yield Sy / σred.
    pub yield_safety: f64,
    /// Thread pressure in the nut, MPa.
    pub pressure: f64,
    /// Slenderness L / i (i = d3 / 4).
    pub slenderness: f64,
    /// Critical load, N (Euler or Johnson).
    pub critical: f64,
    /// Which formula gave it.
    pub johnson: bool,
    /// Safety against buckling Fcr / F (∞ in tension).
    pub buckling_safety: f64,
    /// The smallest standard size of the profile that passes, (d, P).
    pub smallest: Option<(f64, f64)>,
    /// The yield strength the screw needs (Material Design), MPa.
    pub needed_yield: f64,
}

impl PowerScrew {
    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.d > 0.0 && self.pitch > 0.0 && self.starts >= 1.0) {
            return Err("the diameter, pitch and starts must be positive".into());
        }
        if self.profile.minor(self.d, self.pitch) <= 0.0 {
            return Err("the pitch is too coarse for the diameter".into());
        }
        if !(self.friction >= 0.0 && self.collar_friction >= 0.0 && self.collar >= 0.0) {
            return Err("friction factors and the collar must not be negative".into());
        }
        if !(self.nut > 0.0 && self.length >= 0.0) {
            return Err("the nut height must be positive".into());
        }
        if !(self.yield_strength > 0.0 && self.e > 0.0 && self.safety > 0.0) {
            return Err("Sy, E and the safety must be positive".into());
        }
        Ok(())
    }

    /// The whole calculation.
    pub fn calculate(&self) -> Result<ScrewResult, String> {
        self.validate()?;
        let p = self.pitch;
        let d2 = self.d - p / 2.0;
        let d3 = self.profile.minor(self.d, p);
        let lead = self.starts.round() * p;
        let mu = self.friction / self.profile.half_angle().cos();
        let f = self.force.abs();
        let collar = self.collar_friction * f * self.collar / 2.0;
        let thread_raise = f * d2 / 2.0 * (lead + PI * mu * d2) / (PI * d2 - mu * lead);
        let thread_lower = f * d2 / 2.0 * (PI * mu * d2 - lead) / (PI * d2 + mu * lead);
        let raise = thread_raise + collar;
        let lower = thread_lower + collar;
        let lam = (lead / (PI * d2)).atan();
        let phi = mu.atan();
        let efficiency = if raise > 0.0 {
            f * lead / (2.0 * PI * raise)
        } else {
            1.0
        };
        let back = if lam > phi {
            (lam - phi).tan() / lam.tan()
        } else {
            0.0
        };
        // The torque the core carries: what turns the thread.
        let applied = if self.torque > 0.0 {
            self.torque
        } else {
            raise
        };
        let core_torque = (applied - collar).max(0.0).min(applied);
        let thrust = if thread_raise > 0.0 {
            f * (applied - collar).max(0.0) / thread_raise
        } else {
            0.0
        };
        let a3 = PI * d3 * d3 / 4.0;
        let axial_stress = f / a3;
        let torsion = 16.0 * core_torque / (PI * d3.powi(3));
        let reduced = (axial_stress.powi(2) + 3.0 * torsion.powi(2)).sqrt();
        let turns = self.nut / p;
        let pressure = f / (PI * d2 * self.profile.engaged_depth(p) * turns);
        let (critical, johnson, slenderness) =
            column(d3, self.length, self.ends, self.yield_strength, self.e);
        let buckling_safety = if self.compression && f > 0.0 {
            critical / f
        } else {
            f64::INFINITY
        };
        let yield_safety = if reduced > 0.0 {
            self.yield_strength / reduced
        } else {
            f64::INFINITY
        };
        let smallest = self.profile.sizes().iter().copied().find(|&(d, pp)| {
            let s = PowerScrew {
                d,
                pitch: pp,
                torque: 0.0,
                ..self.clone()
            };
            s.passes_alone()
        });
        Ok(ScrewResult {
            d2,
            d3,
            lead,
            lead_angle: lam,
            friction_angle: phi,
            raise,
            lower,
            efficiency,
            back_efficiency: back,
            self_locking: lam <= phi,
            thrust,
            axial_stress,
            torsion,
            reduced,
            yield_safety,
            pressure,
            slenderness,
            critical,
            johnson,
            buckling_safety,
            smallest,
            needed_yield: reduced * self.safety,
        })
    }

    /// Whether this size passes yield, pressure and buckling (no size search).
    fn passes_alone(&self) -> bool {
        if self.validate().is_err() {
            return false;
        }
        let p = self.pitch;
        let d2 = self.d - p / 2.0;
        let d3 = self.profile.minor(self.d, p);
        let lead = self.starts.round() * p;
        let mu = self.friction / self.profile.half_angle().cos();
        let f = self.force.abs();
        let thread = f * d2 / 2.0 * (lead + PI * mu * d2) / (PI * d2 - mu * lead);
        if thread < 0.0 {
            return false;
        }
        let s = 4.0 * f / (PI * d3 * d3);
        let t = 16.0 * thread / (PI * d3.powi(3));
        let red = (s * s + 3.0 * t * t).sqrt();
        let pressure = f / (PI * d2 * self.profile.engaged_depth(p) * self.nut / p);
        let (crit, ..) = column(d3, self.length, self.ends, self.yield_strength, self.e);
        red * self.safety <= self.yield_strength
            && pressure <= self.allowed_pressure
            && (!self.compression || f == 0.0 || crit >= self.safety * f)
    }
}

/// The critical load of a round column of diameter `d` and length `l`
/// (Euler, or Johnson's parabola short of the tangency point), whether
/// Johnson's formula gave it, and the slenderness l / i.
pub fn column(d: f64, l: f64, ends: Ends, sy: f64, e: f64) -> (f64, bool, f64) {
    let area = PI * d * d / 4.0;
    let i = d / 4.0;
    let s = l / i;
    let m = ends.m();
    if s <= 0.0 {
        return (sy * area, true, 0.0);
    }
    let tangency = (2.0 * m * PI * PI * e / sy).sqrt();
    if s >= tangency {
        (m * PI * PI * e * area / (s * s), false, s)
    } else {
        (
            sy * (1.0 - sy * s * s / (4.0 * m * PI * PI * e)) * area,
            true,
            s,
        )
    }
}

/// `x > 0`, false for NaN (so `!positive(x)` refuses NaN too).
fn positive(x: f64) -> bool {
    x > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1e-12)
    }

    /// Kimball and Barr §67's water-gate screw: square thread 1.5 in × 0.2
    /// in (mean 1.4, root 1.3), μ = 0.15 at the thread and at a collar of
    /// radius 0.7 in, 6 000 lb: efficiency "about 13 per cent".
    #[test]
    fn kimball_barr_gate_screw() {
        let s = PowerScrew {
            profile: Profile::Square,
            d: 1.5,
            pitch: 0.2,
            force: 6_000.0,
            friction: 0.15,
            collar_friction: 0.15,
            collar: 1.4,
            nut: 3.0,
            length: 0.0,
            yield_strength: 30_000.0,
            e: 30.0e6,
            allowed_pressure: 1.0e9,
            ..PowerScrew::default()
        };
        let r = s.calculate().unwrap();
        assert!(close(r.d2, 1.4, 1e-12) && close(r.d3, 1.3, 1e-12));
        assert!(close(r.efficiency, 0.13, 0.02), "{}", r.efficiency);
        // Their lead angle: tan λ = 0.2 / (π 1.4) = 0.046 (2°40').
        assert!(close(r.lead_angle.tan(), 0.0455, 0.01));
        // The collar: μ W r = 0.15 · 6000 · 0.7 = 630 in·lb.
        let thread_only = PowerScrew {
            collar: 0.0,
            ..s.clone()
        }
        .calculate()
        .unwrap();
        assert!(close(r.raise - thread_only.raise, 630.0, 1e-12));
    }

    /// Kimball and Barr eq. 10: without a collar, a square thread's
    /// efficiency is tan λ (1 − μ tan λ) / (tan λ + μ).
    #[test]
    fn square_thread_efficiency() {
        let s = PowerScrew {
            profile: Profile::Square,
            d: 30.0,
            pitch: 6.0,
            friction: 0.1,
            ..PowerScrew::default()
        };
        let r = s.calculate().unwrap();
        let t = r.lead_angle.tan();
        assert!(close(r.efficiency, t * (1.0 - 0.1 * t) / (t + 0.1), 1e-12));
        assert!(r.self_locking);
        assert!positive(r.lower);
    }

    /// A steep multi-start thread runs back by itself: not self-locking,
    /// lowering needs a negative torque, the back efficiency is positive.
    #[test]
    fn steep_thread_overhauls() {
        let s = PowerScrew {
            starts: 4.0,
            friction: 0.05,
            ..PowerScrew::default()
        };
        let r = s.calculate().unwrap();
        assert!(!r.self_locking && r.lower < 0.0 && r.back_efficiency > 0.0);
    }

    /// Euler for a slender screw, Johnson's parabola meeting it at its
    /// tangency (σ = Sy / 2).
    #[test]
    fn buckling() {
        let (crit, johnson, s) = column(20.0, 2000.0, Ends::Pinned, 355.0, 210_000.0);
        let a = PI * 100.0;
        assert!(!johnson);
        assert!(close(crit, PI * PI * 210_000.0 * a / (s * s), 1e-12));
        let t = (2.0 * PI * PI * 210_000.0 / 355.0f64).sqrt();
        let (cj, j, _) = column(20.0, t * 5.0 * 0.999_999, Ends::Pinned, 355.0, 210_000.0);
        assert!(j && close(cj, 355.0 / 2.0 * a, 1e-5));
    }

    /// The defaults pass and the smallest standard size is no larger.
    #[test]
    fn defaults_pass() {
        let r = PowerScrew::default().calculate().unwrap();
        assert!(r.yield_safety >= 2.0, "{}", r.yield_safety);
        assert!(r.pressure <= 10.0, "{}", r.pressure);
        assert!(r.buckling_safety >= 2.0, "{}", r.buckling_safety);
        let (d, _) = r.smallest.unwrap();
        assert!(d <= 24.0);
    }
}
