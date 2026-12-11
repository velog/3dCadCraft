//! Cams: the follower's motion and the cam's profile (spec
//! 6.2-design-calculators §3.9; Inventor's Disc Cam, Linear Cam and
//! Cylindrical Cam generators).
//!
//! **Sources.** The motion laws uniform, harmonic and uniformly accelerated
//! (parabolic) motion are the classic ones of P. Schwamb, A. L. Merrill,
//! *Elements of Mechanism*, John Wiley & Sons, 1904, chapter on cams (public
//! domain: published before 1931; archive.org `elementsofmechan01schw`). The
//! cycloidal law and the 3-4-5 polynomial, the kinematics of the contact
//! (pitch curve, pressure angle, radius of curvature, the envelope of a flat
//! face) and the dynamics of the follower are derived here from first
//! principles — each formula with its derivation in its rustdoc. The Hertz
//! line-contact pressure is that of B. J. Hamrock, W. J. Anderson,
//! *Rolling-Element Bearings*, NASA RP-1105 (1983), rectangular conjunctions
//! (spec §0).
//!
//! Units: mm, radians, N, MPa, s; a linear cam's "angle" is its travel in mm.

use std::f64::consts::PI;

/// A segment's motion law, as a function of the segment's fraction
/// u ∈ [0, 1] normalised to a unit lift: f(0) = 0, f(1) = 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Law {
    /// The follower rests (no lift).
    #[default]
    Dwell,
    /// Uniform (constant velocity) motion: f = u. Its acceleration is
    /// infinite at the ends (a shock; Schwamb and Merrill).
    Uniform,
    /// Simple harmonic motion: f = (1 − cos πu) / 2 (Schwamb and Merrill).
    Harmonic,
    /// Cycloidal motion: f = u − sin(2πu) / (2π): the acceleration
    /// 2π sin 2πu starts and ends at zero (derived: the projection of a
    /// rolling circle's point).
    Cycloidal,
    /// Uniformly accelerated and retarded (parabolic) motion: f = 2u² up to
    /// the middle, 1 − 2(1 − u)² after it (Schwamb and Merrill).
    Parabolic,
    /// The 3-4-5 polynomial f = 10u³ − 15u⁴ + 6u⁵: zero velocity and
    /// acceleration at both ends (derived: the quintic with those six end
    /// conditions).
    Polynomial,
}

/// The laws in the panel's order.
pub const LAWS: [Law; 6] = [
    Law::Dwell,
    Law::Uniform,
    Law::Harmonic,
    Law::Cycloidal,
    Law::Parabolic,
    Law::Polynomial,
];

/// The laws' names in the panel.
pub const LAW_NAMES: &[&str] = &[
    "Dwell",
    "Uniform",
    "Harmonic",
    "Cycloidal",
    "Parabolic",
    "Polynomial 3-4-5",
];

impl Law {
    /// The law at panel index `i`.
    pub fn of(i: usize) -> Law {
        LAWS.get(i).copied().unwrap_or(Law::Dwell)
    }

    /// f(u), f′(u), f″(u) of the unit law (derivatives with respect to u).
    pub fn unit(self, u: f64) -> [f64; 3] {
        let u = u.clamp(0.0, 1.0);
        match self {
            Law::Dwell => [0.0, 0.0, 0.0],
            Law::Uniform => [u, 1.0, 0.0],
            Law::Harmonic => [
                (1.0 - (PI * u).cos()) / 2.0,
                PI / 2.0 * (PI * u).sin(),
                PI * PI / 2.0 * (PI * u).cos(),
            ],
            Law::Cycloidal => [
                u - (2.0 * PI * u).sin() / (2.0 * PI),
                1.0 - (2.0 * PI * u).cos(),
                2.0 * PI * (2.0 * PI * u).sin(),
            ],
            Law::Parabolic => {
                if u < 0.5 {
                    [2.0 * u * u, 4.0 * u, 4.0]
                } else {
                    let w = 1.0 - u;
                    [1.0 - 2.0 * w * w, 4.0 * w, -4.0]
                }
            }
            Law::Polynomial => {
                let (u2, u3) = (u * u, u * u * u);
                [
                    u3 * (10.0 - 15.0 * u + 6.0 * u2),
                    30.0 * u2 * (1.0 - u) * (1.0 - u),
                    60.0 * u * (1.0 - 3.0 * u + 2.0 * u2),
                ]
            }
        }
    }

    /// The largest |f′| and |f″| of the unit law (closed forms: uniform 1 and
    /// the shocks left out, harmonic π/2 and π²/2, cycloidal 2 and 2π,
    /// parabolic 2 and 4, 3-4-5 15/8 and 10/√3).
    pub fn peaks(self) -> (f64, f64) {
        match self {
            Law::Dwell => (0.0, 0.0),
            Law::Uniform => (1.0, 0.0),
            Law::Harmonic => (PI / 2.0, PI * PI / 2.0),
            Law::Cycloidal => (2.0, 2.0 * PI),
            Law::Parabolic => (2.0, 4.0),
            Law::Polynomial => (1.875, 10.0 / 3f64.sqrt()),
        }
    }
}

/// One segment of the motion diagram: its law, its span (an angle in
/// radians, a linear cam's travel in mm) and its lift (mm; negative: a
/// return; a dwell's is ignored).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Segment {
    /// The motion law.
    pub law: Law,
    /// The span.
    pub span: f64,
    /// The lift.
    pub lift: f64,
}

/// The follower's displacement s, velocity s′ = ds/dx and acceleration
/// s″ = d²s/dx² at a place x of the cam (x an angle or a travel).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Kin {
    /// Displacement, mm.
    pub s: f64,
    /// ds/dx (mm/rad, or mm/mm).
    pub v: f64,
    /// d²s/dx².
    pub a: f64,
}

/// The motion diagram: segments one after another from x = 0.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Motion {
    /// The segments.
    pub segments: Vec<Segment>,
}

impl Motion {
    /// The total span.
    pub fn total(&self) -> f64 {
        self.segments.iter().map(|s| s.span).sum()
    }

    /// The displacement at the end of the diagram (the lifts' sum).
    pub fn end_lift(&self) -> f64 {
        self.segments
            .iter()
            .filter(|s| s.law != Law::Dwell)
            .map(|s| s.lift)
            .sum()
    }

    /// Checks the diagram: positive spans; a closed one (a disc or
    /// cylindrical cam) must come back to where it started and span a turn.
    pub fn validate(&self, closed: bool) -> Result<(), String> {
        if self.segments.is_empty() {
            return Err("the motion has no segments".into());
        }
        for (i, s) in self.segments.iter().enumerate() {
            if !positive(s.span) || !s.span.is_finite() || !s.lift.is_finite() {
                return Err(format!("segment {}: its span must be positive", i + 1));
            }
        }
        if closed {
            let t = self.total();
            if (t - 2.0 * PI).abs() > 1e-6 {
                return Err(format!(
                    "the segments span {:.2}°: they must make 360°",
                    t.to_degrees()
                ));
            }
            let e = self.end_lift();
            if e.abs() > 1e-6 {
                return Err(format!(
                    "the lifts add up to {e:.3} mm: the follower must come back to the base circle"
                ));
            }
        }
        Ok(())
    }

    /// s, s′, s″ at `x` (a closed diagram repeats; an open one holds its
    /// ends outside its span).
    pub fn at(&self, x: f64, closed: bool) -> Kin {
        let total = self.total();
        let x = if closed && total > 0.0 {
            x.rem_euclid(total)
        } else {
            x.clamp(0.0, total.max(0.0))
        };
        let mut start = 0.0;
        let mut base = 0.0;
        let n = self.segments.len();
        for (i, seg) in self.segments.iter().enumerate() {
            let end = start + seg.span;
            if x <= end || i + 1 == n {
                if seg.law == Law::Dwell || seg.span <= 0.0 {
                    return Kin {
                        s: base,
                        v: 0.0,
                        a: 0.0,
                    };
                }
                let u = (x - start) / seg.span;
                let [f, f1, f2] = seg.law.unit(u);
                return Kin {
                    s: base + seg.lift * f,
                    v: seg.lift * f1 / seg.span,
                    a: seg.lift * f2 / (seg.span * seg.span),
                };
            }
            if seg.law != Law::Dwell {
                base += seg.lift;
            }
            start = end;
        }
        Kin::default()
    }

    /// The lowest and highest displacement.
    pub fn range(&self) -> (f64, f64) {
        let mut s = 0.0;
        let (mut lo, mut hi) = (0.0f64, 0.0f64);
        for seg in &self.segments {
            if seg.law != Law::Dwell {
                s += seg.lift;
            }
            lo = lo.min(s);
            hi = hi.max(s);
        }
        (lo, hi)
    }

    /// The largest |s′| and |s″| over the segments, from the laws' peaks
    /// (exact: each law's own maximum scaled by lift / span and
    /// lift / span²).
    pub fn peaks(&self) -> (f64, f64) {
        let mut v: f64 = 0.0;
        let mut a: f64 = 0.0;
        for s in &self.segments {
            let (pv, pa) = s.law.peaks();
            v = v.max((s.lift * pv / s.span).abs());
            a = a.max((s.lift * pa / (s.span * s.span)).abs());
        }
        (v, a)
    }

    /// Segments whose law ends with a jump in velocity or acceleration at a
    /// joint with its neighbour (uniform motion: an infinite acceleration;
    /// harmonic or parabolic next to a dwell: a jump in acceleration). One
    /// index per joint (the segment that starts there).
    pub fn shocks(&self, closed: bool) -> Vec<usize> {
        let n = self.segments.len();
        let mut out = Vec::new();
        for i in 0..n {
            if !closed && i == 0 {
                continue;
            }
            let prev = self.segments[(i + n - 1) % n];
            let next = self.segments[i];
            let end = |s: &Segment, at_end: bool| -> [f64; 2] {
                if s.law == Law::Dwell {
                    return [0.0, 0.0];
                }
                let [_, f1, f2] = s.law.unit(if at_end { 1.0 } else { 0.0 });
                [s.lift * f1 / s.span, s.lift * f2 / (s.span * s.span)]
            };
            let (a, b) = (end(&prev, true), end(&next, false));
            let scale = 1e-6 * (1.0 + a[0].abs() + b[0].abs() + a[1].abs() + b[1].abs());
            if (a[0] - b[0]).abs() > scale || (a[1] - b[1]).abs() > scale {
                out.push(i);
            }
        }
        out
    }
}

/// The follower of a cam.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Follower {
    /// A roller of radius `r` (mm).
    Roller {
        /// Its radius.
        r: f64,
    },
    /// A flat face square to its motion.
    Flat,
    /// A knife edge (Inventor's sliding follower): a roller of radius 0.
    Knife,
}

impl Follower {
    /// The roller's radius (0 for a knife edge or a flat face).
    pub fn radius(self) -> f64 {
        match self {
            Follower::Roller { r } => r,
            _ => 0.0,
        }
    }
}

/// A plate (disc) cam turning counter-clockwise about its Z axis with a
/// translating follower along its +Y side (at turn θ = 0), offset `offset`
/// along +X.
#[derive(Clone, Debug, PartialEq)]
pub struct DiscCam {
    /// The base circle's radius: the cam's smallest radius (mm).
    pub base: f64,
    /// The follower's offset from the cam's centre (mm; a flat face has none).
    pub offset: f64,
    /// The follower.
    pub follower: Follower,
    /// The motion over one turn.
    pub motion: Motion,
}

/// One point of a cam's layout.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CamPoint {
    /// The place on the cam (angle or travel).
    pub x: f64,
    /// The follower's motion there.
    pub kin: Kin,
    /// The contact point on the profile, in the cam's coordinates.
    pub contact: [f64; 2],
    /// The pitch point (the roller's centre), in the cam's coordinates.
    pub pitch: [f64; 2],
    /// The pressure angle (radians, signed).
    pub pressure: f64,
    /// The profile's radius of curvature there (positive: convex; infinite
    /// for a straight piece).
    pub rho: f64,
}

/// The checks of a cam's layout.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Checks {
    /// The largest |pressure angle| (radians) and where.
    pub max_pressure: (f64, f64),
    /// The smallest convex radius of curvature of the profile (mm; infinite
    /// when the profile has no convex piece) and where.
    pub min_rho: (f64, f64),
    /// The smallest radius of curvature of the pitch curve's convex pieces.
    pub min_pitch_rho: f64,
    /// The profile cusps or loops (undercut).
    pub undercut: bool,
    /// A flat face: the face width the contact needs (2 · max |s′|).
    pub face_needed: f64,
}

impl DiscCam {
    /// The prime circle's radius: base + roller.
    pub fn prime(&self) -> f64 {
        self.base + self.follower.radius()
    }

    /// Checks the inputs.
    pub fn validate(&self) -> Result<(), String> {
        self.motion.validate(true)?;
        if !positive(self.base) {
            return Err("the base radius must be positive".into());
        }
        let (lo, _) = self.motion.range();
        if lo < -1e-9 {
            return Err(format!(
                "the follower goes {:.3} mm below the base circle: start the motion with a rise",
                -lo
            ));
        }
        if let Follower::Roller { r } = self.follower
            && !positive(r)
        {
            return Err("the roller's radius must be positive".into());
        }
        if self.follower != Follower::Flat && self.offset.abs() >= self.prime() {
            return Err("the offset must be smaller than the prime circle's radius".into());
        }
        Ok(())
    }

    /// The layout at turn θ.
    ///
    /// Derivation (ours). The follower's pitch point stands, fixed, at
    /// P = (e, d0 + s) with d0 = √(rp² − e²); the cam turns by θ, so the
    /// point in the cam's coordinates is q = R(−θ)·P. Its tangent is
    /// dq/dθ = R(−θ)·v with v = (d0 + s, s′ − e), and d²q/dθ² = R(−θ)·w with
    /// w = (2s′ − e, s″ − d0 − s). The pressure angle (between the contact
    /// normal and the follower's motion) is tan φ = (s′ − e) / (d0 + s); the
    /// pitch curve's radius of curvature ρp = |v|³ / (v × w) taken positive
    /// where it is convex, and the profile's is ρp − rr (a roller), ρp (a
    /// knife). Contact = P − rr·J·v / |v| (J turns by +90°), turned by
    /// R(−θ). A flat face at y = rb + s touches the envelope where x = s′
    /// (∂/∂θ of the family's equation), with ρ = rb + s + s″ and no
    /// pressure angle.
    pub fn point(&self, theta: f64) -> CamPoint {
        let k = self.motion.at(theta, true);
        let (c, sn) = (theta.cos(), theta.sin());
        // R(−θ)·(x, y)
        let turn = |x: f64, y: f64| [c * x + sn * y, -sn * x + c * y];
        match self.follower {
            Follower::Flat => {
                let h = self.base + k.s;
                let cp = [k.v, h];
                CamPoint {
                    x: theta,
                    kin: k,
                    contact: turn(cp[0], cp[1]),
                    pitch: turn(0.0, h),
                    pressure: 0.0,
                    rho: self.base + k.s + k.a,
                }
            }
            _ => {
                let rr = self.follower.radius();
                let e = self.offset;
                let d0 = (self.prime().powi(2) - e * e).max(0.0).sqrt();
                let p = [e, d0 + k.s];
                let v = [d0 + k.s, k.v - e];
                let w = [2.0 * k.v - e, k.a - d0 - k.s];
                let len = v[0].hypot(v[1]).max(1e-12);
                let cross = v[0] * w[1] - v[1] * w[0];
                // Clockwise in the cam's frame: convex where cross < 0.
                let rho_p = if cross.abs() < 1e-15 {
                    f64::INFINITY
                } else {
                    -len.powi(3) / cross
                };
                let n = [-v[1] / len, v[0] / len];
                let cp = [p[0] - rr * n[0], p[1] - rr * n[1]];
                CamPoint {
                    x: theta,
                    kin: k,
                    contact: turn(cp[0], cp[1]),
                    pitch: turn(p[0], p[1]),
                    pressure: (k.v - e).atan2(d0 + k.s),
                    rho: rho_p - rr,
                }
            }
        }
    }

    /// The layout at `n` equal steps of a turn.
    pub fn points(&self, n: usize) -> Vec<CamPoint> {
        let n = n.max(8);
        (0..n)
            .map(|i| self.point(2.0 * PI * i as f64 / n as f64))
            .collect()
    }

    /// The checks over `n` steps (720 is fine for any practical cam).
    pub fn checks(&self, n: usize) -> Checks {
        let pts = self.points(n);
        let rr = self.follower.radius();
        let mut ch = Checks {
            min_rho: (f64::INFINITY, 0.0),
            min_pitch_rho: f64::INFINITY,
            ..Default::default()
        };
        for p in &pts {
            if p.pressure.abs() > ch.max_pressure.0 {
                ch.max_pressure = (p.pressure.abs(), p.x);
            }
            let rho_p = p.rho + rr;
            if rho_p > 0.0 {
                ch.min_pitch_rho = ch.min_pitch_rho.min(rho_p);
                if p.rho < ch.min_rho.0 {
                    ch.min_rho = (p.rho, p.x);
                }
            }
            ch.face_needed = ch.face_needed.max(2.0 * p.kin.v.abs());
        }
        ch.undercut = match self.follower {
            Follower::Flat => pts.iter().any(|p| p.rho <= 0.0),
            // A convex piece of the pitch curve sharper than the roller.
            _ => ch.min_pitch_rho <= rr + 1e-9,
        };
        ch
    }
}

/// A linear (translating) cam: a bar moving along its X under a follower
/// that moves along its Y; the bar's working edge is `base` above its X
/// axis where the follower rests (s = 0).
#[derive(Clone, Debug, PartialEq)]
pub struct LinearCam {
    /// The working edge's height at s = 0 (mm, above the bar's bottom).
    pub base: f64,
    /// The follower.
    pub follower: Follower,
    /// The motion over the bar's length (spans in mm).
    pub motion: Motion,
}

impl LinearCam {
    /// Checks the inputs.
    pub fn validate(&self) -> Result<(), String> {
        self.motion.validate(false)?;
        let (lo, _) = self.motion.range();
        if self.base + lo <= 0.0 {
            return Err(
                "the working edge runs below the bar's bottom: raise the base height".into(),
            );
        }
        if let Follower::Roller { r } = self.follower
            && !positive(r)
        {
            return Err("the roller's radius must be positive".into());
        }
        Ok(())
    }

    /// The layout at travel `x` (mm): the pitch curve y = base + rr + s(x);
    /// tan φ = s′; the pitch curve's curvature s″ / (1 + s′²)^{3/2} (plane
    /// geometry of a graph), the profile's radius ρp − rr where the edge is
    /// convex (s″ < 0); the contact = the pitch point less rr along the
    /// normal (−s′, 1) / √(1 + s′²). A flat face touches at the point of the
    /// edge under it, ρ = 1 / |s″|.
    pub fn point(&self, x: f64) -> CamPoint {
        let k = self.motion.at(x, false);
        let rr = self.follower.radius();
        let y = self.base + rr + k.s;
        let q = (1.0 + k.v * k.v).sqrt();
        let rho_p = if k.a.abs() < 1e-15 {
            f64::INFINITY
        } else {
            -q.powi(3) / k.a
        };
        match self.follower {
            Follower::Flat => CamPoint {
                x,
                kin: k,
                contact: [x, self.base + k.s],
                pitch: [x, self.base + k.s],
                pressure: 0.0,
                rho: rho_p,
            },
            _ => CamPoint {
                x,
                kin: k,
                contact: [x + rr * k.v / q, y - rr / q],
                pitch: [x, y],
                pressure: k.v.atan(),
                rho: rho_p - rr,
            },
        }
    }

    /// The layout at `n + 1` equal steps over the bar.
    pub fn points(&self, n: usize) -> Vec<CamPoint> {
        let n = n.max(8);
        let l = self.motion.total();
        (0..=n)
            .map(|i| self.point(l * i as f64 / n as f64))
            .collect()
    }

    /// The checks.
    pub fn checks(&self, n: usize) -> Checks {
        let rr = self.follower.radius();
        let mut ch = Checks {
            min_rho: (f64::INFINITY, 0.0),
            min_pitch_rho: f64::INFINITY,
            ..Default::default()
        };
        for p in self.points(n) {
            if p.pressure.abs() > ch.max_pressure.0 {
                ch.max_pressure = (p.pressure.abs(), p.x);
            }
            let rho_p = p.rho + rr;
            if rho_p > 0.0 && rho_p.is_finite() {
                ch.min_pitch_rho = ch.min_pitch_rho.min(rho_p);
                if p.rho < ch.min_rho.0 {
                    ch.min_rho = (p.rho, p.x);
                }
            }
        }
        ch.undercut = match self.follower {
            // A flat face cannot follow a hollow (concave) edge narrower
            // than itself; the edge's own cusps need s″ → ∞, which the laws
            // here never reach.
            Follower::Flat => false,
            _ => ch.min_pitch_rho <= rr + 1e-9,
        };
        ch
    }
}

/// A cylindrical (barrel) cam: a groove round a cylinder of radius `radius`
/// guides a roller whose axis is radial; the follower moves along the
/// cylinder's axis by s(θ) as the cylinder turns.
#[derive(Clone, Debug, PartialEq)]
pub struct CylindricalCam {
    /// The cylinder's outside radius (mm).
    pub radius: f64,
    /// The groove's depth (mm).
    pub depth: f64,
    /// The roller's radius = half the groove's width (mm).
    pub roller: f64,
    /// The groove's middle at s = 0, from the cylinder's start face (mm).
    pub start: f64,
    /// The cylinder's length (mm).
    pub length: f64,
    /// The motion over one turn.
    pub motion: Motion,
}

impl CylindricalCam {
    /// The radius the pressure angle is read at: the groove's mean radius.
    pub fn mean(&self) -> f64 {
        self.radius - self.depth / 2.0
    }

    /// Checks the inputs.
    pub fn validate(&self) -> Result<(), String> {
        self.motion.validate(true)?;
        if !(self.radius > 0.0 && self.depth > 0.0 && self.roller > 0.0) {
            return Err("the radius, the groove's depth and the roller must be positive".into());
        }
        if self.depth >= self.radius * 0.8 {
            return Err("the groove is too deep for the cylinder".into());
        }
        let (lo, hi) = self.motion.range();
        if self.start + lo - self.roller < 1.0 || self.start + hi + self.roller > self.length - 1.0
        {
            return Err(format!(
                "the groove runs off the cylinder: it needs {:.1} … {:.1} mm of a {:.1} mm length",
                self.start + lo - self.roller,
                self.start + hi + self.roller,
                self.length
            ));
        }
        Ok(())
    }

    /// The layout at turn θ on radius `r` (developed: the groove's middle at
    /// arc length r·θ, axial place start + s). tan φ = s′ / r (the developed
    /// groove's slope, plane geometry); the groove's middle line's radius of
    /// curvature in the development (1 + (s′/r)²)^{3/2} / |s″ / r²|.
    pub fn point_at(&self, theta: f64, r: f64) -> CamPoint {
        let k = self.motion.at(theta, true);
        let slope = k.v / r;
        let curv = k.a / (r * r);
        let rho = if curv.abs() < 1e-15 {
            f64::INFINITY
        } else {
            (1.0 + slope * slope).powf(1.5) / curv.abs()
        };
        CamPoint {
            x: theta,
            kin: k,
            contact: [r * theta, self.start + k.s],
            pitch: [r * theta, self.start + k.s],
            pressure: slope.atan(),
            rho,
        }
    }

    /// The checks on the mean radius (the outside radius has the smaller
    /// pressure angle, the groove's floor the larger: both are reported by
    /// [`CylindricalCam::pressure_at_floor`]).
    pub fn checks(&self, n: usize) -> Checks {
        let n = n.max(8);
        let mut ch = Checks {
            min_rho: (f64::INFINITY, 0.0),
            min_pitch_rho: f64::INFINITY,
            ..Default::default()
        };
        for i in 0..n {
            let p = self.point_at(2.0 * PI * i as f64 / n as f64, self.mean());
            if p.pressure.abs() > ch.max_pressure.0 {
                ch.max_pressure = (p.pressure.abs(), p.x);
            }
            if p.rho < ch.min_rho.0 {
                ch.min_rho = (p.rho, p.x);
            }
        }
        ch.min_pitch_rho = ch.min_rho.0;
        // The groove's middle turning sharper than the roller: its walls
        // cross (in the development).
        ch.undercut = ch.min_rho.0 <= self.roller;
        ch
    }

    /// The largest pressure angle at the groove's floor (radians).
    pub fn pressure_at_floor(&self) -> f64 {
        let (v, _) = self.motion.peaks();
        (v / (self.radius - self.depth)).atan()
    }
}

/// The loads on a cam and its follower (the Calculation tab).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CamLoad {
    /// Turns per minute (a linear cam: its speed in mm/s).
    pub speed: f64,
    /// The follower's moving mass (kg).
    pub mass: f64,
    /// The return spring's rate (N/mm; 0: none, e.g. a grooved cam).
    pub spring_rate: f64,
    /// The spring's force at s = 0 (N).
    pub preload: f64,
    /// A constant working force against the follower's motion (N).
    pub working: f64,
    /// The width in contact (mm).
    pub width: f64,
    /// Young's modulus of cam and follower (MPa).
    pub modulus: f64,
    /// Poisson's ratio of both.
    pub poisson: f64,
}

/// The forces of one place of the cam.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Force {
    /// The place (angle or travel).
    pub x: f64,
    /// The force along the follower's motion pressing it on the cam (N).
    pub along: f64,
    /// The normal force on the contact (N).
    pub normal: f64,
    /// The torque on the cam shaft (N·mm; a linear cam: the force driving
    /// the bar, N).
    pub torque: f64,
    /// The Hertz contact pressure (MPa).
    pub pressure: f64,
}

/// The result of the dynamic check.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dynamics {
    /// The follower's largest velocity (mm/s).
    pub v_max: f64,
    /// Its largest acceleration (mm/s²).
    pub a_max: f64,
    /// The largest normal force and where.
    pub normal_max: Force,
    /// The smallest force holding the follower on the cam (negative: it
    /// leaves the cam: the spring is too weak).
    pub along_min: Force,
    /// The largest torque (N·mm) and where.
    pub torque_max: Force,
    /// The largest contact pressure.
    pub pressure_max: Force,
    /// The largest power (W).
    pub power_max: f64,
}

/// E′ of two equal bodies (RP-1105's effective modulus
/// 2 / ((1 − νa²)/Ea + (1 − νb²)/Eb)).
fn effective_modulus(e: f64, nu: f64) -> f64 {
    e / (1.0 - nu * nu)
}

/// The largest Hertz pressure of a line contact (RP-1105, rectangular
/// conjunction): p = √(w′·E′ / (2π·R)), w′ the load per unit length, R the
/// effective radius 1 / (1/ρ1 + 1/ρ2) (a concave surface negative).
pub fn hertz_line(force: f64, width: f64, rho1: f64, rho2: f64, modulus: f64, nu: f64) -> f64 {
    let inv = |r: f64| if r.is_finite() { 1.0 / r } else { 0.0 };
    let k = inv(rho1) + inv(rho2);
    if !positive(k) || !positive(width) || force <= 0.0 {
        return 0.0;
    }
    let r = 1.0 / k;
    let ep = effective_modulus(modulus, nu);
    (force / width * ep / (2.0 * PI * r)).sqrt()
}

/// The forces at each of `points` (a cam's layout), with ω the cam's speed in
/// rad/s (a linear cam: its speed in mm/s, the places being travels).
///
/// Derivation (ours, Newton's second law along the follower's line,
/// friction left out): the cam must push F = m·ẍ + k·s + F0 + Fw along the
/// follower, ẍ = ω²·s″; the contact force lies along the normal, so
/// N = F / cos φ; the power F·ẋ = T·ω gives the torque T = F·s′.
pub fn dynamics(points: &[CamPoint], omega: f64, load: &CamLoad, roller: f64) -> Dynamics {
    let mut d = Dynamics {
        along_min: Force {
            along: f64::INFINITY,
            ..Default::default()
        },
        ..Default::default()
    };
    let m = load.mass / 1000.0; // kg → N·s²/mm
    for p in points {
        let vel = omega * p.kin.v;
        let acc = omega * omega * p.kin.a;
        d.v_max = d.v_max.max(vel.abs());
        d.a_max = d.a_max.max(acc.abs());
        let along = m * acc + load.spring_rate * p.kin.s + load.preload + load.working;
        let c = p.pressure.cos().max(1e-6);
        let normal = along.max(0.0) / c;
        let torque = along * p.kin.v;
        let rho = if p.rho > 0.0 { p.rho } else { f64::INFINITY };
        let rho2 = if roller > 0.0 { roller } else { f64::INFINITY };
        let pressure = hertz_line(normal, load.width, rho, rho2, load.modulus, load.poisson);
        let f = Force {
            x: p.x,
            along,
            normal,
            torque,
            pressure,
        };
        if normal > d.normal_max.normal {
            d.normal_max = f;
        }
        if along < d.along_min.along {
            d.along_min = f;
        }
        if torque.abs() > d.torque_max.torque.abs() {
            d.torque_max = f;
        }
        if pressure > d.pressure_max.pressure {
            d.pressure_max = f;
        }
        // N·mm/s → W.
        d.power_max = d.power_max.max((torque * omega).abs() / 1000.0);
    }
    d
}

/// The rotary speed: rpm → rad/s.
pub fn omega(rpm: f64) -> f64 {
    rpm * 2.0 * PI / 60.0
}

/// True for a number above zero (false for NaN).
pub(crate) fn positive(x: f64) -> bool {
    x > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rise_return(law: Law) -> Motion {
        Motion {
            segments: vec![
                Segment {
                    law,
                    span: 120f64.to_radians(),
                    lift: 20.0,
                },
                Segment {
                    law: Law::Dwell,
                    span: 60f64.to_radians(),
                    lift: 0.0,
                },
                Segment {
                    law,
                    span: 120f64.to_radians(),
                    lift: -20.0,
                },
                Segment {
                    law: Law::Dwell,
                    span: 60f64.to_radians(),
                    lift: 0.0,
                },
            ],
        }
    }

    /// Each law starts at 0 and ends at 1; its numerical derivatives agree
    /// with the closed forms; the peaks are the textbook values (cycloidal
    /// v = 2h/β, a = 2πh/β²; harmonic πh/(2β), π²h/(2β²); 3-4-5 1.875 h/β,
    /// 5.7735 h/β²; parabolic 2h/β, 4h/β²).
    #[test]
    fn laws_and_their_peaks() {
        for law in LAWS {
            if law == Law::Dwell {
                continue;
            }
            assert!(law.unit(0.0)[0].abs() < 1e-12 && (law.unit(1.0)[0] - 1.0).abs() < 1e-12);
            let h = 1e-6;
            let (mut pv, mut pa) = (0.0f64, 0.0f64);
            for i in 1..1000 {
                let u = i as f64 / 1000.0;
                let [f, f1, f2] = law.unit(u);
                let num1 = (law.unit(u + h)[0] - law.unit(u - h)[0]) / (2.0 * h);
                assert!((num1 - f1).abs() < 1e-5, "{law:?} f' at {u}");
                if law != Law::Parabolic || (u - 0.5).abs() > 2e-3 {
                    let num2 = (law.unit(u + h)[1] - law.unit(u - h)[1]) / (2.0 * h);
                    assert!((num2 - f2).abs() < 1e-4, "{law:?} f'' at {u}");
                }
                let _ = f;
                pv = pv.max(f1.abs());
                pa = pa.max(f2.abs());
            }
            let (v, a) = law.peaks();
            assert!((pv - v).abs() < 2e-4, "{law:?} v {pv} vs {v}");
            if law != Law::Uniform {
                assert!((pa - a).abs() < 1e-2 * a, "{law:?} a {pa} vs {a}");
            }
        }
        // Cycloidal rise of 20 mm in 120°: v = 2h/β, a = 2πh/β².
        let m = rise_return(Law::Cycloidal);
        let b = 120f64.to_radians();
        let (v, a) = m.peaks();
        assert!((v - 40.0 / b).abs() < 1e-9);
        assert!((a - 2.0 * PI * 20.0 / (b * b)).abs() < 1e-9);
        let k = m.at(b / 2.0, true);
        assert!((k.s - 10.0).abs() < 1e-9 && (k.v - v).abs() < 1e-9 && k.a.abs() < 1e-9);
        let k = m.at(b / 4.0, true);
        assert!((k.a - a).abs() < 1e-9);
        // The return mirrors the rise; the dwells hold.
        assert!((m.at(150f64.to_radians(), true).s - 20.0).abs() < 1e-12);
        assert!(m.at(350f64.to_radians(), true).s.abs() < 1e-12);
        assert!((m.at(240f64.to_radians(), true).s - 10.0).abs() < 1e-9);
        m.validate(true).unwrap();
        assert!(m.shocks(true).is_empty());
        assert_eq!(rise_return(Law::Harmonic).shocks(true).len(), 4);
        assert_eq!(rise_return(Law::Uniform).shocks(true).len(), 4);
        // An open loop is refused for a disc cam.
        let mut bad = m.clone();
        bad.segments[2].lift = -10.0;
        assert!(bad.validate(true).is_err());
    }

    /// No motion: the profile is the base circle, the pressure angle zero;
    /// the radius of curvature is the base radius for every follower.
    #[test]
    fn a_still_follower_rides_on_the_base_circle() {
        let m = Motion {
            segments: vec![Segment {
                law: Law::Dwell,
                span: 2.0 * PI,
                lift: 0.0,
            }],
        };
        for f in [Follower::Roller { r: 8.0 }, Follower::Flat, Follower::Knife] {
            let c = DiscCam {
                base: 30.0,
                offset: 0.0,
                follower: f,
                motion: m.clone(),
            };
            for p in c.points(36) {
                assert!((p.contact[0].hypot(p.contact[1]) - 30.0).abs() < 1e-9);
                assert!(p.pressure.abs() < 1e-12);
                assert!((p.rho - 30.0).abs() < 1e-9, "{f:?} {}", p.rho);
            }
        }
    }

    /// The roller's pitch curve is the profile offset by the roller: every
    /// contact point lies rr from its pitch point, and on the envelope (the
    /// contact's tangent is square to the line to the roller's centre); the
    /// pressure angle follows tan φ = (s′ − e)/(d0 + s); the radius of
    /// curvature agrees with three neighbouring points' circle.
    #[test]
    fn roller_profile_is_the_envelope() {
        let c = DiscCam {
            base: 30.0,
            offset: 5.0,
            follower: Follower::Roller { r: 8.0 },
            motion: rise_return(Law::Cycloidal),
        };
        c.validate().unwrap();
        let d0 = (38.0f64 * 38.0 - 25.0).sqrt();
        let h = 1e-5;
        for i in 0..72 {
            let t = 2.0 * PI * i as f64 / 72.0;
            let p = c.point(t);
            let d = [p.pitch[0] - p.contact[0], p.pitch[1] - p.contact[1]];
            assert!((d[0].hypot(d[1]) - 8.0).abs() < 1e-9);
            let (a, b) = (c.point(t - h), c.point(t + h));
            let tan = [b.contact[0] - a.contact[0], b.contact[1] - a.contact[1]];
            let dot = (tan[0] * d[0] + tan[1] * d[1]) / tan[0].hypot(tan[1]) / 8.0;
            assert!(dot.abs() < 1e-5, "at {t}: {dot}");
            let want = (p.kin.v - 5.0).atan2(d0 + p.kin.s);
            assert!((p.pressure - want).abs() < 1e-12);
            // Curvature of the pitch curve from three points.
            let (a, b) = (c.point(t - 1e-3).pitch, c.point(t + 1e-3).pitch);
            let m = p.pitch;
            let ab = (b[0] - a[0]).hypot(b[1] - a[1]);
            let am = (m[0] - a[0]).hypot(m[1] - a[1]);
            let mb = (b[0] - m[0]).hypot(b[1] - m[1]);
            let area2 = ((m[0] - a[0]) * (b[1] - a[1]) - (m[1] - a[1]) * (b[0] - a[0])).abs();
            if area2 > 1e-12 {
                let r3 = ab * am * mb / (2.0 * area2);
                assert!(
                    ((p.rho + 8.0).abs() - r3).abs() < 1e-3 * r3.max(1.0),
                    "at {t}: {} vs {r3}",
                    p.rho + 8.0
                );
            }
        }
        let ch = c.checks(720);
        assert!(!ch.undercut);
        assert!(ch.max_pressure.0 > 0.1 && ch.max_pressure.0 < 0.6);
    }

    /// A flat face: the contact lies at x = s′ on the face, the radius of
    /// curvature is rb + s + s″; a small base circle with a fast rise
    /// undercuts (ρ < 0).
    #[test]
    fn flat_follower() {
        let mut c = DiscCam {
            base: 40.0,
            offset: 0.0,
            follower: Follower::Flat,
            motion: rise_return(Law::Harmonic),
        };
        let h = 1e-5;
        for i in 0..72 {
            let t = 2.0 * PI * i as f64 / 72.0 + 0.01;
            let p = c.point(t);
            assert!((p.rho - (40.0 + p.kin.s + p.kin.a)).abs() < 1e-9);
            // The face's line is tangent to the profile there.
            let (a, b) = (c.point(t - h).contact, c.point(t + h).contact);
            let tan = [b[0] - a[0], b[1] - a[1]];
            let face = [t.cos(), -t.sin()];
            let cross = (tan[0] * face[1] - tan[1] * face[0]) / tan[0].hypot(tan[1]);
            assert!(cross.abs() < 1e-5, "at {t}: {cross}");
        }
        assert!(!c.checks(720).undercut);
        c.base = 10.0;
        c.motion = rise_return(Law::Uniform);
        let mut fast = rise_return(Law::Harmonic);
        fast.segments[0].span = 30f64.to_radians();
        fast.segments[1].span = 210f64.to_radians();
        c.motion = fast;
        assert!(c.checks(720).undercut);
    }

    /// A roller larger than the pitch curve's sharpest convex radius
    /// undercuts: with the prime circle held, the pitch curve stays; a
    /// roller just under its sharpest radius fits, one just over it does not.
    #[test]
    fn large_roller_undercuts() {
        let mut m = rise_return(Law::Cycloidal);
        m.segments[0].span = 40f64.to_radians();
        m.segments[1].span = 140f64.to_radians();
        let prime = 30.0;
        let cam = |r: f64| DiscCam {
            base: prime - r,
            offset: 0.0,
            follower: Follower::Roller { r },
            motion: m.clone(),
        };
        let sharpest = cam(1.0).checks(2880).min_pitch_rho;
        assert!(sharpest > 2.0 && sharpest < prime, "{sharpest}");
        assert!(!cam(sharpest - 1.0).checks(2880).undercut);
        assert!(cam(sharpest + 1.0).checks(2880).undercut);
        assert!(cam(sharpest - 1.0).checks(2880).min_rho.0 > 0.0);
    }

    /// Linear and cylindrical cams: the pressure angle is atan of the slope
    /// (developed: s′/r).
    #[test]
    fn linear_and_cylindrical() {
        let m = Motion {
            segments: vec![
                Segment {
                    law: Law::Dwell,
                    span: 20.0,
                    lift: 0.0,
                },
                Segment {
                    law: Law::Cycloidal,
                    span: 80.0,
                    lift: 15.0,
                },
                Segment {
                    law: Law::Dwell,
                    span: 20.0,
                    lift: 0.0,
                },
            ],
        };
        let l = LinearCam {
            base: 20.0,
            follower: Follower::Roller { r: 6.0 },
            motion: m,
        };
        l.validate().unwrap();
        let ch = l.checks(400);
        assert!((ch.max_pressure.0 - (30.0f64 / 80.0).atan()).abs() < 1e-3);
        let p = l.point(60.0);
        assert!((p.pitch[1] - (20.0 + 6.0 + 7.5)).abs() < 1e-9);
        let c = CylindricalCam {
            radius: 40.0,
            depth: 8.0,
            roller: 6.0,
            start: 30.0,
            length: 80.0,
            motion: rise_return(Law::Polynomial),
        };
        c.validate().unwrap();
        let ch = c.checks(720);
        let want = (1.875 * 20.0 / 120f64.to_radians() / 36.0).atan();
        assert!(
            (ch.max_pressure.0 - want).abs() < 1e-4,
            "{}",
            ch.max_pressure.0
        );
        assert!(c.pressure_at_floor() > ch.max_pressure.0);
    }

    /// The dynamics: a follower of 1 kg on a cycloidal rise at 60 rpm feels
    /// m·ω²·s″; a spring holds it; a light spring lets it leave the cam.
    /// Hertz: two equal steel rollers of 10 mm, 1000 N over 10 mm give
    /// √(100·E′/(2π·5)).
    #[test]
    fn forces_and_contact() {
        let c = DiscCam {
            base: 30.0,
            offset: 0.0,
            follower: Follower::Roller { r: 8.0 },
            motion: rise_return(Law::Cycloidal),
        };
        let pts = c.points(720);
        let w = omega(60.0);
        let load = CamLoad {
            speed: 60.0,
            mass: 1.0,
            spring_rate: 2.0,
            preload: 50.0,
            working: 0.0,
            width: 10.0,
            modulus: 206_000.0,
            poisson: 0.3,
        };
        let d = dynamics(&pts, w, &load, 8.0);
        let (v, a) = c.motion.peaks();
        assert!((d.v_max - w * v).abs() < 1e-3 * w * v);
        assert!((d.a_max - w * w * a).abs() < 1e-2 * w * w * a);
        assert!(d.along_min.along > 0.0);
        let mut fast = load;
        fast.preload = 0.0;
        fast.spring_rate = 0.0;
        let d2 = dynamics(&pts, omega(600.0), &fast, 8.0);
        assert!(d2.along_min.along < 0.0);
        let ep = 206_000.0 / (1.0 - 0.09);
        let p = hertz_line(1000.0, 10.0, 10.0, 10.0, 206_000.0, 0.3);
        assert!((p - (100.0 * ep / (2.0 * PI * 5.0)).sqrt()).abs() < 1e-9);
        // The torque's work over a turn is the spring's (zero net: it
        // returns): Σ T dθ ≈ 0 with no working force.
        let sum: f64 = dynamics(&pts, w, &load, 8.0).power_max;
        assert!(sum > 0.0);
        let net: f64 = pts
            .iter()
            .map(|p| (load.spring_rate * p.kin.s + load.preload) * p.kin.v)
            .sum::<f64>()
            * 2.0
            * PI
            / 720.0;
        assert!(net.abs() < 1e-6, "{net}");
    }
}
