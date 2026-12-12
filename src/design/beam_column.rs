//! Beam and Column Calculator (spec 6.2-design-calculators §3.12; Inventor:
//! Beam and Column Calculator): a straight bar of one section on any number
//! of supports, checked as a **beam** (reactions, shear force, bending
//! moment, slope, deflection and stresses along it) and as a **column**
//! (buckling under an axial load).
//!
//! **Beam.** The bar is solved by the linear Euler–Bernoulli beam solver of
//! Frame Analysis ([`crate::analysis::beam`]): one beam piece between each
//! two neighbouring supports, exact for point loads and uniform loads
//! (its stations come from the statics of each piece, so the results do not
//! depend on the number of divisions). The bar runs along x; its section's
//! height stands along the vertical (y, gravity downwards), its width along
//! the horizontal (z). Stresses at a station (classical strength of
//! materials, e.g. M. Merriman, *Mechanics of Materials*, 10th ed., Wiley
//! 1905, Chapters V and X):
//!
//! * bending `σb = |Mv| / Wx + |Mh| / Wy` (a round section: `√(Mv² + Mh²) / W`),
//! * mean shear `τ = √((Vv / Av)² + (Vh / Ah)²)` over the shear areas,
//! * torsion `τt = |T| / Wt`, tension `σt = N / A`,
//! * reduced stress: distortion energy (Huber–von Mises–Hencky, HMH)
//!   `σred = √((σb + |σt|)² + 3 (τ + τt)²)` or maximum shear (Tresca–Guest)
//!   `σred = √((σb + |σt|)² + 4 (τ + τt)²)` — the forms NASA RP-1123 (S. H.
//!   Loewenthal, *Design of Power-Transmitting Shafts*, 1984, eq. 5–6) gives
//!   for combined bending and shear.
//!
//! **Column.** With `n` the coefficient of the end conditions (Merriman,
//! Art. 78, eq. (78)′: `P = n π² E I / l²` — n = 1/4 fixed and free, 1 both
//! ends round (pinned), 2.05 one fixed one round, 4 both fixed), the
//! effective slenderness `λ = l / (r √n)`, `r = √(Imin / A)`:
//!
//! * Euler (Merriman Art. 78): `σE = π² E / λ²`;
//! * J. B. Johnson's parabola (S. E. Slocum, E. L. Hancock, *Text-Book on the
//!   Strength of Materials*, Ginn 1911, §91: vertex at the elastic limit,
//!   tangent to Euler's curve): `σJ = σy (1 − σy λ² / (4 π² E))` up to
//!   `λc = π √(2 E / σy)`, Euler's beyond;
//! * Rankine (Merriman Art. 80) with Ritter's rational constant (Merriman
//!   Art. 85: `φ = σy / (n π² E)`): `σR = σy / (1 + σy λ² / (π² E))`;
//! * pure pressure: `σP = σy`.
//!
//! Each gives the critical force `Fcr = σ A`, the largest force at the
//! required safety `Fmax = Fcr / k` and the safety `ksc = Fcr / F`. The check
//! is Johnson's below `λc` and Euler's above it (the curve Johnson made to
//! join them), never above pure pressure.
//!
//! Units: mm, N, N·mm, MPa; density kg/m³.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use crate::analysis::beam::{
    Beam, BeamMaterial, BeamSection, Dofs, Load as SolverLoad, Model, Station, V3,
};

use super::G_MM_S2;

/// A support along the beam.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SupportKind {
    /// Holds the beam across and along its axis (Inventor's Fixed Support):
    /// the one support that takes the axial load.
    #[default]
    Fixed,
    /// Holds the beam across only; it slides along the axis (Free Support).
    Free,
    /// Clamps the beam: no displacement, no turn (Inventor's Restraint).
    Restraint,
}

impl SupportKind {
    /// Every kind, in the panel's order.
    pub const ALL: [SupportKind; 3] = [
        SupportKind::Fixed,
        SupportKind::Free,
        SupportKind::Restraint,
    ];

    /// Its name in the panel.
    pub fn label(self) -> &'static str {
        match self {
            SupportKind::Fixed => "Fixed Support",
            SupportKind::Free => "Free Support",
            SupportKind::Restraint => "Restraint",
        }
    }

    fn held(self) -> Dofs {
        match self {
            SupportKind::Fixed => [true, true, true, false, false, false],
            SupportKind::Free => [false, true, true, false, false, false],
            SupportKind::Restraint => [true; 6],
        }
    }
}

/// A support at `x` from the beam's start.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Support {
    /// Where, mm.
    pub x: f64,
    /// Which kind.
    pub kind: SupportKind,
}

/// A load on the beam. Directions across the beam are angles in the
/// section's plane from the horizontal (z) towards the vertical (y): 90° up,
/// 270° down (the way gravity acts).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Load {
    /// A force across the beam at `x`, N.
    Force {
        /// Where.
        x: f64,
        /// Its size.
        force: f64,
        /// Its direction, degrees.
        angle: f64,
    },
    /// A force along the beam at `x`, N (+ pulls towards +x).
    Axial {
        /// Where.
        x: f64,
        /// Its size.
        force: f64,
    },
    /// A uniform load across the beam from `x0` to `x1`, N/mm.
    Continuous {
        /// Start.
        x0: f64,
        /// End.
        x1: f64,
        /// Load per length.
        q: f64,
        /// Its direction, degrees.
        angle: f64,
    },
    /// A bending moment at `x`, N·mm, about the axis square to the beam at
    /// `angle` (0°: about the horizontal axis, bending in the vertical plane;
    /// positive turns counter-clockwise in the side view, x to the right).
    Moment {
        /// Where.
        x: f64,
        /// Its size.
        moment: f64,
        /// Direction of its axis, degrees.
        angle: f64,
    },
    /// A torque about the beam's axis at `x`, N·mm.
    Torque {
        /// Where.
        x: f64,
        /// Its size.
        torque: f64,
    },
}

impl Load {
    /// Every kind's name, in the panel's order.
    pub const KINDS: [&'static str; 5] = [
        "Force",
        "Axial Force",
        "Continuous Load",
        "Bending Moment",
        "Torque",
    ];

    /// The kind's index in [`Load::KINDS`].
    pub fn kind(&self) -> usize {
        match self {
            Load::Force { .. } => 0,
            Load::Axial { .. } => 1,
            Load::Continuous { .. } => 2,
            Load::Moment { .. } => 3,
            Load::Torque { .. } => 4,
        }
    }

    /// A new load of kind `k` at `x` (a continuous load from `x` to `to`).
    pub fn new(k: usize, x: f64, to: f64) -> Load {
        match k {
            1 => Load::Axial { x, force: 1000.0 },
            2 => Load::Continuous {
                x0: x,
                x1: to,
                q: 1.0,
                angle: 270.0,
            },
            3 => Load::Moment {
                x,
                moment: 50_000.0,
                angle: 0.0,
            },
            4 => Load::Torque {
                x,
                torque: 10_000.0,
            },
            _ => Load::Force {
                x,
                force: 1000.0,
                angle: 270.0,
            },
        }
    }

    /// Where it acts (a continuous load: its start).
    pub fn x(&self) -> f64 {
        match *self {
            Load::Force { x, .. }
            | Load::Axial { x, .. }
            | Load::Moment { x, .. }
            | Load::Torque { x, .. } => x,
            Load::Continuous { x0, .. } => x0,
        }
    }

    /// The place, to change.
    pub fn x_mut(&mut self) -> &mut f64 {
        match self {
            Load::Force { x, .. }
            | Load::Axial { x, .. }
            | Load::Moment { x, .. }
            | Load::Torque { x, .. } => x,
            Load::Continuous { x0, .. } => x0,
        }
    }
}

/// The section's numbers the calculation needs (mm², mm⁴, mm³).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SectionNumbers {
    /// Area.
    pub area: f64,
    /// Second moment about the horizontal axis (bending in the vertical plane).
    pub ix: f64,
    /// Second moment about the vertical axis (bending in the horizontal plane).
    pub iy: f64,
    /// Elastic section modulus about the horizontal axis.
    pub wx: f64,
    /// Elastic section modulus about the vertical axis.
    pub wy: f64,
    /// Torsion constant.
    pub j: f64,
    /// Torsional section modulus.
    pub wt: f64,
    /// Shear area along the vertical.
    pub av: f64,
    /// Shear area along the horizontal.
    pub ah: f64,
    /// Height (vertical extent), mm.
    pub height: f64,
    /// Width (horizontal extent), mm.
    pub width: f64,
    /// A round section (bending stresses add as vectors).
    pub round: bool,
}

impl SectionNumbers {
    /// The numbers of a library or typed section (`part::frame`), its height
    /// standing vertical; `flip` turns it a quarter turn (Inventor's Flip
    /// Section: x and y swap).
    pub fn of(s: &crate::part::frame::Section, flip: bool) -> SectionNumbers {
        use crate::part::frame::Shape;
        let p = s.properties();
        let (j, wt, au, av) = s.torsion();
        let (w, h) = s.extent();
        let n = SectionNumbers {
            area: p.area,
            ix: p.ix,
            iy: p.iy,
            wx: p.wx,
            wy: p.wy,
            j,
            wt,
            av,
            ah: au,
            height: h,
            width: w,
            round: matches!(s.shape, Shape::Bar | Shape::Chs),
        };
        if flip { n.flipped() } else { n }
    }

    /// The section turned a quarter turn.
    pub fn flipped(self) -> SectionNumbers {
        SectionNumbers {
            ix: self.iy,
            iy: self.ix,
            wx: self.wy,
            wy: self.wx,
            av: self.ah,
            ah: self.av,
            height: self.width,
            width: self.height,
            ..self
        }
    }

    /// The least radius of gyration, mm.
    pub fn r_min(&self) -> f64 {
        (self.ix.min(self.iy) / self.area).sqrt()
    }

    /// Refuses numbers that make no section.
    pub fn validate(&self) -> Result<(), String> {
        for (v, what) in [
            (self.area, "area"),
            (self.ix, "moment of inertia Ix"),
            (self.iy, "moment of inertia Iy"),
            (self.wx, "section modulus Wx"),
            (self.wy, "section modulus Wy"),
        ] {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("the section's {what} must be positive"));
            }
        }
        Ok(())
    }
}

/// The material's numbers.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Material {
    /// Young's modulus, MPa.
    pub e: f64,
    /// Shear modulus, MPa.
    pub g: f64,
    /// Density, kg/m³.
    pub density: f64,
    /// Yield strength, MPa.
    pub yield_strength: f64,
}

impl Material {
    /// Refuses numbers that make no material.
    pub fn validate(&self) -> Result<(), String> {
        for (v, what) in [
            (self.e, "Young's modulus"),
            (self.g, "shear modulus"),
            (self.yield_strength, "yield strength"),
        ] {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("the material's {what} must be positive"));
            }
        }
        if !(self.density.is_finite() && self.density >= 0.0) {
            return Err("the material's density must not be negative".into());
        }
        Ok(())
    }
}

/// How the reduced (equivalent) stress is formed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reduced {
    /// Distortion energy (Huber–von Mises–Hencky).
    #[default]
    Hmh,
    /// Maximum shear stress (Tresca–Guest).
    Tresca,
}

/// The beam calculation's inputs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BeamInput {
    /// Length, mm.
    pub length: f64,
    /// Section.
    pub section: SectionNumbers,
    /// Material.
    pub material: Material,
    /// Supports.
    pub supports: Vec<Support>,
    /// Loads.
    pub loads: Vec<Load>,
    /// The beam's own weight loads it (Inventor: Use Density).
    pub own_weight: bool,
    /// Stations along the beam for the results and graphs.
    pub divisions: usize,
    /// The reduced stress's criterion.
    pub reduced: Reduced,
}

/// Results at one station along the beam.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BeamStation {
    /// Distance from the start, mm.
    pub x: f64,
    /// Shear force in the vertical / horizontal plane, N.
    pub shear: [f64; 2],
    /// Bending moment in the vertical / horizontal plane, N·mm.
    pub moment: [f64; 2],
    /// Axial force (tension positive), N.
    pub normal: f64,
    /// Torque, N·mm.
    pub torque: f64,
    /// Deflection vertical (up positive) / horizontal (+z), mm.
    pub deflection: [f64; 2],
    /// Slope of the deflection, rad.
    pub slope: [f64; 2],
    /// Bending stress, MPa.
    pub bending: f64,
    /// Mean shear stress, MPa.
    pub shear_stress: f64,
    /// Torsional stress, MPa.
    pub torsion: f64,
    /// Tension (compression negative) stress, MPa.
    pub tension: f64,
    /// Reduced stress, MPa.
    pub reduced: f64,
}

/// One support's reaction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reaction {
    /// Where, mm.
    pub x: f64,
    /// Which support.
    pub kind: SupportKind,
    /// Force along the beam, vertical, horizontal, N.
    pub force: [f64; 3],
    /// Moment in the vertical and horizontal planes (a restraint), N·mm.
    pub moment: [f64; 2],
    /// The beam's deflection there (vertical, horizontal), mm.
    pub deflection: [f64; 2],
}

impl Reaction {
    /// The force across the beam, N.
    pub fn radial(&self) -> f64 {
        self.force[1].hypot(self.force[2])
    }
}

/// What the beam calculation found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeamResults {
    /// The stations, in order (a station at a support or point load comes
    /// twice: the values just before and just after it).
    pub stations: Vec<BeamStation>,
    /// The supports' reactions, in the order of the input.
    pub reactions: Vec<Reaction>,
    /// The beam's mass, kg.
    pub mass: f64,
    /// Loads that act on nothing the supports hold (unbalanced torque).
    pub warnings: Vec<String>,
}

impl BeamResults {
    /// The largest absolute value of `f` over the stations and where it is.
    pub fn max_of(&self, f: impl Fn(&BeamStation) -> f64) -> (f64, f64) {
        self.stations
            .iter()
            .map(|s| (f(s), s.x))
            .fold((0.0, 0.0), |a, b| if b.0.abs() > a.0.abs() { b } else { a })
    }

    /// The largest deflection (vector of both planes), mm.
    pub fn max_deflection(&self) -> (f64, f64) {
        self.max_of(|s| s.deflection[0].hypot(s.deflection[1]))
    }
}

/// A direction across the beam at `angle` degrees: (vertical, horizontal).
fn across(angle: f64) -> (f64, f64) {
    let a = angle.to_radians();
    (a.sin(), a.cos())
}

/// The solver's model axes: x along the beam, the vertical is the model's z,
/// the horizontal its y (so the section's `u = y`, `v = z`, `u × v = x`).
fn v3(along: f64, vertical: f64, horizontal: f64) -> V3 {
    V3::new(along, horizontal, vertical)
}

impl BeamInput {
    /// Refuses inputs that make no beam.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.length.is_finite() && self.length > 0.0) {
            return Err("the beam's length must be positive".into());
        }
        self.section.validate()?;
        self.material.validate()?;
        let l = self.length;
        let inside = |x: f64| (-1e-9..=l + 1e-9).contains(&x);
        if self.supports.is_empty() {
            return Err("the beam has no support".into());
        }
        for s in &self.supports {
            if !inside(s.x) {
                return Err(format!(
                    "the support at x = {:.1} mm lies outside the beam",
                    s.x
                ));
            }
        }
        for (i, a) in self.supports.iter().enumerate() {
            if self.supports[..i].iter().any(|b| (a.x - b.x).abs() < 1e-6) {
                return Err(format!("two supports stand at x = {:.1} mm", a.x));
            }
        }
        let clamps = self
            .supports
            .iter()
            .filter(|s| s.kind == SupportKind::Restraint)
            .count();
        if clamps == 0 && self.supports.len() < 2 {
            return Err(
                "the beam can turn about its only support: add a second support or a restraint"
                    .into(),
            );
        }
        for ld in &self.loads {
            let x1 = match *ld {
                Load::Continuous { x0, x1, .. } => {
                    if x1 <= x0 {
                        return Err(format!(
                            "the continuous load at x = {x0:.1} mm must end after it starts"
                        ));
                    }
                    x1
                }
                _ => ld.x(),
            };
            if !inside(ld.x()) || !inside(x1) {
                return Err(format!(
                    "the load at x = {:.1} mm lies outside the beam",
                    ld.x()
                ));
            }
        }
        Ok(())
    }

    /// The beam's mass, kg.
    pub fn mass(&self) -> f64 {
        self.section.area * self.length * self.material.density * 1e-9
    }

    /// Calculates the beam.
    pub fn solve(&self) -> Result<BeamResults, String> {
        self.validate()?;
        let l = self.length;
        // Nodes: the ends and every support, in order.
        let mut xs: Vec<f64> = vec![0.0, l];
        xs.extend(self.supports.iter().map(|s| s.x.clamp(0.0, l)));
        xs.sort_by(f64::total_cmp);
        xs.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
        // A piece clamped at both ends gets a node in its middle: the solver
        // needs something free to solve for.
        let clamped = |x: f64| {
            self.supports
                .iter()
                .any(|s| s.kind == SupportKind::Restraint && (s.x - x).abs() < 1e-6)
        };
        let mids: Vec<f64> = xs
            .windows(2)
            .filter(|w| clamped(w[0]) && clamped(w[1]))
            .map(|w| (w[0] + w[1]) / 2.0)
            .collect();
        xs.extend(mids);
        xs.sort_by(f64::total_cmp);
        let node_of = |x: f64| {
            xs.iter()
                .position(|n| (n - x).abs() < 1e-6)
                .unwrap_or_default()
        };
        let sec = &self.section;
        let mat = &self.material;
        let section = BeamSection {
            area: sec.area,
            iu: sec.ix,
            iv: sec.iy,
            j: sec.j.max(1e-9),
            wu: sec.wx,
            wv: sec.wy,
            wt: sec.wt.max(1e-9),
            au: sec.ah.max(1e-9),
            av: sec.av.max(1e-9),
        };
        let material = BeamMaterial {
            e: mat.e,
            g: mat.g,
            rho: mat.density * 1e-12,
        };
        let beams: Vec<Beam> = (0..xs.len() - 1)
            .map(|i| Beam {
                start: i,
                end: i + 1,
                u: V3::y(),
                section,
                material,
                release_start: [false; 6],
                release_end: [false; 6],
            })
            .collect();
        // The piece and the distance in it of a place along the beam.
        let piece = |x: f64| {
            let i = xs
                .windows(2)
                .position(|w| x < w[1] - 1e-9)
                .unwrap_or(xs.len() - 2);
            (i, (x - xs[i]).clamp(0.0, xs[i + 1] - xs[i]))
        };
        let mut model = Model {
            nodes: xs.iter().map(|&x| v3(x, 0.0, 0.0)).collect(),
            beams,
            ..Model::default()
        };
        // Supports. Torsion is held at the first support and the axial
        // direction at the first one that takes it (else the first): the
        // solver needs both held somewhere.
        let mut holds: Vec<(usize, Dofs)> = self
            .supports
            .iter()
            .map(|s| (node_of(s.x), s.kind.held()))
            .collect();
        if !holds.iter().any(|h| h.1[3]) {
            holds[0].1[3] = true;
        }
        if !holds.iter().any(|h| h.1[0]) {
            holds[0].1[0] = true;
        }
        model.held = holds;
        let point = |model: &mut Model, x: f64, force: V3, moment: V3| {
            let (b, at) = piece(x);
            model.loads.push(SolverLoad::Point {
                beam: b,
                at,
                force,
                moment,
            });
        };
        let mut torque_sum = 0.0;
        for ld in &self.loads {
            match *ld {
                Load::Force { x, force, angle } => {
                    let (v, h) = across(angle);
                    point(&mut model, x, v3(0.0, force * v, force * h), V3::zeros());
                }
                Load::Axial { x, force } => {
                    point(&mut model, x, v3(force, 0.0, 0.0), V3::zeros());
                }
                Load::Moment { x, moment, angle } => {
                    // The axis at `angle` from z: about z (model y) it bends
                    // the vertical plane.
                    let (v, h) = across(angle);
                    point(
                        &mut model,
                        x,
                        V3::zeros(),
                        v3(0.0, moment * v, moment * h) * -1.0,
                    );
                }
                Load::Torque { x, torque } => {
                    torque_sum += torque;
                    point(&mut model, x, V3::zeros(), v3(torque, 0.0, 0.0));
                }
                Load::Continuous { x0, x1, q, angle } => {
                    let (v, h) = across(angle);
                    let q = v3(0.0, q * v, q * h);
                    for (i, w) in xs.windows(2).enumerate() {
                        let (a, b) = (x0.max(w[0]), x1.min(w[1]));
                        if b > a + 1e-9 {
                            model.loads.push(SolverLoad::Uniform {
                                beam: i,
                                from: a - w[0],
                                to: b - w[0],
                                q,
                            });
                        }
                    }
                }
            }
        }
        if self.own_weight && mat.density > 0.0 {
            model.loads.push(SolverLoad::Gravity {
                g: v3(0.0, -G_MM_S2, 0.0),
            });
        }
        // Stations per piece in proportion to its length.
        let n = self.divisions.clamp(4, 2000);
        let sol = model
            .solve_static(n)
            .map_err(|e| format!("the beam cannot be solved: {e}"))?;
        let mut stations = Vec::new();
        for (i, own) in sol.beams.iter().enumerate() {
            let len = xs[i + 1] - xs[i];
            let want = ((n as f64 * len / l).ceil() as usize).max(2);
            let step = (own.len() / want).max(1);
            for (k, s) in own.iter().enumerate() {
                // Keep every station where loads cut the piece (they come
                // in pairs at the same place) and a thinned set of the rest.
                let twin = |o: Option<&Station>| o.is_some_and(|o| (o.s - s.s).abs() < 1e-9);
                let keep = k % step == 0
                    || k + 1 == own.len()
                    || twin(own.get(k + 1))
                    || twin(k.checked_sub(1).and_then(|j| own.get(j)));
                if keep {
                    stations.push(self.station(xs[i] + s.s, s));
                }
            }
        }
        slopes(&mut stations);
        let reactions = self
            .supports
            .iter()
            .zip(&sol.reactions)
            .map(|(s, r)| {
                let at = node_of(s.x);
                let u = sol.nodes.get(at).copied().unwrap_or_default();
                Reaction {
                    x: s.x,
                    kind: s.kind,
                    force: [r[0], r[2], r[1]],
                    moment: if s.kind == SupportKind::Restraint {
                        [r[4], r[5]]
                    } else {
                        [0.0, 0.0]
                    },
                    deflection: [u[2], u[1]],
                }
            })
            .collect();
        let mut warnings = Vec::new();
        if torque_sum.abs() > 1e-6 * (1.0 + self.loads.len() as f64) {
            warnings.push(format!(
                "the torques do not balance ({:.0} N·mm): the first support holds the rest",
                torque_sum
            ));
        }
        Ok(BeamResults {
            stations,
            reactions,
            mass: self.mass(),
            warnings,
        })
    }

    /// One result station from the solver's (model axes: y horizontal, z
    /// vertical).
    fn station(&self, x: f64, s: &Station) -> BeamStation {
        let c = &self.section;
        // Moment in the vertical plane = about the horizontal axis (u);
        // sagging (tension at the bottom) positive.
        let moment = [-s.mu, s.mv];
        let shear = [s.fv, s.fu];
        let bending = if c.round {
            moment[0].hypot(moment[1]) / c.wx.min(c.wy)
        } else {
            moment[0].abs() / c.wx + moment[1].abs() / c.wy
        };
        let shear_stress = (shear[0] / c.av.max(1e-9)).hypot(shear[1] / c.ah.max(1e-9));
        let torsion = s.t.abs() / c.wt.max(1e-9);
        let tension = s.n / c.area;
        let sigma = bending + tension.abs();
        let tau = shear_stress + torsion;
        let reduced = match self.reduced {
            Reduced::Hmh => (sigma * sigma + 3.0 * tau * tau).sqrt(),
            Reduced::Tresca => (sigma * sigma + 4.0 * tau * tau).sqrt(),
        };
        BeamStation {
            x,
            shear,
            moment,
            normal: s.n,
            torque: s.t,
            deflection: [s.displacement[2], s.displacement[1]],
            slope: [0.0, 0.0],
            bending,
            shear_stress,
            torsion,
            tension,
            reduced,
        }
    }
}

/// The deflection's slope at each station by differences of its neighbours
/// at other places.
fn slopes(st: &mut [BeamStation]) {
    let n = st.len();
    for i in 0..n {
        let x = st[i].x;
        let before = (0..i).rev().find(|&j| (st[j].x - x).abs() > 1e-9);
        let after = (i + 1..n).find(|&j| (st[j].x - x).abs() > 1e-9);
        let (a, b) = match (before, after) {
            (Some(a), Some(b)) => (a, b),
            (None, Some(b)) => (i, b),
            (Some(a), None) => (a, i),
            (None, None) => continue,
        };
        let dx = st[b].x - st[a].x;
        if dx.abs() < 1e-12 {
            continue;
        }
        for k in 0..2 {
            st[i].slope[k] = (st[b].deflection[k] - st[a].deflection[k]) / dx;
        }
    }
}

/// The column calculation's inputs.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ColumnInput {
    /// Length, mm.
    pub length: f64,
    /// Section area, mm².
    pub area: f64,
    /// Least moment of inertia, mm⁴.
    pub i_min: f64,
    /// Young's modulus, MPa.
    pub e: f64,
    /// Yield strength, MPa.
    pub yield_strength: f64,
    /// The axial (compressive) load, N.
    pub force: f64,
    /// Coefficient of the end conditions `n` (Merriman eq. (78)′ / π²).
    pub ends: f64,
    /// Required safety factor.
    pub safety: f64,
}

/// One column formula's results.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnCheck {
    /// Critical stress, MPa.
    pub stress: f64,
    /// Critical force, N.
    pub critical: f64,
    /// Largest force at the required safety, N.
    pub max_force: f64,
    /// Safety against the critical force.
    pub safety: f64,
}

/// What the column calculation found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColumnResults {
    /// Least radius of gyration, mm.
    pub r_min: f64,
    /// Effective slenderness `λ = l / (r √n)`.
    pub slenderness: f64,
    /// Where Johnson's parabola meets Euler's curve.
    pub limit: f64,
    /// Euler.
    pub euler: ColumnCheck,
    /// Johnson's parabola (Euler's curve past the limit).
    pub johnson: ColumnCheck,
    /// Rankine.
    pub rankine: ColumnCheck,
    /// Pure pressure.
    pub pure: ColumnCheck,
    /// The governing check: Johnson's below the limit, Euler's above.
    pub governing: ColumnCheck,
    /// Compressive stress under the load, MPa.
    pub stress: f64,
}

impl ColumnInput {
    /// Refuses inputs that make no column.
    pub fn validate(&self) -> Result<(), String> {
        for (v, what) in [
            (self.length, "the column's length"),
            (self.area, "the section's area"),
            (self.i_min, "the least moment of inertia"),
            (self.e, "Young's modulus"),
            (self.yield_strength, "the yield strength"),
            (self.ends, "the coefficient of the end conditions"),
            (self.safety, "the required safety factor"),
        ] {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("{what} must be positive"));
            }
        }
        if !(self.force.is_finite() && self.force >= 0.0) {
            return Err("the axial load must not be negative".into());
        }
        Ok(())
    }

    /// Calculates the column.
    pub fn solve(&self) -> Result<ColumnResults, String> {
        self.validate()?;
        let (e, sy, a) = (self.e, self.yield_strength, self.area);
        let r = (self.i_min / a).sqrt();
        let lambda = self.length / (r * self.ends.sqrt());
        let limit = PI * (2.0 * e / sy).sqrt();
        let check = |stress: f64| {
            let critical = stress * a;
            ColumnCheck {
                stress,
                critical,
                max_force: critical / self.safety,
                safety: if self.force > 0.0 {
                    critical / self.force
                } else {
                    f64::INFINITY
                },
            }
        };
        let euler_s = PI * PI * e / (lambda * lambda);
        let euler = check(euler_s);
        let johnson = if lambda < limit {
            check(sy * (1.0 - sy * lambda * lambda / (4.0 * PI * PI * e)))
        } else {
            euler
        };
        let rankine = check(sy / (1.0 + sy * lambda * lambda / (PI * PI * e)));
        let pure = check(sy);
        let governing = if johnson.stress < pure.stress {
            johnson
        } else {
            pure
        };
        Ok(ColumnResults {
            r_min: r,
            slenderness: lambda,
            limit,
            euler,
            johnson,
            rankine,
            pure,
            governing,
            stress: self.force / a,
        })
    }
}

/// The end conditions of the panel's list: name and coefficient `n`.
pub const END_CONDITIONS: [(&str, f64); 4] = [
    ("Fixed and Free", 0.25),
    ("Both Ends Pinned", 1.0),
    ("Fixed and Pinned", 2.05),
    ("Both Ends Fixed", 4.0),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(b: f64, h: f64) -> SectionNumbers {
        let ix = b * h.powi(3) / 12.0;
        let iy = h * b.powi(3) / 12.0;
        SectionNumbers {
            area: b * h,
            ix,
            iy,
            wx: ix / (h / 2.0),
            wy: iy / (b / 2.0),
            j: 1e6,
            wt: 1e4,
            av: b * h / 1.2,
            ah: b * h / 1.2,
            height: h,
            width: b,
            round: false,
        }
    }

    fn steel() -> Material {
        Material {
            e: 210_000.0,
            g: 80_769.0,
            density: 7850.0,
            yield_strength: 235.0,
        }
    }

    fn beam(supports: Vec<Support>, loads: Vec<Load>) -> BeamInput {
        BeamInput {
            length: 1000.0,
            section: rect(40.0, 60.0),
            material: steel(),
            supports,
            loads,
            own_weight: false,
            divisions: 100,
            reduced: Reduced::Hmh,
        }
    }

    fn at(r: &BeamResults, x: f64) -> BeamStation {
        *r.stations
            .iter()
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
            .unwrap()
    }

    fn close(a: f64, b: f64, rel: f64) -> bool {
        (a - b).abs() <= rel * b.abs().max(1e-9)
    }

    /// A simply supported beam with a load in the middle: F/2 at each
    /// support, M = F L / 4 sagging, δ = F L³ / (48 E I) down.
    #[test]
    fn simply_supported_point_load() {
        let i = beam(
            vec![
                Support {
                    x: 0.0,
                    kind: SupportKind::Fixed,
                },
                Support {
                    x: 1000.0,
                    kind: SupportKind::Free,
                },
            ],
            vec![Load::Force {
                x: 500.0,
                force: 1000.0,
                angle: 270.0,
            }],
        );
        let r = i.solve().unwrap();
        for s in &r.reactions {
            assert!(close(s.force[1], 500.0, 1e-9), "{s:?}");
        }
        let m = at(&r, 500.0).moment[0];
        assert!(close(m, 250_000.0, 1e-6), "{m}");
        let ei = 210_000.0 * i.section.ix;
        let d = at(&r, 500.0).deflection[0];
        assert!(close(d, -1000.0 * 1e9 / (48.0 * ei), 1e-6), "{d}");
        // The slope at the support: F L² / (16 E I).
        let s0 = r.stations[0].slope[0];
        assert!(close(s0, -1000.0 * 1e6 / (16.0 * ei), 0.03), "{s0}");
        let (sb, _) = r.max_of(|s| s.bending);
        assert!(close(sb, 250_000.0 / i.section.wx, 1e-6));
    }

    /// A cantilever (restraint at the start) with a load at the tip: the
    /// restraint carries F and F L, the tip falls F L³ / (3 E I).
    #[test]
    fn cantilever() {
        let i = beam(
            vec![Support {
                x: 0.0,
                kind: SupportKind::Restraint,
            }],
            vec![Load::Force {
                x: 1000.0,
                force: 500.0,
                angle: 270.0,
            }],
        );
        let r = i.solve().unwrap();
        let ei = 210_000.0 * i.section.ix;
        let tip = r.stations.last().unwrap().deflection[0];
        assert!(close(tip, -500.0 * 1e9 / (3.0 * ei), 1e-6), "{tip}");
        assert!(close(r.reactions[0].force[1], 500.0, 1e-9));
        assert!(close(r.reactions[0].moment[0].abs(), 500_000.0, 1e-9));
        // Hogging at the wall.
        assert!(close(r.stations[0].moment[0], -500_000.0, 1e-6));
    }

    /// Both ends clamped, uniform load: wall moments q L² / 12, middle
    /// q L² / 24, δ = q L⁴ / (384 E I). Own weight is the same load.
    #[test]
    fn clamped_uniform_and_own_weight() {
        let clamp = |x| Support {
            x,
            kind: SupportKind::Restraint,
        };
        let i = beam(
            vec![clamp(0.0), clamp(1000.0)],
            vec![Load::Continuous {
                x0: 0.0,
                x1: 1000.0,
                q: 2.0,
                angle: 270.0,
            }],
        );
        let r = i.solve().unwrap();
        let ei = 210_000.0 * i.section.ix;
        assert!(close(r.stations[0].moment[0], -2.0 * 1e6 / 12.0, 1e-6));
        assert!(close(at(&r, 500.0).moment[0], 2.0 * 1e6 / 24.0, 1e-6));
        assert!(close(
            at(&r, 500.0).deflection[0],
            -2.0 * 1e12 / (384.0 * ei),
            1e-6
        ));
        // Own weight: q = ρ g A.
        let w = BeamInput {
            loads: Vec::new(),
            own_weight: true,
            ..i.clone()
        };
        let q = 7850.0 * 1e-12 * G_MM_S2 * i.section.area;
        let r = w.solve().unwrap();
        assert!(close(at(&r, 500.0).moment[0], q * 1e6 / 24.0, 1e-6));
        assert!(close(r.mass, 7850.0 * 2400.0 * 1000.0 * 1e-9, 1e-12));
    }

    /// Three supports (indeterminate): a uniform load on two equal spans
    /// gives 3/8 q L, 10/8 q L, 3/8 q L and −q L² / 8 over the middle one.
    #[test]
    fn continuous_beam_on_three_supports() {
        let s = |x, kind| Support { x, kind };
        let i = beam(
            vec![
                s(0.0, SupportKind::Fixed),
                s(500.0, SupportKind::Free),
                s(1000.0, SupportKind::Free),
            ],
            vec![Load::Continuous {
                x0: 0.0,
                x1: 1000.0,
                q: 1.0,
                angle: 270.0,
            }],
        );
        let r = i.solve().unwrap();
        let f: Vec<f64> = r.reactions.iter().map(|x| x.force[1]).collect();
        assert!(close(f[0], 3.0 / 8.0 * 500.0, 1e-6), "{f:?}");
        assert!(close(f[1], 10.0 / 8.0 * 500.0, 1e-6), "{f:?}");
        assert!(close(f[2], 3.0 / 8.0 * 500.0, 1e-6), "{f:?}");
        assert!(close(at(&r, 500.0).moment[0], -250_000.0 / 8.0, 1e-6));
    }

    /// A horizontal force bends the other plane; a torque and an axial
    /// force give their stresses; the reduced stress follows its criterion.
    #[test]
    fn other_loads() {
        let s = |x, kind| Support { x, kind };
        let mut i = beam(
            vec![s(0.0, SupportKind::Fixed), s(1000.0, SupportKind::Free)],
            vec![
                Load::Force {
                    x: 500.0,
                    force: 800.0,
                    angle: 0.0,
                },
                Load::Axial {
                    x: 1000.0,
                    force: 4800.0,
                },
                Load::Torque {
                    x: 200.0,
                    torque: 30_000.0,
                },
                Load::Torque {
                    x: 800.0,
                    torque: -30_000.0,
                },
            ],
        );
        let r = i.solve().unwrap();
        assert!(r.warnings.is_empty(), "{:?}", r.warnings);
        let mid = at(&r, 500.0);
        assert!(close(mid.moment[1].abs(), 200_000.0, 1e-6), "{mid:?}");
        assert!(mid.moment[0].abs() < 1e-6);
        assert!(close(mid.tension, 4800.0 / 2400.0, 1e-9));
        assert!(close(mid.torsion, 30_000.0 / 1e4, 1e-6), "{mid:?}");
        let sigma = mid.bending + mid.tension;
        let tau = mid.shear_stress + mid.torsion;
        assert!(close(
            mid.reduced,
            (sigma * sigma + 3.0 * tau * tau).sqrt(),
            1e-9
        ));
        i.reduced = Reduced::Tresca;
        let t = at(&i.solve().unwrap(), 500.0);
        assert!(close(
            t.reduced,
            (sigma * sigma + 4.0 * tau * tau).sqrt(),
            1e-9
        ));
        // A torque nothing balances is reported.
        i.loads.pop();
        assert_eq!(i.solve().unwrap().warnings.len(), 1);
    }

    /// A moment at the middle of a simply supported beam: reactions ±M / L.
    #[test]
    fn bending_moment_load() {
        let s = |x, kind| Support { x, kind };
        let i = beam(
            vec![s(0.0, SupportKind::Fixed), s(1000.0, SupportKind::Free)],
            vec![Load::Moment {
                x: 500.0,
                moment: 100_000.0,
                angle: 0.0,
            }],
        );
        let r = i.solve().unwrap();
        // Counter-clockwise in the side view: the start's reaction is up.
        assert!(
            close(r.reactions[0].force[1], 100.0, 1e-9),
            "{:?}",
            r.reactions
        );
        assert!(close(
            r.reactions[0].force[1],
            -r.reactions[1].force[1],
            1e-9
        ));
        let (m, _) = r.max_of(|s| s.moment[0]);
        assert!(close(m.abs(), 50_000.0, 1e-6), "{m}");
    }

    #[test]
    fn refusals() {
        let s = |x, kind| Support { x, kind };
        let one = beam(vec![s(0.0, SupportKind::Fixed)], vec![]);
        assert!(one.solve().is_err());
        let out = beam(
            vec![s(0.0, SupportKind::Fixed), s(1200.0, SupportKind::Free)],
            vec![],
        );
        assert!(out.solve().is_err());
        let twice = beam(
            vec![s(0.0, SupportKind::Fixed), s(0.0, SupportKind::Free)],
            vec![],
        );
        assert!(twice.solve().is_err());
    }

    /// The column by hand: a 40 × 60 bar 1000 mm long, pinned ends.
    #[test]
    fn column_formulas() {
        let c = ColumnInput {
            length: 1000.0,
            area: 2400.0,
            i_min: 60.0 * 40f64.powi(3) / 12.0,
            e: 210_000.0,
            yield_strength: 235.0,
            force: 100_000.0,
            ends: 1.0,
            safety: 3.0,
        };
        let r = c.solve().unwrap();
        let rmin = 40.0 / 12f64.sqrt();
        assert!(close(r.r_min, rmin, 1e-12));
        let lam = 1000.0 / rmin;
        assert!(close(r.slenderness, lam, 1e-12));
        let euler = PI * PI * 210_000.0 / (lam * lam);
        assert!(close(r.euler.stress, euler, 1e-12));
        // λ ≈ 86.6 < λc ≈ 132.8: Johnson governs.
        assert!(r.slenderness < r.limit);
        let j = 235.0 * (1.0 - 235.0 * lam * lam / (4.0 * PI * PI * 210_000.0));
        assert!(close(r.johnson.stress, j, 1e-12));
        assert_eq!(r.governing, r.johnson);
        assert!(close(r.governing.safety, j * 2400.0 / 100_000.0, 1e-12));
        // At the limit the parabola meets Euler's curve at σy / 2.
        let at_limit = ColumnInput {
            length: r.limit * rmin,
            ..c
        }
        .solve()
        .unwrap();
        assert!(close(at_limit.euler.stress, 117.5, 1e-9));
        // Fixed ends (n = 4) are twice as slender-strong as pinned.
        let fixed = ColumnInput { ends: 4.0, ..c }.solve().unwrap();
        assert!(close(fixed.slenderness, lam / 2.0, 1e-12));
        // Rankine.
        let rk = 235.0 / (1.0 + 235.0 * lam * lam / (PI * PI * 210_000.0));
        assert!(close(r.rankine.stress, rk, 1e-12));
        // A slender column: Euler governs.
        let long = ColumnInput {
            length: 3000.0,
            ..c
        }
        .solve()
        .unwrap();
        assert_eq!(long.governing, long.euler);
    }
}
