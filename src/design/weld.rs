//! Weld joint calculators (spec 6.2-calculators §1): the static strength of
//! butt welds, fillet welds loaded in their plane or across it, plug and
//! groove welds and spot welds. Nothing is modelled: the calculators check
//! a joint the user describes (or whose weld length a picked edge gives).
//!
//! The method is the statics of the joint (derived here, like the pins'
//! checks in [`super::pin`]) with the elastic weld-group method for fillet
//! welds:
//!
//! * a weld is a strip of its **throat**: a butt weld's throat is the plate
//!   thickness, a fillet weld's the height `a` of the largest triangle in its
//!   section (`a = z / √2` for a leg `z` of an equal-legged fillet);
//! * a fillet weld group is treated as thin lines (its throat small beside
//!   its length): area `A = a Σ l`, second moments of the lines about the
//!   group's centroid `Ix = a ∫ y² ds`, `Iy = a ∫ x² ds`, polar `J = Ix + Iy`;
//!   a force through the centroid spreads evenly, a moment `M` in the plane
//!   gives `τ = M r / J` square to the radius, a moment about an axis in the
//!   plane `σ = M y / I` (beam theory);
//! * all stresses of a fillet weld act on its throat and add as vectors;
//! * the stresses are compared by the distortion-energy criterion
//!   `σeq = √(σ² + 3τ²)` (NASA RP-1123, the shaft method's combination of a
//!   normal and a shear stress) with the allowed stress `σA = Sy / n`;
//! * **Method of Comparative Stresses**: each part is first divided by its
//!   conversion factor (`αn` for normal, `αt` for shear; the weld's strength
//!   as a share of the parent metal's), `σc = √((σ/αn)² + 3 (τ/αt)²) ≤ σA`.
//!   The factors are the user's: the recommended values of the welding
//!   codes are in sold standards.
//!
//! Units: N, mm, N·mm, MPa, degrees in the structs.

use std::f64::consts::PI;

/// Which calculator.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WeldKind {
    /// Butt weld.
    Butt,
    /// Fillet weld loaded in the plane of the joined parts.
    FilletPlane,
    /// Fillet weld loaded across that plane (and in it).
    FilletSpatial,
    /// Plug and groove (slot) welds.
    Plug,
    /// Spot (resistance) welds.
    Spot,
}

/// How the static check is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Method {
    /// The reduced stress against the allowed stress.
    #[default]
    Standard,
    /// The parts divided by the conversion factors first.
    Comparative,
}

/// The material and the check's factors.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strength {
    /// Yield strength Sy, MPa.
    pub yield_strength: f64,
    /// Ultimate tensile strength Su, MPa (shown; the static check uses Sy).
    pub ultimate: f64,
    /// Required safety n.
    pub safety: f64,
    /// Conversion factor of the weld in tension / compression αn.
    pub alpha_normal: f64,
    /// Conversion factor of the weld in shear αt.
    pub alpha_shear: f64,
    /// The check's method.
    pub method: Method,
}

impl Default for Strength {
    fn default() -> Self {
        Strength {
            yield_strength: 235.0,
            ultimate: 360.0,
            safety: 2.0,
            alpha_normal: 1.0,
            alpha_shear: 0.8,
            method: Method::Standard,
        }
    }
}

impl Strength {
    /// The allowed stress σA = Sy / n.
    pub fn allowed(&self) -> f64 {
        self.yield_strength / self.safety
    }

    /// The stress the check compares with σA: the reduced stress or the
    /// comparative stress of normal `s` and shear `t`.
    pub fn compared(&self, s: f64, t: f64) -> f64 {
        match self.method {
            Method::Standard => reduced(s, t),
            Method::Comparative => reduced(s / self.alpha_normal, t / self.alpha_shear),
        }
    }

    fn validate(&self) -> Result<(), String> {
        if !positive(self.yield_strength) {
            return Err("the yield strength must be positive".into());
        }
        if !positive(self.safety) {
            return Err("the safety factor must be positive".into());
        }
        if self.method == Method::Comparative
            && !(self.alpha_normal > 0.0 && self.alpha_shear > 0.0)
        {
            return Err("the conversion factors must be positive".into());
        }
        Ok(())
    }
}

/// Distortion energy of a normal and a shear stress: `√(σ² + 3τ²)`.
pub fn reduced(s: f64, t: f64) -> f64 {
    (s * s + 3.0 * t * t).sqrt()
}

/// One stress check of a result.
#[derive(Clone, Debug, PartialEq)]
pub struct Stresses {
    /// Normal stress σ, MPa (largest in magnitude).
    pub normal: f64,
    /// Shear stress τ, MPa (largest).
    pub shear: f64,
    /// The reduced stress √(σ² + 3τ²).
    pub reduced: f64,
    /// What the check compares (reduced or comparative).
    pub compared: f64,
    /// σA.
    pub allowed: f64,
    /// Safety against yield: Sy / compared.
    pub safety: f64,
}

impl Stresses {
    fn of(st: &Strength, s: f64, t: f64) -> Stresses {
        let compared = st.compared(s, t);
        Stresses {
            normal: s,
            shear: t,
            reduced: reduced(s, t),
            compared,
            allowed: st.allowed(),
            safety: if compared > 0.0 {
                st.yield_strength / compared
            } else {
                f64::INFINITY
            },
        }
    }

    /// Whether the joint holds.
    pub fn ok(&self) -> bool {
        self.compared <= self.allowed * (1.0 + 1e-9)
    }
}

// ---- butt welds ----------------------------------------------------------

/// The shape of a butt-welded joint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtDesign {
    /// Two plates butted end to end, the weld square to the plates' axis.
    #[default]
    Plate,
    /// The weld across the plate at an angle to its axis.
    Oblique,
    /// A tube welded all round to a tube or a plate.
    Tube,
}

/// A butt weld and its loads.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtWeld {
    /// Its shape.
    pub design: ButtDesign,
    /// Plate thickness s (the weld's throat), mm.
    pub thickness: f64,
    /// Plate width b across the plates' axis (weld length of a square weld), mm.
    pub width: f64,
    /// Oblique: the angle between the weld and the plates' axis, degrees (90 = square).
    pub angle: f64,
    /// Tube: outside diameter D, mm.
    pub tube_d: f64,
    /// Tube: wall thickness t, mm.
    pub tube_t: f64,
    /// Force along the plates' (tube's) axis F, N (tension positive).
    pub force: f64,
    /// Shear force in the plates' plane across their axis (tube: across it) Q, N.
    pub shear: f64,
    /// Bending moment in the plates' plane M1 (tube: bending moment), N·mm.
    pub moment_in_plane: f64,
    /// Bending moment about the weld line M2 (tube: torque), N·mm.
    pub moment_out: f64,
}

impl Default for ButtWeld {
    fn default() -> Self {
        ButtWeld {
            design: ButtDesign::Plate,
            thickness: 10.0,
            width: 100.0,
            angle: 60.0,
            tube_d: 60.0,
            tube_t: 4.0,
            force: 50_000.0,
            shear: 0.0,
            moment_in_plane: 0.0,
            moment_out: 0.0,
        }
    }
}

/// A butt weld's result.
#[derive(Clone, Debug, PartialEq)]
pub struct ButtResult {
    /// Weld length l, mm (tube: its circumference at the middle of the wall).
    pub length: f64,
    /// Throat area A, mm².
    pub area: f64,
    /// Section modulus of the throat for the in-plane (tube: bending) moment, mm³.
    pub modulus: f64,
    /// The stresses and the check.
    pub stresses: Stresses,
}

impl ButtWeld {
    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        match self.design {
            ButtDesign::Plate | ButtDesign::Oblique => {
                if !(self.thickness > 0.0 && self.width > 0.0) {
                    return Err("the plate thickness and width must be positive".into());
                }
                if self.design == ButtDesign::Oblique && !(self.angle > 0.0 && self.angle <= 90.0) {
                    return Err("the weld angle must lie in (0°, 90°]".into());
                }
            }
            ButtDesign::Tube => {
                if !(self.tube_d > 0.0 && self.tube_t > 0.0 && 2.0 * self.tube_t <= self.tube_d) {
                    return Err("the tube's wall must be positive and fit its diameter".into());
                }
            }
        }
        Ok(())
    }

    /// The weld's stresses: plates `σ = Fn / (s l) + 6 M1 / (s l²) +
    /// 6 M2 / (l s²)`, `τ = Ft / (s l)` with the forces split normal
    /// (`Fn = F sin θ + Q cos θ`) and along the weld
    /// (`Ft = F cos θ − Q sin θ`) over its length `l = b / sin θ`; a tube
    /// `σ = F / A + M / Z`, `τ = T / (2Z) + 2Q / A` (thin-walled section:
    /// the transverse shear peaks at twice its mean).
    pub fn calculate(&self, st: &Strength) -> Result<ButtResult, String> {
        self.validate()?;
        st.validate()?;
        match self.design {
            ButtDesign::Plate | ButtDesign::Oblique => {
                let theta = if self.design == ButtDesign::Plate {
                    PI / 2.0
                } else {
                    self.angle.to_radians()
                };
                let s = self.thickness;
                let l = self.width / theta.sin();
                let area = s * l;
                let fn_ = self.force * theta.sin() + self.shear * theta.cos();
                let ft = self.force * theta.cos() - self.shear * theta.sin();
                let w1 = s * l * l / 6.0;
                let w2 = l * s * s / 6.0;
                let sigma = fn_ / area
                    + self.moment_in_plane.abs() / w1 * fn_.signum_or_one()
                    + self.moment_out.abs() / w2 * fn_.signum_or_one();
                let tau = ft.abs() / area;
                Ok(ButtResult {
                    length: l,
                    area,
                    modulus: w1,
                    stresses: Stresses::of(st, sigma, tau),
                })
            }
            ButtDesign::Tube => {
                let (d, di) = (self.tube_d, self.tube_d - 2.0 * self.tube_t);
                let area = PI / 4.0 * (d * d - di * di);
                let z = PI * (d.powi(4) - di.powi(4)) / (32.0 * d);
                let sigma =
                    self.force / area + self.moment_in_plane.abs() / z * self.force.signum_or_one();
                let tau = self.moment_out.abs() / (2.0 * z) + 2.0 * self.shear.abs() / area;
                Ok(ButtResult {
                    length: PI * (d - self.tube_t),
                    area,
                    modulus: z,
                    stresses: Stresses::of(st, sigma, tau),
                })
            }
        }
    }
}

trait SignOrOne {
    fn signum_or_one(self) -> f64;
}

impl SignOrOne for f64 {
    /// The sign, + for zero (a bending stress adds to a tension, or stands
    /// alone).
    fn signum_or_one(self) -> f64 {
        if self < 0.0 { -1.0 } else { 1.0 }
    }
}

// ---- fillet weld groups --------------------------------------------------

/// The layout of a fillet weld group, seen square to the joint's plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Group {
    /// One straight weld of length h (vertical).
    #[default]
    Single,
    /// Two parallel vertical welds of length h, b apart.
    Parallel,
    /// Two horizontal welds of length b, h apart.
    Horizontal,
    /// Three sides of a b × h rectangle (the right side open).
    ThreeSides,
    /// All round a b × h rectangle.
    Rectangle,
    /// All round a circle of diameter D.
    Circle,
}

impl Group {
    /// Every layout, in the panel's order.
    pub const ALL: [Group; 6] = [
        Group::Single,
        Group::Parallel,
        Group::Horizontal,
        Group::ThreeSides,
        Group::Rectangle,
        Group::Circle,
    ];
}

/// The weld lines of a group: straight segments, or a circle.
#[derive(Clone, Debug, PartialEq)]
pub enum Lines {
    /// Segments `[x0, y0, x1, y1]`.
    Segments(Vec<[f64; 4]>),
    /// A circle of radius r about the origin.
    Circle(f64),
}

/// A fillet weld group and its loads.
#[derive(Clone, Debug, PartialEq)]
pub struct FilletWeld {
    /// The layout.
    pub group: Group,
    /// Throat thickness a, mm.
    pub throat: f64,
    /// Width b, mm (horizontal).
    pub width: f64,
    /// Height h, mm (vertical; a single weld's length).
    pub height: f64,
    /// Circle diameter D, mm.
    pub diameter: f64,
    /// Force in the plane, vertical (along y), N, acting at `arm` from the centroid.
    pub force: f64,
    /// Horizontal distance of the force's line from the group's centroid, mm.
    pub arm: f64,
    /// Force in the plane, horizontal (along x), through the centroid, N.
    pub force_x: f64,
    /// Torque in the plane about the centroid, N·mm.
    pub torque: f64,
    /// Spatial: force square to the plane (tension positive), N.
    pub normal: f64,
    /// Spatial: bending moment about the horizontal axis through the centroid, N·mm.
    pub moment_x: f64,
    /// Spatial: bending moment about the vertical axis through the centroid, N·mm.
    pub moment_y: f64,
}

impl Default for FilletWeld {
    fn default() -> Self {
        FilletWeld {
            group: Group::Parallel,
            throat: 5.0,
            width: 80.0,
            height: 120.0,
            diameter: 60.0,
            force: 20_000.0,
            arm: 100.0,
            force_x: 0.0,
            torque: 0.0,
            normal: 0.0,
            moment_x: 0.0,
            moment_y: 0.0,
        }
    }
}

/// The properties of a weld group of unit throat (lines), about its centroid.
#[derive(Clone, Debug, PartialEq)]
pub struct LineProps {
    /// Total length Σ l, mm.
    pub length: f64,
    /// Centroid of the lines (in the group's own coordinates), mm.
    pub centroid: [f64; 2],
    /// ∫ y² ds about the centroid, mm³.
    pub ix: f64,
    /// ∫ x² ds, mm³.
    pub iy: f64,
}

impl LineProps {
    /// Polar ∫ r² ds = Ix + Iy.
    pub fn j(&self) -> f64 {
        self.ix + self.iy
    }
}

/// A fillet weld's result.
#[derive(Clone, Debug, PartialEq)]
pub struct FilletResult {
    /// The leg z = a √2 of an equal-legged weld, mm.
    pub leg: f64,
    /// Line properties (unit throat).
    pub lines: LineProps,
    /// Throat area A = a Σ l, mm².
    pub area: f64,
    /// Polar moment of the throat J = a ∫ r² ds, mm⁴.
    pub polar: f64,
    /// Where the stress is largest (about the centroid), mm.
    pub at: [f64; 2],
    /// The stresses there (normal: square to the plane; shear: in it).
    pub stresses: Stresses,
    /// The smallest throat that holds, mm.
    pub smallest_throat: f64,
}

impl FilletWeld {
    /// The lines of the group, in coordinates whose origin is the
    /// rectangle's lower left corner (a circle: its centre).
    pub fn lines(&self) -> Lines {
        let (b, h) = (self.width, self.height);
        let v = |x: f64| [x, 0.0, x, h];
        let hz = |y: f64| [0.0, y, b, y];
        Lines::Segments(match self.group {
            Group::Single => vec![v(0.0)],
            Group::Parallel => vec![v(0.0), v(b)],
            Group::Horizontal => vec![hz(0.0), hz(h)],
            Group::ThreeSides => vec![v(0.0), hz(0.0), hz(h)],
            Group::Rectangle => vec![v(0.0), v(b), hz(0.0), hz(h)],
            Group::Circle => return Lines::Circle(self.diameter / 2.0),
        })
    }

    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        if !positive(self.throat) {
            return Err("the throat thickness must be positive".into());
        }
        match self.group {
            Group::Circle => {
                if !positive(self.diameter) {
                    return Err("the diameter must be positive".into());
                }
            }
            Group::Single => {
                if !positive(self.height) {
                    return Err("the weld length must be positive".into());
                }
            }
            Group::Horizontal => {
                if !positive(self.width) {
                    return Err("the width must be positive".into());
                }
            }
            _ => {
                if !(self.width > 0.0 && self.height > 0.0) {
                    return Err("the width and height must be positive".into());
                }
            }
        }
        Ok(())
    }

    /// The group's line properties: segment `k` from `p0` to `p1` adds `l`,
    /// `l·(p0 + p1)/2` to the first moment, and `l (y0² + y0 y1 + y1²) / 3`
    /// to `∫ y² ds` (exact for a straight line), then moved to the centroid;
    /// a circle `2πr`, `Ix = Iy = π r³`.
    pub fn properties(&self) -> LineProps {
        match self.lines() {
            Lines::Circle(r) => LineProps {
                length: 2.0 * PI * r,
                centroid: [0.0, 0.0],
                ix: PI * r.powi(3),
                iy: PI * r.powi(3),
            },
            Lines::Segments(segs) => {
                let len = |s: &[f64; 4]| (s[2] - s[0]).hypot(s[3] - s[1]);
                let total: f64 = segs.iter().map(len).sum();
                let cx = segs
                    .iter()
                    .map(|s| len(s) * (s[0] + s[2]) / 2.0)
                    .sum::<f64>()
                    / total;
                let cy = segs
                    .iter()
                    .map(|s| len(s) * (s[1] + s[3]) / 2.0)
                    .sum::<f64>()
                    / total;
                let mut ix = 0.0;
                let mut iy = 0.0;
                for s in &segs {
                    let l = len(s);
                    let (x0, y0, x1, y1) = (s[0] - cx, s[1] - cy, s[2] - cx, s[3] - cy);
                    ix += l * (y0 * y0 + y0 * y1 + y1 * y1) / 3.0;
                    iy += l * (x0 * x0 + x0 * x1 + x1 * x1) / 3.0;
                }
                LineProps {
                    length: total,
                    centroid: [cx, cy],
                    ix,
                    iy,
                }
            }
        }
    }

    /// Points where the stress can peak: the lines' ends (a circle: 72
    /// points round it), about the centroid.
    fn candidates(&self, p: &LineProps) -> Vec<[f64; 2]> {
        match self.lines() {
            Lines::Circle(r) => (0..72)
                .map(|k| {
                    let t = k as f64 * PI / 36.0;
                    [r * t.cos(), r * t.sin()]
                })
                .collect(),
            Lines::Segments(segs) => segs
                .iter()
                .flat_map(|s| [[s[0], s[1]], [s[2], s[3]]])
                .map(|q| [q[0] - p.centroid[0], q[1] - p.centroid[1]])
                .collect(),
        }
    }

    /// The stress vector at `q` (about the centroid) for throat `a`: in the
    /// plane `τx = Fx/A − M y/J`, `τy = F/A + M x/J` with `M = F·arm + T`;
    /// across it `σ = N/A + Mx y/Ix − My x/Iy`.
    fn stress_at(&self, p: &LineProps, a: f64, q: [f64; 2]) -> (f64, f64) {
        let area = a * p.length;
        let j = a * p.j();
        let m = self.force * self.arm + self.torque;
        let (tx, ty) = if j > 0.0 {
            (
                self.force_x / area - m * q[1] / j,
                self.force / area + m * q[0] / j,
            )
        } else {
            (self.force_x / area, self.force / area)
        };
        let mut s = self.normal / area;
        if p.ix > 0.0 {
            s += self.moment_x * q[1] / (a * p.ix);
        }
        if p.iy > 0.0 {
            s -= self.moment_y * q[0] / (a * p.iy);
        }
        (s, tx.hypot(ty))
    }

    /// Checks the group: the largest compared stress over its candidate
    /// points; the smallest throat scales with it (every stress is ∝ 1/a).
    pub fn calculate(&self, st: &Strength) -> Result<FilletResult, String> {
        self.validate()?;
        st.validate()?;
        let p = self.properties();
        if self.group == Group::Single && (self.moment_y.abs() > 0.0) {
            return Err("one straight weld cannot carry a moment about its own line".into());
        }
        let a = self.throat;
        let mut best = ([0.0, 0.0], 0.0, 0.0, -1.0);
        for q in self.candidates(&p) {
            let (s, t) = self.stress_at(&p, a, q);
            let c = st.compared(s, t);
            if c > best.3 {
                best = (q, s, t, c);
            }
        }
        let stresses = Stresses::of(st, best.1, best.2);
        let smallest = a * stresses.compared / stresses.allowed;
        Ok(FilletResult {
            leg: a * 2f64.sqrt(),
            area: a * p.length,
            polar: a * p.j(),
            at: best.0,
            stresses,
            smallest_throat: smallest,
            lines: p,
        })
    }
}

// ---- plug and groove welds -------------------------------------------------

/// Plug (round hole) or groove (slot) welds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum PlugDesign {
    /// Round plugs of diameter d.
    #[default]
    Plug,
    /// Slots of length l and width b.
    Groove,
}

/// Plug or groove welds carrying a force in the plates' plane.
#[derive(Clone, Debug, PartialEq)]
pub struct PlugWeld {
    /// Plug or groove.
    pub design: PlugDesign,
    /// Number of welds n.
    pub count: f64,
    /// Plug diameter d (groove: slot width b), mm.
    pub diameter: f64,
    /// Groove: slot length l, mm.
    pub length: f64,
    /// Thickness of the thinner plate, mm (its bearing on the weld).
    pub thickness: f64,
    /// The force, N.
    pub force: f64,
}

impl Default for PlugWeld {
    fn default() -> Self {
        PlugWeld {
            design: PlugDesign::Plug,
            count: 4.0,
            diameter: 16.0,
            length: 40.0,
            thickness: 8.0,
            force: 40_000.0,
        }
    }
}

/// A plug weld's result.
#[derive(Clone, Debug, PartialEq)]
pub struct PlugResult {
    /// Shear area of one weld, mm².
    pub area: f64,
    /// Pressure on the thinner plate p = F / (n d s), MPa.
    pub pressure: f64,
    /// The check (shear only).
    pub stresses: Stresses,
    /// The fewest welds that hold.
    pub fewest: f64,
}

impl PlugWeld {
    /// Each weld shears across its faying plane: `τ = F / (n A)`, `A = π d²/4`
    /// (a slot `A = (l − b) b + π b²/4`, rounded ends).
    pub fn calculate(&self, st: &Strength) -> Result<PlugResult, String> {
        st.validate()?;
        if !(self.count >= 1.0 && self.diameter > 0.0 && self.thickness > 0.0) {
            return Err("the count, diameter and plate thickness must be positive".into());
        }
        if self.design == PlugDesign::Groove && self.length < self.diameter {
            return Err("a slot is at least as long as it is wide".into());
        }
        let n = self.count.round();
        let d = self.diameter;
        let area = match self.design {
            PlugDesign::Plug => PI * d * d / 4.0,
            PlugDesign::Groove => (self.length - d) * d + PI * d * d / 4.0,
        };
        let tau = self.force.abs() / (n * area);
        let stresses = Stresses::of(st, 0.0, tau);
        let width = match self.design {
            PlugDesign::Plug => d,
            PlugDesign::Groove => self.length,
        };
        Ok(PlugResult {
            area,
            pressure: self.force.abs() / (n * width * self.thickness),
            fewest: (n * stresses.compared / stresses.allowed).ceil().max(1.0),
            stresses,
        })
    }
}

// ---- spot welds ------------------------------------------------------------

/// Spot welds carrying a force in the sheets' plane.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotWeld {
    /// Number of spots n.
    pub count: f64,
    /// Spot (nugget) diameter d, mm.
    pub diameter: f64,
    /// Number of shear planes i (sheets − 1).
    pub planes: f64,
    /// Thickness of the thinnest sheet s, mm.
    pub thickness: f64,
    /// The force, N.
    pub force: f64,
}

impl Default for SpotWeld {
    fn default() -> Self {
        SpotWeld {
            count: 6.0,
            diameter: 6.0,
            planes: 1.0,
            thickness: 2.0,
            force: 6_000.0,
        }
    }
}

/// A spot weld's result.
#[derive(Clone, Debug, PartialEq)]
pub struct SpotResult {
    /// Pressure on the thinnest sheet p = F / (n d s), MPa.
    pub pressure: f64,
    /// The check (shear only).
    pub stresses: Stresses,
    /// The fewest spots that hold.
    pub fewest: f64,
    /// The usual spot for the sheet: d ≈ 5 √s (our rule of thumb), mm.
    pub usual_diameter: f64,
}

impl SpotWeld {
    /// Each spot shears in `i` planes: `τ = 4F / (n i π d²)`.
    pub fn calculate(&self, st: &Strength) -> Result<SpotResult, String> {
        st.validate()?;
        if !(self.count >= 1.0 && self.diameter > 0.0 && self.planes >= 1.0 && self.thickness > 0.0)
        {
            return Err(
                "the count, diameter, shear planes and sheet thickness must be positive".into(),
            );
        }
        let (n, i) = (self.count.round(), self.planes.round());
        let d = self.diameter;
        let tau = 4.0 * self.force.abs() / (n * i * PI * d * d);
        let stresses = Stresses::of(st, 0.0, tau);
        Ok(SpotResult {
            pressure: self.force.abs() / (n * d * self.thickness),
            fewest: (n * stresses.compared / stresses.allowed).ceil().max(1.0),
            stresses,
            usual_diameter: 5.0 * self.thickness.sqrt(),
        })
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

    /// A square butt weld in tension: σ = F / (s b); bending in the plane
    /// adds 6M/(s b²); shear alone gives √3 τ.
    #[test]
    fn butt_plate() {
        let st = Strength::default();
        let w = ButtWeld::default();
        let r = w.calculate(&st).unwrap();
        assert!(close(r.stresses.normal, 50_000.0 / 1000.0, 1e-12));
        assert!(close(r.length, 100.0, 1e-12));
        let w = ButtWeld {
            force: 0.0,
            moment_in_plane: 1.0e6,
            ..ButtWeld::default()
        };
        let r = w.calculate(&st).unwrap();
        assert!(close(r.stresses.normal, 6.0e6 / (10.0 * 1.0e4), 1e-12));
        let w = ButtWeld {
            force: 0.0,
            shear: 20_000.0,
            ..ButtWeld::default()
        };
        let r = w.calculate(&st).unwrap();
        assert!(close(r.stresses.reduced, 3f64.sqrt() * 20.0, 1e-12));
    }

    /// An oblique weld at θ: σ = F sin²θ / (s b), τ = F sinθ cosθ / (s b)
    /// (the plate's stress resolved on the inclined section).
    #[test]
    fn butt_oblique_resolves_the_plate_stress() {
        let st = Strength::default();
        let w = ButtWeld {
            design: ButtDesign::Oblique,
            angle: 45.0,
            ..ButtWeld::default()
        };
        let r = w.calculate(&st).unwrap();
        let s0 = 50.0;
        assert!(close(r.stresses.normal, s0 * 0.5, 1e-12));
        assert!(close(r.stresses.shear, s0 * 0.5, 1e-12));
        assert!(close(r.length, 100.0 * 2f64.sqrt(), 1e-12));
    }

    /// A tube in torsion: τ = 16 T D / (π (D⁴ − d⁴)).
    #[test]
    fn butt_tube_torsion() {
        let w = ButtWeld {
            design: ButtDesign::Tube,
            force: 0.0,
            moment_out: 1.0e6,
            ..ButtWeld::default()
        };
        let r = w.calculate(&Strength::default()).unwrap();
        let (d, di) = (60.0f64, 52.0f64);
        let tau = 16.0 * 1.0e6 * d / (PI * (d.powi(4) - di.powi(4)));
        assert!(close(r.stresses.shear, tau, 1e-12));
    }

    /// Line properties against the closed forms of thin weld lines: a box
    /// b × h all round has J = (b + h)³ / 6, two parallel lines
    /// J = h (3b² + h²) / 6, a circle J = 2π r³, one line l³/12.
    #[test]
    fn line_properties_match_closed_forms() {
        let (b, h) = (80.0f64, 120.0f64);
        let g = |group| FilletWeld {
            group,
            width: b,
            height: h,
            ..FilletWeld::default()
        };
        assert!(close(
            g(Group::Rectangle).properties().j(),
            (b + h).powi(3) / 6.0,
            1e-12
        ));
        assert!(close(
            g(Group::Parallel).properties().j(),
            h * (3.0 * b * b + h * h) / 6.0,
            1e-12
        ));
        assert!(close(
            g(Group::Single).properties().j(),
            h.powi(3) / 12.0,
            1e-12
        ));
        let c = g(Group::Circle).properties();
        assert!(close(c.j(), 2.0 * PI * 30f64.powi(3), 1e-12));
        // Three sides: the centroid b²/(2b + h) from the open side's far end.
        let t = g(Group::ThreeSides).properties();
        assert!(close(t.centroid[0], b * b / (2.0 * b + h), 1e-12));
        assert!(close(t.ix, h * h * (6.0 * b + h) / 12.0, 1e-12));
    }

    /// A circular weld in torsion: τ = T / (2π r² a) everywhere; the
    /// smallest throat makes the reduced stress the allowed one.
    #[test]
    fn circle_in_torsion() {
        let w = FilletWeld {
            group: Group::Circle,
            force: 0.0,
            torque: 2.0e6,
            ..FilletWeld::default()
        };
        let st = Strength::default();
        let r = w.calculate(&st).unwrap();
        let tau = 2.0e6 / (2.0 * PI * 900.0 * 5.0);
        assert!(close(r.stresses.shear, tau, 1e-9));
        let w2 = FilletWeld {
            throat: r.smallest_throat,
            ..w
        };
        let r2 = w2.calculate(&st).unwrap();
        assert!(close(r2.stresses.compared, st.allowed(), 1e-9));
    }

    /// An eccentric load on two parallel welds: the corner's stress is the
    /// vector sum of the direct and the torsional shear.
    #[test]
    fn eccentric_parallel_welds() {
        let w = FilletWeld::default();
        let r = w.calculate(&Strength::default()).unwrap();
        let (a, b, h): (f64, f64, f64) = (5.0, 80.0, 120.0);
        let area = a * 2.0 * h;
        let j = a * h * (3.0 * b * b + h * h) / 6.0;
        let m = 20_000.0 * 100.0;
        let tx = m * (h / 2.0) / j;
        let ty = 20_000.0 / area + m * (b / 2.0) / j;
        assert!(close(r.stresses.shear, tx.hypot(ty), 1e-12));
    }

    /// Bending across the plane: σ = M y / I of the throat lines.
    #[test]
    fn spatial_bending() {
        let w = FilletWeld {
            group: Group::Horizontal,
            force: 0.0,
            moment_x: 3.0e6,
            ..FilletWeld::default()
        };
        let r = w.calculate(&Strength::default()).unwrap();
        // Two lines of length b at ±h/2: Ix = 2 b (h/2)².
        let i = 5.0 * 2.0 * 80.0 * 60.0 * 60.0;
        assert!(close(r.stresses.normal.abs(), 3.0e6 * 60.0 / i, 1e-12));
    }

    #[test]
    fn comparative_method_divides_by_the_factors() {
        let st = Strength {
            method: Method::Comparative,
            alpha_shear: 0.5,
            ..Strength::default()
        };
        assert!(close(st.compared(0.0, 10.0), 3f64.sqrt() * 20.0, 1e-12));
    }

    #[test]
    fn plugs_and_spots() {
        let st = Strength::default();
        let p = PlugWeld::default().calculate(&st).unwrap();
        assert!(close(p.stresses.shear, 40_000.0 / (4.0 * PI * 64.0), 1e-12));
        let s = SpotWeld::default().calculate(&st).unwrap();
        assert!(close(
            s.stresses.shear,
            4.0 * 6000.0 / (6.0 * PI * 36.0),
            1e-12
        ));
        assert!(s.stresses.ok() && p.stresses.ok());
        assert!(
            SpotWeld {
                count: 0.0,
                ..SpotWeld::default()
            }
            .calculate(&st)
            .is_err()
        );
    }
}
