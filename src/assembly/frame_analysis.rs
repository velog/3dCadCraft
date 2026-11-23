//! Frame Analysis of an assembly's frames (`docs/spec/7.1a-frame-analysis.md`),
//! GUI-free: what a simulation stores ([`Simulation`], in
//! `AssemblyDocument::simulations`), the conversion of the frames into a beam
//! model ([`convert`]) and the runs that answer in the members' terms
//! ([`run_static`], [`run_modes`]). Loads and constraints name a member and a
//! distance along it, never a node: nodes are found again at each conversion,
//! so a simulation follows the frame.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use super::frame::{Frame, FrameMember, Run, skeleton_run};
use super::tree::Linked;
use crate::analysis::beam::{
    Beam, BeamMaterial, BeamSection, Dofs, Load, Mode, Model, RigidLink, Solution, Station, V3,
};
use crate::design::record::{Graph, ResultRow, Revision, Status};
use crate::document::{AssemblyDocument, DocumentData, Project};
use crate::kernel::{Point3, Real, Vector3};

/// Static or modal.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SimKind {
    /// Linear static.
    #[default]
    Static,
    /// Natural frequencies.
    Modal {
        /// How many.
        count: u32,
    },
}

/// A place on the frame.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct At {
    /// The member (its occurrence).
    pub member: u32,
    /// Distance from the beam's start, mm (clamped to its length). With
    /// `rel` it is the distance when the place was given, so an older build
    /// still finds it.
    pub s: Real,
    /// A relative offset: the fraction of the beam's length (0 start, 1 end)
    /// that follows the beam when it gets longer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rel: Option<Real>,
}

impl At {
    /// An absolute place.
    pub fn new(member: u32, s: Real) -> Self {
        Self {
            member,
            s,
            rel: None,
        }
    }

    /// Its distance from the start of a beam `length` long.
    pub fn along(&self, length: Real) -> Real {
        self.rel
            .map_or(self.s, |r| r.clamp(0.0, 1.0) * length)
            .clamp(0.0, length)
    }
}

/// What a constraint holds.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Hold {
    /// All six.
    Fixed,
    /// The three displacements.
    Pinned,
    /// Displacement along one direction: an assembly axis (0 X, 1 Y, 2 Z),
    /// or with `beam` one of the beam's axes (0 X and 1 Y of the section, 2
    /// Z along the beam).
    Floating {
        /// The axis.
        axis: u8,
        /// In the beam's axes.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        beam: bool,
    },
    /// Chosen ones (X Y Z displacements, X Y Z rotations).
    Custom {
        /// Held values.
        dofs: Dofs,
    },
}

impl Hold {
    /// The held degrees of freedom.
    pub fn dofs(self) -> Dofs {
        match self {
            Hold::Fixed => [true; 6],
            Hold::Pinned => [true, true, true, false, false, false],
            Hold::Floating { axis, beam } => {
                let mut d = [false; 6];
                if !beam {
                    d[usize::from(axis.min(2))] = true;
                }
                d
            }
            Hold::Custom { dofs } => dofs,
        }
    }

    /// Its name in the browser.
    pub fn label(self) -> &'static str {
        match self {
            Hold::Fixed => "Fixed",
            Hold::Pinned => "Pinned",
            Hold::Floating { .. } => "Floating",
            Hold::Custom { .. } => "Custom",
        }
    }
}

/// A constraint.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaConstraint {
    /// Where.
    pub at: At,
    /// What it holds.
    pub hold: Hold,
    /// Left out of the analysis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
}

/// A load.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FaLoadKind {
    /// Force, N.
    Force {
        /// Where.
        at: At,
        /// Components in the assembly's axes (with `local`, as they were
        /// when the force was given).
        f: [Real; 3],
        /// Components in the beam's axes (X, Y of the section, Z along the
        /// beam): they turn with the beam.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        local: Option<[Real; 3]>,
    },
    /// Moment, N·mm (assembly axes).
    Moment {
        /// Where.
        at: At,
        /// Components.
        m: [Real; 3],
    },
    /// Torque about the beam, N·mm.
    AxialMoment {
        /// Where.
        at: At,
        /// Value.
        m: Real,
    },
    /// A moment in a plane of the beam, N·mm: `angle` turns it from the
    /// section's horizontal axis about the beam.
    BendingMoment {
        /// Where.
        at: At,
        /// Value.
        m: Real,
        /// Radians.
        angle: Real,
    },
    /// A uniform load over a stretch, N/mm (assembly axes).
    Continuous {
        /// The member.
        member: u32,
        /// Start, mm from the beam's start.
        from: Real,
        /// End.
        to: Real,
        /// Load per mm.
        q: [Real; 3],
    },
    /// Weight of every beam: acceleration, mm/s².
    Gravity {
        /// Components.
        g: [Real; 3],
    },
}

impl FaLoadKind {
    /// Its name in the browser.
    pub fn label(&self) -> &'static str {
        match self {
            FaLoadKind::Force { .. } => "Force",
            FaLoadKind::Moment { .. } => "Moment",
            FaLoadKind::AxialMoment { .. } => "Axial Moment",
            FaLoadKind::BendingMoment { .. } => "Bending Moment",
            FaLoadKind::Continuous { .. } => "Continuous Load",
            FaLoadKind::Gravity { .. } => "Gravity",
        }
    }
}

/// A load in a simulation.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaLoad {
    /// What and where.
    pub kind: FaLoadKind,
    /// Left out of the analysis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
}

/// What a beam's ends do not carry (local axes: along, u, v, then rotations).
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FaRelease {
    /// The member.
    pub member: u32,
    /// At its start.
    pub start: Dofs,
    /// At its end.
    pub end: Dofs,
}

/// One rigid link: `children` follow `parent`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaLink {
    /// The parent point.
    pub parent: At,
    /// The child points.
    pub children: Vec<At>,
}

/// Numbers a simulation overrides for one member.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BeamOverride {
    /// The member.
    pub member: u32,
    /// Young's modulus, MPa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<Real>,
    /// Shear modulus, MPa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub g: Option<Real>,
    /// Density, t/mm³.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rho: Option<Real>,
    /// Area, mm².
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub area: Option<Real>,
    /// Second moment about the section's horizontal axis, mm⁴.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ix: Option<Real>,
    /// Second moment about its vertical axis, mm⁴.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub iy: Option<Real>,
    /// Torsion constant, mm⁴.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub j: Option<Real>,
    /// Beam Material › Customize: a material of the library in place of the
    /// part's (E, density and yield strength from it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl BeamOverride {
    /// Overrides a section number.
    pub fn has_section(&self) -> bool {
        self.area.is_some() || self.ix.is_some() || self.iy.is_some() || self.j.is_some()
    }

    /// Overrides the material.
    pub fn has_material(&self) -> bool {
        self.material.is_some() || self.e.is_some() || self.g.is_some() || self.rho.is_some()
    }

    /// Overrides nothing.
    pub fn is_empty(&self) -> bool {
        !self.has_section() && !self.has_material()
    }
}

fn default_tolerance() -> Real {
    2.0
}

fn default_points() -> u32 {
    21
}

/// A simulation of an assembly's frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Simulation {
    /// Its name.
    pub name: String,
    /// Static or modal.
    #[serde(default)]
    pub kind: SimKind,
    /// Beams nearer than this many section sizes are linked.
    #[serde(default = "default_tolerance")]
    pub tolerance: Real,
    /// Result stations per beam.
    #[serde(default = "default_points")]
    pub beam_points: u32,
    /// Constraints.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<FaConstraint>,
    /// Loads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loads: Vec<FaLoad>,
    /// Custom nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<At>,
    /// Releases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub releases: Vec<FaRelease>,
    /// Rigid links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<FaLink>,
    /// Overridden numbers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<BeamOverride>,
    /// Members left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub excluded: Vec<u32>,
    /// Beam Model › Create Rigid Links: beams near each other (within the
    /// tolerance) are joined by rigid links.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub auto_links: bool,
    /// The positional representation the frame is analysed in (`None` = the
    /// assembly as it stands).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    /// User diagrams on the beams in the view.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub diagrams: Vec<UserDiagram>,
    /// The last run's results, with the inputs they came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub results: Option<Box<SimResults>>,
}

fn yes() -> bool {
    true
}

fn is_yes(v: &bool) -> bool {
    *v
}

impl Simulation {
    /// A new, empty simulation.
    pub fn new(name: impl Into<String>, kind: SimKind) -> Self {
        Self {
            name: name.into(),
            kind,
            tolerance: default_tolerance(),
            beam_points: default_points(),
            constraints: Vec::new(),
            loads: Vec::new(),
            nodes: Vec::new(),
            releases: Vec::new(),
            links: Vec::new(),
            overrides: Vec::new(),
            excluded: Vec::new(),
            auto_links: true,
            position: None,
            diagrams: Vec::new(),
            results: None,
        }
    }

    /// A new simulation with the document's defaults.
    pub fn with_settings(name: impl Into<String>, kind: SimKind, d: &FaSettings) -> Self {
        let mut s = Self::new(name, kind);
        s.tolerance = d.tolerance;
        s.beam_points = d.beam_points;
        s.auto_links = d.auto_links;
        s
    }

    /// What a run reads: the simulation without its name, its diagrams and
    /// its results (a rename or a new diagram leaves the results current).
    pub fn inputs(&self) -> Simulation {
        Simulation {
            name: String::new(),
            kind: self.kind,
            tolerance: self.tolerance,
            beam_points: self.beam_points,
            constraints: self.constraints.clone(),
            loads: self.loads.clone(),
            nodes: self.nodes.clone(),
            releases: self.releases.clone(),
            links: self.links.clone(),
            overrides: self.overrides.clone(),
            excluded: self.excluded.clone(),
            auto_links: self.auto_links,
            position: self.position,
            diagrams: Vec::new(),
            results: None,
        }
    }

    /// Its results, when they came from these inputs.
    pub fn current_results(&self) -> Option<&SimResults> {
        self.results
            .as_deref()
            .filter(|r| r.inputs == self.inputs())
    }

    /// What the simulation names on members that are not beams of `c` (they
    /// were excluded, suppressed or deleted).
    pub fn lost_places(&self, c: &Converted) -> Vec<String> {
        let mut out = Vec::new();
        let gone = |m: u32| c.line_of(m).is_none();
        for (i, k) in self.constraints.iter().enumerate() {
            if !k.suppressed && gone(k.at.member) {
                out.push(format!(
                    "{}:{} is on no beam of the model",
                    k.hold.label(),
                    i + 1
                ));
            }
        }
        for (i, l) in self.loads.iter().enumerate() {
            let m = match &l.kind {
                FaLoadKind::Force { at, .. }
                | FaLoadKind::Moment { at, .. }
                | FaLoadKind::AxialMoment { at, .. }
                | FaLoadKind::BendingMoment { at, .. } => Some(at.member),
                FaLoadKind::Continuous { member, .. } => Some(*member),
                FaLoadKind::Gravity { .. } => None,
            };
            if !l.suppressed && m.is_some_and(gone) {
                out.push(format!(
                    "{}:{} is on no beam of the model",
                    l.kind.label(),
                    i + 1
                ));
            }
        }
        out
    }
}

/// Frame Analysis Settings: the document's defaults for new simulations
/// (each simulation keeps its own copy, changed in Edit Simulation).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FaSettings {
    /// Solver › Beam Points.
    #[serde(default = "default_points")]
    pub beam_points: u32,
    /// Beam Model › Tolerance (section sizes).
    #[serde(default = "default_tolerance")]
    pub tolerance: Real,
    /// Beam Model › Create Rigid Links.
    #[serde(default = "yes")]
    pub auto_links: bool,
    /// Diagrams › Positive and Negative Values: Differentiated (two colours).
    #[serde(default = "yes")]
    pub differentiated: bool,
    /// Diagrams › Filling: Filled (else Fence).
    #[serde(default)]
    pub filled: bool,
}

impl Default for FaSettings {
    fn default() -> Self {
        Self {
            beam_points: default_points(),
            tolerance: default_tolerance(),
            auto_links: true,
            differentiated: true,
            filled: false,
        }
    }
}

impl FaSettings {
    /// The defaults: nothing to save.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// What a result shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Quantity {
    /// Displacement magnitude, mm.
    Displacement,
    /// Shear along the section's X, N.
    Fx,
    /// Shear along the section's Y, N.
    Fy,
    /// Axial force, N.
    Fz,
    /// Moment about the section's X, N·m.
    Mx,
    /// Moment about its Y, N·m.
    My,
    /// Torque, N·m.
    Mz,
    /// Largest normal stress, MPa.
    Smax,
    /// Smallest normal stress.
    Smin,
    /// Largest stress of Mx.
    SmaxMx,
    /// Smallest stress of Mx.
    SminMx,
    /// Largest stress of My.
    SmaxMy,
    /// Smallest stress of My.
    SminMy,
    /// Axial stress.
    Saxial,
    /// Shear stress along X.
    Tx,
    /// Shear stress along Y.
    Ty,
    /// Torsional stress.
    T,
}

impl Quantity {
    /// Section forces.
    pub const LOADS: [(Quantity, &'static str); 3] = [
        (Quantity::Fx, "Fx"),
        (Quantity::Fy, "Fy"),
        (Quantity::Fz, "Fz"),
    ];
    /// Section moments.
    pub const MOMENTS: [(Quantity, &'static str); 3] = [
        (Quantity::Mx, "Mx"),
        (Quantity::My, "My"),
        (Quantity::Mz, "Mz"),
    ];
    /// Normal stresses.
    pub const NORMAL: [(Quantity, &'static str); 7] = [
        (Quantity::Smax, "Smax"),
        (Quantity::Smin, "Smin"),
        (Quantity::SmaxMx, "Smax(Mx)"),
        (Quantity::SminMx, "Smin(Mx)"),
        (Quantity::SmaxMy, "Smax(My)"),
        (Quantity::SminMy, "Smin(My)"),
        (Quantity::Saxial, "Saxial"),
    ];
    /// Shear stresses.
    pub const SHEAR: [(Quantity, &'static str); 2] = [(Quantity::Tx, "Tx"), (Quantity::Ty, "Ty")];

    /// Every quantity, in the browser's order.
    pub fn all() -> Vec<Quantity> {
        let mut v = vec![Quantity::Displacement];
        for (q, _) in Self::LOADS
            .iter()
            .chain(&Self::MOMENTS)
            .chain(&Self::NORMAL)
            .chain(&Self::SHEAR)
        {
            v.push(*q);
        }
        v.push(Quantity::T);
        v
    }

    /// Its name.
    pub fn label(self) -> &'static str {
        for (s, l) in Self::LOADS
            .iter()
            .chain(&Self::MOMENTS)
            .chain(&Self::NORMAL)
            .chain(&Self::SHEAR)
        {
            if *s == self {
                return l;
            }
        }
        match self {
            Quantity::T => "T",
            _ => "Displacement",
        }
    }

    /// The value at a station.
    pub fn of(self, s: &Station, c: &BeamSection) -> Real {
        match self {
            Quantity::Displacement => {
                let d = s.displacement;
                (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
            }
            Quantity::Fx => s.fu,
            Quantity::Fy => s.fv,
            Quantity::Fz => s.n,
            Quantity::Mx => s.mu / 1000.0,
            Quantity::My => s.mv / 1000.0,
            Quantity::Mz => s.t / 1000.0,
            Quantity::Smax => s.s_max(c),
            Quantity::Smin => s.s_min(c),
            Quantity::SmaxMx => s.s_mu(c),
            Quantity::SminMx => -s.s_mu(c),
            Quantity::SmaxMy => s.s_mv(c),
            Quantity::SminMy => -s.s_mv(c),
            Quantity::Saxial => s.s_axial(c),
            Quantity::Tx => s.t_u(c),
            Quantity::Ty => s.t_v(c),
            Quantity::T => s.t_t(c),
        }
    }

    /// Its unit.
    pub fn unit(self) -> &'static str {
        match self {
            Quantity::Displacement => "mm",
            Quantity::Fx | Quantity::Fy | Quantity::Fz => "N",
            Quantity::Mx | Quantity::My | Quantity::Mz => "N m",
            _ => "MPa",
        }
    }

    /// The beam axis a diagram of it is drawn along: 0 the section's X, 1
    /// its Y (the plane the value acts in).
    pub fn diagram_axis(self) -> usize {
        match self {
            Quantity::Fx | Quantity::My | Quantity::SmaxMy | Quantity::SminMy | Quantity::Tx => 0,
            _ => 1,
        }
    }
}

/// A user diagram: one quantity drawn along beams in the view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserDiagram {
    /// What it shows.
    pub quantity: Quantity,
    /// On which members (empty = every beam).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<u32>,
    /// Diagram Scales: 1 draws the largest value a tenth of the model's
    /// size away from the beam.
    #[serde(default = "one")]
    pub scale: Real,
}

fn one() -> Real {
    1.0
}

/// A diagram along a beam: (the point on the beam, the diagram's point, the
/// value), the value `scale` mm per unit away along the quantity's axis.
pub fn diagram_line(
    line: &BeamLine,
    stations: &[Station],
    q: Quantity,
    scale: Real,
) -> Vec<(Point3, Point3, Real)> {
    let [x, y, _] = line.axes();
    let dir = if q.diagram_axis() == 0 { x } else { y };
    stations
        .iter()
        .map(|st| {
            let v = q.of(st, &line.section);
            let p = line.at(st.s);
            (p, p + dir * (v * scale), v)
        })
        .collect()
}

/// A member as a beam of the analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct BeamLine {
    /// The member.
    pub member: u32,
    /// Its display name.
    pub name: String,
    /// Centroid axis, start (assembly coordinates of the frame's document).
    pub start: Point3,
    /// Centroid axis, end.
    pub end: Point3,
    /// The section's horizontal axis.
    pub u: Vector3,
    /// Section numbers.
    pub section: BeamSection,
    /// Material numbers.
    pub material: BeamMaterial,
    /// Half of the section's larger side, mm.
    pub reach: Real,
    /// Yield strength, MPa, when the material knows it.
    pub yield_strength: Option<Real>,
    /// The material's name.
    pub material_name: Option<String>,
    /// The section's name (family and size).
    pub section_name: String,
}

impl BeamLine {
    /// Its length.
    pub fn length(&self) -> Real {
        (self.end - self.start).norm()
    }

    /// The point at distance `s` from its start.
    pub fn at(&self, s: Real) -> Point3 {
        self.start + (self.end - self.start) * (s.clamp(0.0, self.length()) / self.length())
    }

    /// The point of a place on it.
    pub fn point(&self, a: &At) -> Point3 {
        self.at(a.along(self.length()))
    }

    /// Its axes: the section's X and Y, Z along it.
    pub fn axes(&self) -> [Vector3; 3] {
        let z = (self.end - self.start).normalize();
        [self.u, z.cross(&self.u), z]
    }

    /// A vector given in its axes, in the assembly's.
    pub fn to_global(&self, v: &[Real; 3]) -> Vector3 {
        let [x, y, z] = self.axes();
        x * v[0] + y * v[1] + z * v[2]
    }
}

/// A member left out of the model and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Skipped {
    /// The member.
    pub member: u32,
    /// Why.
    pub why: String,
}

/// The beams of the frames of `asm`, with the members that are not beams.
pub fn beam_lines(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    sim: &Simulation,
) -> Result<(Vec<BeamLine>, Vec<Skipped>), String> {
    let mut out = Vec::new();
    let mut skipped = Vec::new();
    for f in &asm.frames {
        for m in &f.members {
            match beam_of(project, linked, asm, f, m, sim) {
                Ok(Some(b)) => out.push(b),
                Ok(None) => {}
                Err(why) => skipped.push(Skipped {
                    member: m.occurrence,
                    why,
                }),
            }
        }
    }
    Ok((out, skipped))
}

fn beam_of(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    f: &Frame,
    m: &FrameMember,
    sim: &Simulation,
) -> Result<Option<BeamLine>, String> {
    let o = asm.find(m.occurrence).ok_or("its component is gone")?;
    if o.suppressed || !o.visible || sim.excluded.contains(&m.occurrence) {
        return Ok(None);
    }
    let source = m
        .reuse_of
        .and_then(|s| f.members.iter().find(|x| x.occurrence == s))
        .unwrap_or(m);
    let sec = source.section().ok_or("its section is unreadable")?;
    let run = skeleton_run(project, linked, asm, &m.skeleton)?;
    let Run::Line(p, q) = run else {
        return Err("curved members are not beams of the analysis".into());
    };
    let length = (q - p).norm();
    let t = o.transform;
    let c = sec.properties();
    // The placement's frame: part Z runs along the member.
    let start = t.transform_point(&Point3::new(c.centroid.x, c.centroid.y, 0.0));
    let end = t.transform_point(&Point3::new(c.centroid.x, c.centroid.y, length));
    let u = t.transform_vector(&Vector3::x());
    let (j, wt, au, av) = sec.torsion();
    let doc = o.component.document;
    let part = match project.document(doc).map(|d| &d.data) {
        Some(DocumentData::Part(x)) if o.component.library.is_none() => Some(x),
        _ => None,
    };
    let over = sim.overrides.iter().find(|b| b.member == m.occurrence);
    let name = over
        .and_then(|b| b.material.clone())
        .or_else(|| part.and_then(|p| p.material.clone()));
    let mat = name
        .as_deref()
        .and_then(|n| crate::materials::with_user().material(n).cloned());
    let e = over.and_then(|b| b.e).or_else(|| {
        mat.as_ref()
            .and_then(|x| x.youngs_modulus)
            .map(|g| g * 1000.0)
    });
    let Some(e) = e else {
        return Err(format!(
            "its material ({}) has no Young's modulus",
            name.as_deref().unwrap_or("none")
        ));
    };
    let g = over
        .and_then(|b| b.g)
        .unwrap_or(e / (2.0 * (1.0 + POISSON)));
    let rho = over
        .and_then(|b| b.rho)
        .or_else(|| mat.as_ref().map(|x| x.density * 1e-9))
        .unwrap_or(0.0);
    let pick = |v: Option<Real>, d: Real| v.unwrap_or(d);
    let section = BeamSection {
        area: pick(over.and_then(|b| b.area), c.area),
        iu: pick(over.and_then(|b| b.ix), c.ix),
        iv: pick(over.and_then(|b| b.iy), c.iy),
        j: pick(over.and_then(|b| b.j), j),
        wu: c.wx,
        wv: c.wy,
        wt,
        au,
        av,
    };
    let (w, h) = sec.extent();
    Ok(Some(BeamLine {
        member: m.occurrence,
        name: o.name.clone(),
        start,
        end,
        u,
        section,
        material: BeamMaterial { e, g, rho },
        reach: w.max(h) / 2.0,
        yield_strength: mat.and_then(|x| x.yield_strength),
        material_name: name,
        section_name: section_name(source),
    }))
}

/// A member's section as the browser names it.
fn section_name(m: &FrameMember) -> String {
    format!("{} {}", m.family, m.size).trim().to_owned()
}

/// Poisson's ratio used for the shear modulus (the library has no column for it).
const POISSON: Real = 0.3;

/// Positions closer than this are one node, mm.
const SAME_POINT: Real = 1e-3;

/// The closest points of two segments: (s on a, t on b, distance), `None`
/// when they run parallel.
fn closest(a0: &Point3, a1: &Point3, b0: &Point3, b1: &Point3) -> Option<(Real, Real, Real)> {
    let (u, v, w) = (a1 - a0, b1 - b0, a0 - b0);
    let (uu, uv, vv, uw, vw) = (u.dot(&u), u.dot(&v), v.dot(&v), u.dot(&w), v.dot(&w));
    let den = uu * vv - uv * uv;
    if den <= 1e-9 * uu * vv {
        return None;
    }
    let mut s = ((uv * vw - vv * uw) / den).clamp(0.0, 1.0);
    let mut t = (uv * s + vw) / vv;
    if !(0.0..=1.0).contains(&t) {
        t = t.clamp(0.0, 1.0);
        s = ((uv * t - uw) / uu).clamp(0.0, 1.0);
    }
    let d = ((a0 + u * s) - (b0 + v * t)).norm();
    Some((s, t, d))
}

/// A piece of a member in the model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    /// Index in [`Converted::lines`].
    pub line: usize,
    /// The model beam.
    pub beam: usize,
    /// Where it starts along the member.
    pub from: Real,
    /// Where it ends.
    pub to: Real,
}

/// A frame as a beam model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Converted {
    /// The members as beams.
    pub lines: Vec<BeamLine>,
    /// Members left out.
    pub skipped: Vec<Skipped>,
    /// The model (constraints and loads of the simulation included).
    pub model: Model,
    /// Beams of the model per member piece, in order along each member.
    pub pieces: Vec<Piece>,
    /// The constraints applied: index in the simulation, node.
    pub held: Vec<(usize, usize)>,
    /// The constraints held along a beam's axis, in the order of
    /// `model.skew`: index in the simulation.
    pub held_skew: Vec<usize>,
    /// What the conversion could not take (shown in the Status folder).
    pub warnings: Vec<String>,
}

impl Converted {
    /// The member's beam.
    pub fn line_of(&self, member: u32) -> Option<usize> {
        self.lines.iter().position(|l| l.member == member)
    }

    /// The model beam and the distance along it of a place on a member.
    fn piece_at(&self, line: usize, s: Real) -> Option<(usize, Real)> {
        let len = self.lines[line].length();
        let s = s.clamp(0.0, len);
        let own: Vec<&Piece> = self.pieces.iter().filter(|p| p.line == line).collect();
        own.iter()
            .find(|p| s <= p.to + 1e-9)
            .or(own.last())
            .map(|p| (p.beam, (s - p.from).max(0.0)))
    }
}

/// One node to be: all the stations that share it.
#[derive(Default)]
struct Nodes {
    at: Vec<Point3>,
    /// Per line: station (distance) → node.
    stations: Vec<BTreeMap<i64, usize>>,
}

fn key(s: Real) -> i64 {
    (s * 1e3).round() as i64
}

impl Nodes {
    /// The node at distance `s` of `line`, new when there is none near.
    fn node(&mut self, lines: &[BeamLine], line: usize, s: Real) -> usize {
        let len = lines[line].length();
        let s = s.clamp(0.0, len);
        if let Some(&n) = self.stations[line].get(&key(s)) {
            return n;
        }
        let p = lines[line].at(s);
        let found = self.at.iter().position(|q| (q - p).norm() <= SAME_POINT);
        let n = found.unwrap_or_else(|| {
            self.at.push(p);
            self.at.len() - 1
        });
        self.stations[line].insert(key(s), n);
        n
    }
}

/// The beam model of the frames of `asm` under `sim`.
pub fn convert(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    sim: &Simulation,
) -> Result<Converted, String> {
    // The frame as it stands in the simulation's positional representation.
    let composed;
    let asm = match sim.position {
        Some(p) => {
            composed = asm.reps.composed(asm, None, Some(p), None);
            &composed
        }
        None => asm,
    };
    let (lines, skipped) = beam_lines(project, linked, asm, sim)?;
    if lines.is_empty() {
        return Err(match skipped.first() {
            Some(s) => format!("no member can be a beam: {}", s.why),
            None => "the frame has no straight members".into(),
        });
    }
    let mut n = Nodes {
        at: Vec::new(),
        stations: vec![BTreeMap::new(); lines.len()],
    };
    for (i, l) in lines.iter().enumerate() {
        n.node(&lines, i, 0.0);
        n.node(&lines, i, l.length());
    }
    // Where beams meet or nearly so.
    let mut links: Vec<(usize, usize)> = Vec::new();
    for i in 0..lines.len() {
        for j in i + 1..lines.len() {
            let (a, b) = (&lines[i], &lines[j]);
            let Some((s, t, d)) = closest(&a.start, &a.end, &b.start, &b.end) else {
                continue;
            };
            let limit = if sim.auto_links {
                sim.tolerance * (a.reach + b.reach)
            } else {
                0.0
            };
            if d > limit.max(SAME_POINT) {
                continue;
            }
            let (ni, nj) = (n.node(&lines, i, s * a.length()), {
                n.node(&lines, j, t * b.length())
            });
            if ni != nj {
                links.push((ni, nj));
            }
        }
    }
    // Every place the simulation names is a node, loads excepted.
    let line_of = |m: u32| lines.iter().position(|l| l.member == m);
    let mut place = |at: &At| -> Option<usize> {
        let i = line_of(at.member)?;
        Some(n.node(&lines, i, at.along(lines[i].length())))
    };
    let mut held = Vec::new();
    let mut held_dofs = Vec::new();
    let mut held_skew = Vec::new();
    let mut skew = Vec::new();
    for (k, c) in sim.constraints.iter().enumerate() {
        if c.suppressed {
            continue;
        }
        let Some(node) = place(&c.at) else {
            continue;
        };
        if let Hold::Floating { axis, beam: true } = c.hold {
            let Some(i) = line_of(c.at.member) else {
                continue;
            };
            held_skew.push(k);
            skew.push((node, lines[i].axes()[usize::from(axis.min(2))]));
            continue;
        }
        held.push((k, node));
        held_dofs.push((node, c.hold.dofs()));
    }
    for a in &sim.nodes {
        let _ = place(a);
    }
    for l in &sim.links {
        let Some(parent) = place(&l.parent) else {
            continue;
        };
        for c in &l.children {
            if let Some(child) = place(c)
                && child != parent
            {
                links.push((parent, child));
            }
        }
    }
    let node_loads: Vec<Option<usize>> = sim
        .loads
        .iter()
        .map(|l| match &l.kind {
            FaLoadKind::Force { at, .. }
            | FaLoadKind::Moment { at, .. }
            | FaLoadKind::AxialMoment { at, .. }
            | FaLoadKind::BendingMoment { at, .. } => {
                // A load exactly at a station uses that node.
                let i = line_of(at.member)?;
                n.stations[i]
                    .get(&key(at.along(lines[i].length())))
                    .copied()
            }
            _ => None,
        })
        .collect();
    // Rigid clusters: one parent each.
    let count = n.at.len();
    let mut root: Vec<usize> = (0..count).collect();
    fn find(r: &mut [usize], mut i: usize) -> usize {
        while r[i] != i {
            r[i] = r[r[i]];
            i = r[i];
        }
        i
    }
    for (a, b) in &links {
        let (x, y) = (find(&mut root, *a), find(&mut root, *b));
        if x != y {
            root[y.max(x)] = y.min(x);
        }
    }
    let mut rigid = Vec::new();
    for i in 0..count {
        let r = find(&mut root, i);
        if r != i {
            rigid.push(RigidLink {
                parent: r,
                child: i,
            });
        }
    }
    // Beams, one between each two neighbouring stations of a member.
    let mut beams = Vec::new();
    let mut pieces = Vec::new();
    for (i, l) in lines.iter().enumerate() {
        let st: Vec<(Real, usize)> = n.stations[i]
            .iter()
            .map(|(k, v)| (*k as Real / 1e3, *v))
            .collect();
        let rel = sim.releases.iter().find(|r| r.member == l.member);
        for (k, w) in st.windows(2).enumerate() {
            if w[0].1 == w[1].1 {
                continue;
            }
            let mut release_start = [false; 6];
            let mut release_end = [false; 6];
            if let Some(r) = rel {
                if k == 0 {
                    release_start = r.start;
                }
                if k + 2 == st.len() {
                    release_end = r.end;
                }
            }
            pieces.push(Piece {
                line: i,
                beam: beams.len(),
                from: w[0].0,
                to: w[1].0,
            });
            beams.push(Beam {
                start: w[0].1,
                end: w[1].1,
                u: l.u,
                section: l.section,
                material: l.material,
                release_start,
                release_end,
            });
        }
    }
    let mut c = Converted {
        lines,
        skipped,
        pieces,
        held,
        held_skew,
        ..Default::default()
    };
    c.warnings = c
        .skipped
        .iter()
        .map(|s| format!("{}: {}", member_name(asm, s.member), s.why))
        .collect();
    c.warnings.extend(sim.lost_places(&c));
    let v3 = |a: &[Real; 3]| V3::new(a[0], a[1], a[2]);
    let mut loads = Vec::new();
    for (l, on_node) in sim.loads.iter().zip(&node_loads) {
        if l.suppressed {
            continue;
        }
        let pt = |at: &At, force: V3, moment: V3, c: &Converted, loads: &mut Vec<Load>| {
            if let Some(node) = on_node {
                loads.push(Load::Node {
                    node: *node,
                    force,
                    moment,
                });
            } else if let Some(line) = c.line_of(at.member)
                && let Some((beam, s)) = c.piece_at(line, at.along(c.lines[line].length()))
            {
                loads.push(Load::Point {
                    beam,
                    at: s,
                    force,
                    moment,
                });
            }
        };
        let frame = |at: &At, c: &Converted| -> Option<(V3, V3, V3)> {
            let l = &c.lines[c.line_of(at.member)?];
            let x = (l.end - l.start).normalize();
            let u = l.u;
            Some((x, u, x.cross(&u)))
        };
        match &l.kind {
            FaLoadKind::Force { at, f, local } => {
                let f = match (local, c.line_of(at.member)) {
                    (Some(v), Some(i)) => c.lines[i].to_global(v),
                    _ => v3(f),
                };
                pt(at, f, V3::zeros(), &c, &mut loads)
            }
            FaLoadKind::Moment { at, m } => pt(at, V3::zeros(), v3(m), &c, &mut loads),
            FaLoadKind::AxialMoment { at, m } => {
                if let Some((x, ..)) = frame(at, &c) {
                    pt(at, V3::zeros(), x * *m, &c, &mut loads);
                }
            }
            FaLoadKind::BendingMoment { at, m, angle } => {
                if let Some((_, u, v)) = frame(at, &c) {
                    let dir = u * angle.cos() + v * angle.sin();
                    pt(at, V3::zeros(), dir * *m, &c, &mut loads);
                }
            }
            FaLoadKind::Continuous {
                member,
                from,
                to,
                q,
            } => {
                let Some(line) = c.line_of(*member) else {
                    continue;
                };
                let len = c.lines[line].length();
                let (a, b) = (from.min(*to).clamp(0.0, len), from.max(*to).clamp(0.0, len));
                for p in c.pieces.iter().filter(|p| p.line == line) {
                    let (lo, hi) = (a.max(p.from), b.min(p.to));
                    if hi > lo + 1e-9 {
                        loads.push(Load::Uniform {
                            beam: p.beam,
                            from: lo - p.from,
                            to: hi - p.from,
                            q: v3(q),
                        });
                    }
                }
            }
            FaLoadKind::Gravity { g } => loads.push(Load::Gravity { g: v3(g) }),
        }
    }
    c.model = Model {
        nodes: n.at.iter().map(|p| p.coords).collect(),
        beams,
        held: held_dofs,
        links: rigid,
        loads,
        skew,
    };
    Ok(c)
}

/// A member's name in the browser.
fn member_name(asm: &AssemblyDocument, member: u32) -> String {
    asm.find(member)
        .map_or_else(|| format!("Member {member}"), |o| o.name.clone())
}

/// One member's static results.
#[derive(Clone, Debug, PartialEq)]
pub struct MemberResult {
    /// The member.
    pub member: u32,
    /// Index in [`Converted::lines`].
    pub line: usize,
    /// Stations along the member (`s` from its start).
    pub stations: Vec<Station>,
}

/// The outcome of a static run.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticResult {
    /// The converted model.
    pub model: Converted,
    /// Solver output.
    pub solution: Solution,
    /// Per member.
    pub members: Vec<MemberResult>,
}

/// A static run of `sim`.
pub fn run_static(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    sim: &Simulation,
) -> Result<StaticResult, String> {
    let model = convert(project, linked, asm, sim)?;
    static_of(model, sim)
}

/// The static run of a model already converted (needs no document, so it
/// can run on a worker thread).
pub fn static_of(model: Converted, sim: &Simulation) -> Result<StaticResult, String> {
    if model.model.held.is_empty() && model.model.skew.is_empty() {
        return Err("add a constraint first".into());
    }
    if model.model.loads.is_empty() {
        return Err("add a load first".into());
    }
    let points = sim.beam_points.max(2) as usize;
    let solution = model.model.solve_static(points)?;
    let mut members = Vec::with_capacity(model.lines.len());
    for (i, l) in model.lines.iter().enumerate() {
        let len = l.length();
        let mut stations: Vec<Station> = Vec::new();
        for p in model.pieces.iter().filter(|p| p.line == i) {
            for st in &solution.beams[p.beam] {
                let mut x = *st;
                x.s += p.from;
                stations.push(x);
            }
        }
        // A station shared by two pieces stays only where the forces do
        // not jump: both are kept for the diagrams, in order.
        stations.sort_by(|a, b| a.s.total_cmp(&b.s));
        let _ = len;
        members.push(MemberResult {
            member: l.member,
            line: i,
            stations,
        });
    }
    Ok(StaticResult {
        model,
        solution,
        members,
    })
}

/// The outcome of a modal run.
#[derive(Clone, Debug, PartialEq)]
pub struct ModalResult {
    /// The converted model.
    pub model: Converted,
    /// The modes, lowest first.
    pub modes: Vec<Mode>,
}

/// A modal run of `sim` (no loads needed; a free frame shows its rigid modes).
pub fn run_modes(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    sim: &Simulation,
    count: usize,
) -> Result<ModalResult, String> {
    modes_of(convert(project, linked, asm, sim)?, count)
}

/// The modal run of a model already converted (see [`static_of`]).
pub fn modes_of(model: Converted, count: usize) -> Result<ModalResult, String> {
    let modes = model.model.solve_modes(count, MODAL_PIECES)?;
    Ok(ModalResult { model, modes })
}

/// The outcome of a run.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Static.
    Static(Box<StaticResult>),
    /// Modal.
    Modal(Box<ModalResult>),
}

impl Outcome {
    /// The converted model it was solved on.
    pub fn model(&self) -> &Converted {
        match self {
            Outcome::Static(r) => &r.model,
            Outcome::Modal(r) => &r.model,
        }
    }
}

/// A beam as it was when the results were made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedBeam {
    /// The member.
    pub member: u32,
    /// Its name then.
    pub name: String,
    /// Start of its axis.
    pub start: [Real; 3],
    /// End.
    pub end: [Real; 3],
    /// The section's X axis.
    pub u: [Real; 3],
    /// Section numbers.
    pub section: BeamSection,
    /// Material numbers.
    pub material: BeamMaterial,
    /// Half the section's larger side.
    pub reach: Real,
    /// Yield strength, MPa.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub yield_strength: Option<Real>,
    /// The material's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material_name: Option<String>,
    /// The section's name.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub section_name: String,
}

impl SavedBeam {
    fn of(l: &BeamLine) -> Self {
        let a = |p: &Vector3| [p.x, p.y, p.z];
        Self {
            member: l.member,
            name: l.name.clone(),
            start: a(&l.start.coords),
            end: a(&l.end.coords),
            u: a(&l.u),
            section: l.section,
            material: l.material,
            reach: l.reach,
            yield_strength: l.yield_strength,
            material_name: l.material_name.clone(),
            section_name: l.section_name.clone(),
        }
    }

    fn line(&self) -> BeamLine {
        let p = |a: &[Real; 3]| Point3::new(a[0], a[1], a[2]);
        BeamLine {
            member: self.member,
            name: self.name.clone(),
            start: p(&self.start),
            end: p(&self.end),
            u: Vector3::new(self.u[0], self.u[1], self.u[2]),
            section: self.section,
            material: self.material,
            reach: self.reach,
            yield_strength: self.yield_strength,
            material_name: self.material_name.clone(),
            section_name: self.section_name.clone(),
        }
    }

    /// Does the beam `l` still stand where this one stood, with the same
    /// numbers?
    fn matches(&self, l: &BeamLine) -> bool {
        let near = |a: &[Real; 3], b: &Point3| (Point3::new(a[0], a[1], a[2]) - b).norm() <= 1e-6;
        let same = |a: Real, b: Real| (a - b).abs() <= 1e-9 * a.abs().max(b.abs()).max(1e-300);
        let (c, d) = (&self.section, &l.section);
        let (m, n) = (&self.material, &l.material);
        near(&self.start, &l.start)
            && near(&self.end, &l.end)
            && [
                (c.area, d.area),
                (c.iu, d.iu),
                (c.iv, d.iv),
                (c.j, d.j),
                (m.e, n.e),
                (m.g, n.g),
                (m.rho, n.rho),
            ]
            .iter()
            .all(|(a, b)| same(*a, *b))
    }
}

/// A beam of the solved model: a piece of a member between two nodes.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedPiece {
    /// Index in [`SimResults::beams`].
    pub line: usize,
    /// Where it starts along the member.
    pub from: Real,
    /// Where it ends.
    pub to: Real,
    /// Its nodes.
    pub nodes: [usize; 2],
}

/// The numbers a run found.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum SavedOutcome {
    /// A static run.
    Static {
        /// Stations per beam, in the order of [`SimResults::beams`].
        stations: Vec<Vec<Station>>,
        /// Displacement and rotation per node.
        displacements: Vec<[Real; 6]>,
        /// Reaction per held constraint ([`SimResults::held`]).
        reactions: Vec<[Real; 6]>,
        /// Reaction along each beam-axis constraint ([`SimResults::held_skew`]).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        skew_reactions: Vec<Real>,
    },
    /// A modal run.
    Modal {
        /// The modes, lowest first.
        modes: Vec<Mode>,
    },
}

/// The last results of a simulation, saved with it so they can be reviewed
/// later without solving again: the model they were solved on, the numbers,
/// the solver's warnings and the inputs they came from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SimResults {
    /// The simulation as it was run ([`Simulation::inputs`]).
    pub inputs: Simulation,
    /// When, seconds since 1970 (UTC).
    #[serde(default)]
    pub ran_at: u64,
    /// The beams.
    pub beams: Vec<SavedBeam>,
    /// Node positions.
    pub nodes: Vec<[Real; 3]>,
    /// The model's beams.
    pub pieces: Vec<SavedPiece>,
    /// Rigid links (parent, child).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<[usize; 2]>,
    /// Held constraints: index in the simulation, node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held: Vec<[usize; 2]>,
    /// Constraints held along a beam's axis: index in the simulation, node.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held_skew: Vec<[usize; 2]>,
    /// The numbers.
    pub outcome: SavedOutcome,
    /// What the conversion and the solver warned about.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// What changed since results were made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stale {
    /// The simulation's inputs changed.
    pub inputs: bool,
    /// Members whose beam moved, changed or left (or is new).
    pub beams: Vec<u32>,
    /// Nodes of the current model with no node of the results there.
    pub nodes: Vec<usize>,
}

impl Stale {
    /// Nothing changed.
    pub fn is_current(&self) -> bool {
        !self.inputs && self.beams.is_empty() && self.nodes.is_empty()
    }
}

impl SimResults {
    fn model_of(sim: &Simulation, c: &Converted, ran_at: u64) -> (Self, Vec<[usize; 2]>) {
        let skew_nodes: Vec<[usize; 2]> = c
            .held_skew
            .iter()
            .zip(&c.model.skew)
            .map(|(k, (n, _))| [*k, *n])
            .collect();
        let me = Self {
            inputs: sim.inputs(),
            ran_at,
            beams: c.lines.iter().map(SavedBeam::of).collect(),
            nodes: c.model.nodes.iter().map(|p| [p.x, p.y, p.z]).collect(),
            pieces: c
                .pieces
                .iter()
                .map(|p| SavedPiece {
                    line: p.line,
                    from: p.from,
                    to: p.to,
                    nodes: [c.model.beams[p.beam].start, c.model.beams[p.beam].end],
                })
                .collect(),
            links: c.model.links.iter().map(|l| [l.parent, l.child]).collect(),
            held: c.held.iter().map(|(k, n)| [*k, *n]).collect(),
            held_skew: Vec::new(),
            outcome: SavedOutcome::Modal { modes: Vec::new() },
            warnings: c.warnings.clone(),
        };
        (me, skew_nodes)
    }

    /// The results of a static run of `sim`.
    pub fn of_static(sim: &Simulation, r: &StaticResult, ran_at: u64) -> Self {
        let (mut me, skew) = Self::model_of(sim, &r.model, ran_at);
        me.held_skew = skew;
        let mut stations = vec![Vec::new(); r.model.lines.len()];
        for m in &r.members {
            stations[m.line] = m.stations.clone();
            let l = &r.model.lines[m.line];
            if let Some(y) = l.yield_strength {
                let big = m
                    .stations
                    .iter()
                    .map(|s| s.s_max(&l.section).abs().max(s.s_min(&l.section).abs()))
                    .fold(0.0, Real::max);
                if big > y {
                    me.warnings.push(format!(
                        "{}: stress {big:.1} MPa is above the yield strength {y:.0} MPa",
                        l.name
                    ));
                }
            }
        }
        me.outcome = SavedOutcome::Static {
            stations,
            displacements: r.solution.nodes.clone(),
            reactions: r.solution.reactions.clone(),
            skew_reactions: r.solution.skew_reactions.clone(),
        };
        me
    }

    /// The results of a modal run of `sim`.
    pub fn of_modal(sim: &Simulation, r: &ModalResult, ran_at: u64) -> Self {
        let (mut me, skew) = Self::model_of(sim, &r.model, ran_at);
        me.held_skew = skew;
        me.outcome = SavedOutcome::Modal {
            modes: r.modes.clone(),
        };
        me
    }

    /// The results of a run.
    pub fn of(sim: &Simulation, r: &Outcome, ran_at: u64) -> Self {
        match r {
            Outcome::Static(x) => Self::of_static(sim, x, ran_at),
            Outcome::Modal(x) => Self::of_modal(sim, x, ran_at),
        }
    }

    /// The run again, as the view and the report read it (nothing solved).
    pub fn restore(&self) -> Outcome {
        let lines: Vec<BeamLine> = self.beams.iter().map(SavedBeam::line).collect();
        let mut model = Model {
            nodes: self
                .nodes
                .iter()
                .map(|p| V3::new(p[0], p[1], p[2]))
                .collect(),
            links: self
                .links
                .iter()
                .map(|l| RigidLink {
                    parent: l[0],
                    child: l[1],
                })
                .collect(),
            ..Default::default()
        };
        let mut pieces = Vec::new();
        for p in &self.pieces {
            let Some(l) = lines.get(p.line) else {
                continue;
            };
            pieces.push(Piece {
                line: p.line,
                beam: model.beams.len(),
                from: p.from,
                to: p.to,
            });
            model.beams.push(Beam {
                start: p.nodes[0],
                end: p.nodes[1],
                u: l.u,
                section: l.section,
                material: l.material,
                release_start: [false; 6],
                release_end: [false; 6],
            });
        }
        model.held = self
            .held
            .iter()
            .filter_map(|[k, n]| Some((*n, self.inputs.constraints.get(*k)?.hold.dofs())))
            .collect();
        let c = Converted {
            lines,
            skipped: Vec::new(),
            model,
            pieces,
            held: self.held.iter().map(|[k, n]| (*k, *n)).collect(),
            held_skew: self.held_skew.iter().map(|[k, _]| *k).collect(),
            warnings: self.warnings.clone(),
        };
        match &self.outcome {
            SavedOutcome::Static {
                stations,
                displacements,
                reactions,
                skew_reactions,
            } => {
                let members = stations
                    .iter()
                    .enumerate()
                    .filter_map(|(i, st)| {
                        Some(MemberResult {
                            member: c.lines.get(i)?.member,
                            line: i,
                            stations: st.clone(),
                        })
                    })
                    .collect();
                Outcome::Static(Box::new(StaticResult {
                    model: c,
                    solution: Solution {
                        nodes: displacements.clone(),
                        beams: Vec::new(),
                        reactions: reactions.clone(),
                        skew_reactions: skew_reactions.clone(),
                    },
                    members,
                }))
            }
            SavedOutcome::Modal { modes } => Outcome::Modal(Box::new(ModalResult {
                model: c,
                modes: modes.clone(),
            })),
        }
    }

    /// What changed since: the simulation `sim` now and the model `now` it
    /// converts to (`None` when it does not convert any more).
    pub fn stale(&self, sim: &Simulation, now: Option<&Converted>) -> Stale {
        let mut out = Stale {
            inputs: self.inputs != sim.inputs(),
            ..Default::default()
        };
        let Some(now) = now else {
            out.beams = self.beams.iter().map(|b| b.member).collect();
            return out;
        };
        for b in &self.beams {
            let ok = now
                .lines
                .iter()
                .find(|l| l.member == b.member)
                .is_some_and(|l| b.matches(l));
            if !ok {
                out.beams.push(b.member);
            }
        }
        for l in &now.lines {
            if !self.beams.iter().any(|b| b.member == l.member) {
                out.beams.push(l.member);
            }
        }
        for (i, p) in now.model.nodes.iter().enumerate() {
            let seen = self
                .nodes
                .iter()
                .any(|q| (V3::new(q[0], q[1], q[2]) - p).norm() <= SAME_POINT);
            if !seen {
                out.nodes.push(i);
            }
        }
        out
    }
}

/// The safety factor to yield a report calls enough.
const SAFE: Real = 1.5;

/// A simulation's Report (spec 7.1a §3.8): its saved results as a
/// calculation record's revision (`design::record`), kept in the document
/// and shown by the calculations' report window: the model (beams, sections,
/// materials, constraints, loads), the results (displacement, stresses,
/// safety factor, reactions or the frequencies), the warnings and the
/// diagrams along the beams. `diagrams` are the quantities drawn per beam
/// besides displacement and the bending moments.
pub fn report(name: &str, r: &SimResults, diagrams: &[Quantity]) -> Revision {
    let sim = &r.inputs;
    let inputs = serde_json::to_value(sim).unwrap_or_default();
    let mut rev = Revision::new("Frame Analysis", inputs);
    let modal = matches!(sim.kind, SimKind::Modal { .. });
    rev.method = format!(
        "{} analysis of the frame as straight Euler-Bernoulli beams on the members' centroid axes \
         (six unknowns per node, releases condensed out of each beam, rigid links), solved {}. \
         Stresses: Smax = N/A + |Mx|/Wx + |My|/Wy; shear as the mean over the shear area; \
         torsion T = |Mz|/Wt.",
        if modal { "Modal" } else { "Linear static" },
        when_text(r.ran_at),
    );
    rev.note = format!("Simulation {name}");
    let f = |v: Real| format!("{v:.4}");
    rev.input("Simulation", "", if modal { "Modal" } else { "Static" }, "");
    rev.input("Beam points", "", &sim.beam_points.to_string(), "");
    rev.input(
        "Rigid links within",
        "",
        &if sim.auto_links {
            format!("{:.0}", sim.tolerance * 100.0)
        } else {
            "off".into()
        },
        "% of section size",
    );
    for b in &r.beams {
        let l = b.line();
        rev.input(
            &format!("Beam {}", b.name),
            "",
            &format!(
                "{} L {:.1} mm, A {:.1} mm², Ix {:.4e} mm⁴, Iy {:.4e} mm⁴, J {:.4e} mm⁴; {} E {:.0} MPa",
                b.section_name,
                l.length(),
                b.section.area,
                b.section.iu,
                b.section.iv,
                b.section.j,
                b.material_name.as_deref().unwrap_or("material"),
                b.material.e
            ),
            "",
        );
    }
    let beam_name = |m: u32| {
        r.beams
            .iter()
            .find(|b| b.member == m)
            .map_or_else(|| format!("member {m}"), |b| b.name.clone())
    };
    let place = |a: &At| {
        let len = r
            .beams
            .iter()
            .find(|b| b.member == a.member)
            .map_or(0.0, |b| b.line().length());
        match a.rel {
            Some(x) => format!("{} at {:.3} of its length", beam_name(a.member), x),
            None => format!("{} at {:.1} mm", beam_name(a.member), a.along(len)),
        }
    };
    for (i, c) in sim
        .constraints
        .iter()
        .enumerate()
        .filter(|c| !c.1.suppressed)
    {
        rev.input(
            &format!("{}:{}", c.hold.label(), i + 1),
            "",
            &place(&c.at),
            "",
        );
    }
    for (i, l) in sim.loads.iter().enumerate().filter(|l| !l.1.suppressed) {
        let what = match &l.kind {
            FaLoadKind::Force { at, f: v, local } => match local {
                Some(x) => format!(
                    "{}: {:.1}, {:.1}, {:.1} N in the beam's axes",
                    place(at),
                    x[0],
                    x[1],
                    x[2]
                ),
                None => format!("{}: {:.1}, {:.1}, {:.1} N", place(at), v[0], v[1], v[2]),
            },
            FaLoadKind::Moment { at, m } => format!(
                "{}: {:.1}, {:.1}, {:.1} N m",
                place(at),
                m[0] / 1000.0,
                m[1] / 1000.0,
                m[2] / 1000.0
            ),
            FaLoadKind::AxialMoment { at, m } => format!("{}: {:.1} N m", place(at), m / 1000.0),
            FaLoadKind::BendingMoment { at, m, angle } => format!(
                "{}: {:.1} N m at {:.1}°",
                place(at),
                m / 1000.0,
                angle.to_degrees()
            ),
            FaLoadKind::Continuous {
                member,
                from,
                to,
                q,
            } => {
                let stretch = if *to >= Real::MAX / 2.0 {
                    "the whole beam".to_owned()
                } else {
                    format!("{from:.1}..{to:.1} mm")
                };
                format!(
                    "{} over {stretch}: {:.3}, {:.3}, {:.3} N/mm",
                    beam_name(*member),
                    q[0],
                    q[1],
                    q[2]
                )
            }
            FaLoadKind::Gravity { g } => format!("{:.1}, {:.1}, {:.1} mm/s²", g[0], g[1], g[2]),
        };
        rev.input(&format!("{}:{}", l.kind.label(), i + 1), "", &what, "");
    }
    match r.restore() {
        Outcome::Static(s) => {
            let disp = largest(&s.members, |_, st| {
                Quantity::Displacement.of(st, &st_section())
            });
            rev.result(ResultRow::new(
                "Largest displacement",
                format!("{} mm", f(disp)),
            ));
            let stress = largest(&s.members, |m, st| {
                let c = s.model.lines[m.line].section;
                st.s_max(&c).abs().max(st.s_min(&c).abs())
            });
            rev.result(
                ResultRow::new("Largest normal stress", format!("{stress:.2} MPa"))
                    .formula("Smax = N/A + |Mx|/Wx + |My|/Wy, largest over every station"),
            );
            // The safety factor of each beam to its own material's yield.
            let mut worst: Option<(Real, String)> = None;
            for m in &s.members {
                let l = &s.model.lines[m.line];
                let Some(y) = l.yield_strength else {
                    continue;
                };
                let big = m
                    .stations
                    .iter()
                    .map(|st| st.s_max(&l.section).abs().max(st.s_min(&l.section).abs()))
                    .fold(0.0, Real::max);
                if big > 0.0 && worst.as_ref().is_none_or(|w| y / big < w.0) {
                    worst = Some((y / big, format!("{}: Re {y:.0} MPa / {big:.2} MPa", l.name)));
                }
            }
            if let Some((n, how)) = worst {
                let status = if n >= SAFE {
                    Status::Ok
                } else if n >= 1.0 {
                    Status::Warning
                } else {
                    Status::Fail
                };
                rev.result(
                    ResultRow::new("Safety factor to yield", format!("{n:.2} (≥ {SAFE})"))
                        .formula(format!("n = Re / Smax = {how}"))
                        .status(status),
                );
            }
            for m in &s.members {
                let l = &s.model.lines[m.line];
                let big = |q: Quantity| {
                    m.stations
                        .iter()
                        .map(|st| q.of(st, &l.section).abs())
                        .fold(0.0, Real::max)
                };
                rev.result(ResultRow::new(
                    format!("{}: Fz, Mx, My, Mz", l.name),
                    format!(
                        "{:.1} N, {:.2} N m, {:.2} N m, {:.2} N m",
                        big(Quantity::Fz),
                        big(Quantity::Mx),
                        big(Quantity::My),
                        big(Quantity::Mz)
                    ),
                ));
            }
            for ((k, _), v) in s.model.held.iter().zip(&s.solution.reactions) {
                let label = sim.constraints.get(*k).map_or("", |c| c.hold.label());
                rev.result(ResultRow::new(
                    format!("Reaction {label}:{}", k + 1),
                    format!(
                        "F {:.1}, {:.1}, {:.1} N; M {:.2}, {:.2}, {:.2} N m",
                        v[0],
                        v[1],
                        v[2],
                        v[3] / 1000.0,
                        v[4] / 1000.0,
                        v[5] / 1000.0
                    ),
                ));
            }
            for (k, v) in s.model.held_skew.iter().zip(&s.solution.skew_reactions) {
                rev.result(ResultRow::new(
                    format!("Reaction Floating:{}", k + 1),
                    format!("{v:.1} N along its beam axis"),
                ));
            }
            // The diagrams along each beam, as pictures in the report.
            let mut shown = vec![Quantity::Displacement, Quantity::Mx, Quantity::My];
            for q in diagrams {
                if !shown.contains(q) {
                    shown.push(*q);
                }
            }
            for m in s.members.iter().take(REPORT_BEAMS) {
                let l = &s.model.lines[m.line];
                let x: Vec<Real> = m.stations.iter().map(|st| st.s).collect();
                for q in &shown {
                    let y: Vec<Real> = m.stations.iter().map(|st| q.of(st, &l.section)).collect();
                    rev.graphs.push(Graph::sampled(
                        &format!("{}: {}", l.name, q.label()),
                        "mm",
                        q.unit(),
                        &x,
                        &y,
                        1.0,
                        200,
                    ));
                }
            }
            if s.members.len() > REPORT_BEAMS {
                rev.message(
                    format!(
                        "Diagrams of the first {REPORT_BEAMS} of {} beams; Beam Detail shows any beam",
                        s.members.len()
                    ),
                    Status::Info,
                );
            }
        }
        Outcome::Modal(m) => {
            for (i, md) in m.modes.iter().enumerate() {
                rev.result(ResultRow::new(
                    format!("F{}", i + 1),
                    format!("{:.3} Hz", md.hz),
                ));
            }
            for (k, md) in m.modes.iter().enumerate().take(4) {
                for p in m.model.pieces.iter().take(REPORT_BEAMS) {
                    let Some(pts) = md.along.get(p.beam) else {
                        continue;
                    };
                    let l = &m.model.lines[p.line];
                    let x: Vec<Real> = pts.iter().map(|(s, _)| p.from + s).collect();
                    let y: Vec<Real> = pts
                        .iter()
                        .map(|(_, d)| (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt())
                        .collect();
                    rev.graphs.push(Graph::sampled(
                        &format!("F{} {:.2} Hz: {} (shape, largest 1)", k + 1, md.hz, l.name),
                        "mm",
                        "",
                        &x,
                        &y,
                        1.0,
                        200,
                    ));
                }
            }
        }
    }
    for w in &r.warnings {
        rev.message(w.clone(), Status::Warning);
    }
    rev
}

/// Beams whose diagrams a report draws.
const REPORT_BEAMS: usize = 12;

/// A section of unit numbers (for the displacement, which reads none).
fn st_section() -> BeamSection {
    BeamSection {
        area: 1.0,
        iu: 1.0,
        iv: 1.0,
        j: 1.0,
        wu: 1.0,
        wv: 1.0,
        wt: 1.0,
        au: 1.0,
        av: 1.0,
    }
}

/// A time in seconds since 1970 as UTC text.
fn when_text(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    format!(
        "{} {:02}:{:02} UTC",
        crate::document::iprops::date_of_days_pub(days),
        rest / 3600,
        rest % 3600 / 60
    )
}

/// Seconds since 1970, for [`SimResults::ran_at`].
pub fn now_seconds() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Elements per beam for the modal run.
const MODAL_PIECES: usize = 8;

/// The largest values over all members (for colours and the status bar).
pub fn largest(members: &[MemberResult], read: impl Fn(&MemberResult, &Station) -> Real) -> Real {
    members
        .iter()
        .flat_map(|m| m.stations.iter().map(move |s| (m, s)))
        .map(|(m, s)| read(m, s).abs())
        .fold(0.0, Real::max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::frame::{InsertOptions, Skeleton, insert};
    use crate::document::{DocRef, DocumentId};
    use crate::kernel::Transform3;
    use crate::part::frame::Library;
    use crate::part::{OriginPlane, PartDocument, SketchOptions, SketchPlacement};
    use crate::sketch::Point2;

    fn opts() -> InsertOptions {
        InsertOptions {
            family: "Square hollow section (EN 10219)".into(),
            size: "40x40x3".into(),
            material: Some("Steel S235".into()),
            orientation: Default::default(),
            corners: Default::default(),
            layout: Default::default(),
            appearance: None,
            appearance_to_part: false,
        }
    }

    type Line2 = ((Real, Real), (Real, Real));

    /// Lines of an XZ-free sketch (XY plane), each a member.
    fn frame_of(lines: &[Line2]) -> (Project, DocumentId, Vec<u32>) {
        let mut sk = PartDocument::default();
        let o = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let i = sk
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        let ids: Vec<_> = lines
            .iter()
            .map(|(a, b)| {
                sk.sketches[i]
                    .sketch
                    .add_line(Point2::new(a.0, a.1), Point2::new(b.0, b.1))
            })
            .collect();
        let sketch = sk.sketches[i].id.clone();
        let mut p = Project::new("T");
        let skd = p.add_document("Skeleton", DocumentData::Part(sk));
        let mut a = AssemblyDocument::default();
        a.place(
            DocRef::local(skd),
            "Skeleton:1",
            Transform3::identity(),
            true,
        );
        let aid = p.add_document("Frame", DocumentData::Assembly(a));
        let list: Vec<Skeleton> = ids
            .into_iter()
            .map(|line| Skeleton::SketchLine {
                occurrence: 1,
                sub: Vec::new(),
                sketch: sketch.clone(),
                line,
            })
            .collect();
        let (_, occs) = insert(
            &mut p,
            &Linked::new(),
            aid,
            &list,
            &opts(),
            Library::builtin(),
            None,
        )
        .unwrap();
        (p, aid, occs)
    }

    fn asm(p: &Project, id: DocumentId) -> &AssemblyDocument {
        match &p.document(id).unwrap().data {
            DocumentData::Assembly(a) => a,
            _ => panic!("not an assembly"),
        }
    }

    fn sim() -> Simulation {
        Simulation::new("Simulation:1", SimKind::Static)
    }

    fn fixed(member: u32, s: Real) -> FaConstraint {
        FaConstraint {
            at: At::new(member, s),
            hold: Hold::Fixed,
            suppressed: false,
        }
    }

    fn force(member: u32, s: Real, f: [Real; 3]) -> FaLoad {
        FaLoad {
            kind: FaLoadKind::Force {
                at: At::new(member, s),
                f,
                local: None,
            },
            suppressed: false,
        }
    }

    fn close(got: Real, want: Real, rel: Real, what: &str) {
        assert!(
            (got - want).abs() <= rel * want.abs().max(1e-9),
            "{what}: got {got}, want {want}"
        );
    }

    /// A cantilever member: the section's own numbers and the steel's come
    /// through; tip deflection PL³/3EI.
    #[test]
    fn a_member_is_a_cantilever() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.loads.push(force(occ[0], 1000.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let l = &r.model.lines[0];
        close(l.material.e, 210_000.0, 0.03, "E");
        // EN 10219: SHS 40x40x3, I = 9.32 cm⁴.
        close(l.section.iu, 9.32e4, 0.01, "I");
        let want = -1000.0 * 1000.0_f64.powi(3) / (3.0 * l.material.e * l.section.iu);
        let tip = r.members[0].stations.last().unwrap();
        close(tip.displacement[2], want, 1e-6, "tip");
        // The root stress is M / W.
        let root = r.members[0].stations[0];
        close(
            root.s_max(&l.section),
            1000.0 * 1000.0 / l.section.wu,
            1e-6,
            "stress",
        );
    }

    /// A crossing and a T make nodes of their own: two members joined at
    /// the middle of a third carry a load down to both supports.
    #[test]
    fn crossing_beams_share_a_node() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0)), ((500.0, 0.0), (500.0, 800.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.constraints.push(fixed(occ[0], 1000.0));
        s.loads.push(force(occ[1], 800.0, [0.0, 0.0, -500.0]));
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        // 4 nodes (three ends, the junction) and 3 beams; no rigid link.
        assert_eq!(c.model.nodes.len(), 4);
        assert_eq!(c.model.beams.len(), 3);
        assert!(c.model.links.is_empty());
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let sum: Real = r.solution.reactions.iter().map(|x| x[2]).sum();
        close(sum, 500.0, 1e-9, "the supports carry the load");
    }

    /// A member beside another, nearer than the tolerance, is joined by a
    /// rigid link; below the tolerance it stands alone.
    #[test]
    fn near_beams_are_rigidly_linked() {
        let (p, a, _) = frame_of(&[((0.0, 0.0), (1000.0, 0.0)), ((500.0, 60.0), (500.0, 800.0))]);
        let mut s = sim();
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        assert_eq!(c.model.links.len(), 1);
        s.tolerance = 0.5;
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        assert!(c.model.links.is_empty());
    }

    /// Curved members are listed, not converted.
    #[test]
    fn a_frame_without_a_constraint_or_load_is_refused() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        assert!(run_static(&p, &Linked::new(), asm(&p, a), &s).is_err());
        s.constraints.push(fixed(occ[0], 0.0));
        let e = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap_err();
        assert!(e.contains("load"), "{e}");
    }

    /// A load inside the member keeps its place: Pab/L at the load's station.
    #[test]
    fn a_load_inside_a_member() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1500.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(FaConstraint {
            at: At::new(occ[0], 0.0),
            hold: Hold::Custom {
                dofs: [true, true, true, true, false, false],
            },
            suppressed: false,
        });
        s.constraints.push(FaConstraint {
            at: At::new(occ[0], 1500.0),
            hold: Hold::Custom {
                dofs: [false, true, true, false, false, false],
            },
            suppressed: false,
        });
        s.loads.push(force(occ[0], 500.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let st = r.members[0]
            .stations
            .iter()
            .find(|x| (x.s - 500.0).abs() < 1e-3)
            .unwrap();
        close(st.mu.abs(), 1000.0 * 500.0 * 1000.0 / 1500.0, 1e-9, "Pab/L");
    }

    /// A release at a member's end carries no moment there.
    #[test]
    fn a_release_is_applied_to_the_member_end() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.constraints.push(fixed(occ[0], 1000.0));
        s.releases.push(FaRelease {
            member: occ[0],
            start: [false; 6],
            end: [false, false, false, false, true, true],
        });
        s.loads.push(force(occ[0], 500.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let end = r.members[0].stations.last().unwrap();
        assert!(end.mu.abs() < 1e-6, "{}", end.mu);
    }

    /// Create Rigid Links off: near beams stay apart.
    #[test]
    fn rigid_links_can_be_left_out() {
        let (p, a, _) = frame_of(&[((0.0, 0.0), (1000.0, 0.0)), ((500.0, 60.0), (500.0, 800.0))]);
        let mut s = sim();
        s.auto_links = false;
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        assert!(c.model.links.is_empty());
        // A simulation saved before the option has it on.
        let old: Simulation = serde_json::from_str(r#"{"name":"S"}"#).unwrap();
        assert!(old.auto_links);
        assert_eq!(old.beam_points, 21);
    }

    /// A relative offset is a fraction of the beam: Pab/L at the middle of a
    /// 1500 mm beam, and the absolute distance kept for older builds.
    #[test]
    fn a_relative_offset_follows_the_beam() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1500.0, 0.0))]);
        let mut s = sim();
        let hold = |at: At, dofs: Dofs| FaConstraint {
            at,
            hold: Hold::Custom { dofs },
            suppressed: false,
        };
        s.constraints.push(hold(
            At::new(occ[0], 0.0),
            [true, true, true, true, false, false],
        ));
        s.constraints.push(hold(
            At {
                member: occ[0],
                s: 9.0,
                rel: Some(1.0),
            },
            [false, true, true, false, false, false],
        ));
        s.loads.push(FaLoad {
            kind: FaLoadKind::Force {
                at: At {
                    member: occ[0],
                    s: 1.0,
                    rel: Some(0.5),
                },
                f: [0.0, 0.0, -1000.0],
                local: None,
            },
            suppressed: false,
        });
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let mid = r.members[0]
            .stations
            .iter()
            .find(|x| (x.s - 750.0).abs() < 1e-3)
            .unwrap();
        close(mid.mu.abs(), 1000.0 * 1500.0 / 4.0, 1e-9, "PL/4");
        let t = serde_json::to_string(&s).unwrap();
        assert!(t.contains("\"rel\":0.5"), "{t}");
    }

    /// A force in the beam's axes: along Z it is pure tension, along the
    /// section's X a shear of the same size, whatever way the member lies.
    #[test]
    fn a_force_in_the_beams_axes() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (700.0, 700.0))]);
        let local = |v: [Real; 3]| {
            let mut s = sim();
            s.constraints.push(fixed(occ[0], 0.0));
            s.loads.push(FaLoad {
                kind: FaLoadKind::Force {
                    at: At::new(occ[0], 1e9),
                    f: [0.0; 3],
                    local: Some(v),
                },
                suppressed: false,
            });
            run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap()
        };
        let r = local([0.0, 0.0, 800.0]);
        let root = r.members[0].stations[0];
        close(root.n, 800.0, 1e-9, "tension");
        assert!(root.mu.abs() + root.mv.abs() < 1e-6);
        let r = local([300.0, 0.0, 0.0]);
        let root = r.members[0].stations[0];
        close(root.fu.abs(), 300.0, 1e-9, "shear along X");
        assert!(root.fv.abs() + root.n.abs() < 1e-6);
    }

    /// Floating Pinned in the beam's axes: a roller holding the beam's own
    /// vertical axis carries half a middle load.
    #[test]
    fn a_floating_pin_in_the_beams_axes() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1200.0, 0.0))]);
        let mut s = sim();
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let up = c.lines[0]
            .axes()
            .iter()
            .position(|v| v.z.abs() > 0.99)
            .unwrap() as u8;
        s.constraints.push(FaConstraint {
            at: At::new(occ[0], 0.0),
            hold: Hold::Custom {
                dofs: [true, true, true, true, false, false],
            },
            suppressed: false,
        });
        s.constraints.push(FaConstraint {
            at: At::new(occ[0], 1200.0),
            hold: Hold::Custom {
                dofs: [false, true, false, false, false, false],
            },
            suppressed: false,
        });
        s.constraints.push(FaConstraint {
            at: At::new(occ[0], 1200.0),
            hold: Hold::Floating {
                axis: up,
                beam: true,
            },
            suppressed: false,
        });
        s.loads.push(force(occ[0], 600.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        assert_eq!(r.model.held_skew, vec![2]);
        close(r.solution.skew_reactions[0].abs(), 500.0, 1e-9, "roller");
        let mid = r.members[0]
            .stations
            .iter()
            .find(|x| (x.s - 600.0).abs() < 1e-3)
            .unwrap();
        close(
            mid.mu.abs().max(mid.mv.abs()),
            1000.0 * 1200.0 / 4.0,
            1e-9,
            "PL/4",
        );
    }

    /// Results are saved with the simulation and come back the same; they
    /// are out of date when the simulation or the frame changes.
    #[test]
    fn results_are_kept_and_marked_out_of_date() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.loads.push(force(occ[0], 1000.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        s.results = Some(Box::new(SimResults::of_static(&s, &r, 1)));
        let t = serde_json::to_string(&s).unwrap();
        let back: Simulation = serde_json::from_str(&t).unwrap();
        assert_eq!(back, s);
        let saved = back.results.as_deref().unwrap();
        let Outcome::Static(again) = saved.restore() else {
            panic!("a static result");
        };
        assert_eq!(again.members, r.members);
        assert_eq!(again.solution.reactions, r.solution.reactions);
        assert_eq!(again.model.lines, r.model.lines);
        assert!(back.current_results().is_some());
        let c = convert(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        assert!(saved.stale(&s, Some(&c)).is_current());
        // A renamed simulation and a new diagram keep them current.
        let mut renamed = back.clone();
        renamed.name = "Other".into();
        renamed.diagrams.push(UserDiagram {
            quantity: Quantity::Mx,
            members: Vec::new(),
            scale: 1.0,
        });
        assert!(renamed.current_results().is_some());
        // Another load does not.
        let mut changed = back.clone();
        changed.loads[0].suppressed = true;
        assert!(changed.current_results().is_none());
        assert!(saved.stale(&changed, Some(&c)).inputs);
        // A longer member: its beam and its far node are out of date.
        let (p2, a2, _) = frame_of(&[((0.0, 0.0), (1200.0, 0.0))]);
        let mut s2 = s.clone();
        s2.constraints[0].at.member = asm(&p2, a2).frames[0].members[0].occurrence;
        let c2 = convert(&p2, &Linked::new(), asm(&p2, a2), &s2).unwrap();
        let st = saved.stale(&s, Some(&c2));
        assert!(!st.beams.is_empty());
        assert_eq!(st.nodes.len(), 1);
    }

    /// A modal run keeps its frequencies and shapes along the beams.
    #[test]
    fn modal_results_are_kept() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = Simulation::new("M", SimKind::Modal { count: 3 });
        s.constraints.push(fixed(occ[0], 0.0));
        let r = run_modes(&p, &Linked::new(), asm(&p, a), &s, 3).unwrap();
        let saved = SimResults::of_modal(&s, &r, 2);
        let t = serde_json::to_string(&saved).unwrap();
        let back: SimResults = serde_json::from_str(&t).unwrap();
        let Outcome::Modal(m) = back.restore() else {
            panic!("a modal result");
        };
        assert_eq!(m.modes.len(), 3);
        assert_eq!(m.modes[0].hz, r.modes[0].hz);
        assert!(m.modes[0].along[0].len() > 2);
        assert_eq!(m.model.model.beams.len(), r.model.model.beams.len());
    }

    /// A diagram stands off the beam by value × scale along its axis.
    #[test]
    fn a_diagram_follows_its_values() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.loads.push(force(occ[0], 1000.0, [0.0, 0.0, -1000.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let l = &r.model.lines[0];
        let d = diagram_line(l, &r.members[0].stations, Quantity::Mx, 0.1);
        for (base, tip, v) in &d {
            close((tip - base).norm(), v.abs() * 0.1, 1e-9, "ordinate");
        }
        // The root carries the largest moment, 1000 N m.
        close(d[0].2.abs(), 1000.0, 1e-9, "root");
    }

    /// The Report holds the model, the results with the safety factor and
    /// reactions, the diagrams as graphs, and the inputs it came from.
    #[test]
    fn a_report_of_the_saved_results() {
        let (p, a, occ) = frame_of(&[((0.0, 0.0), (1000.0, 0.0))]);
        let mut s = sim();
        s.constraints.push(fixed(occ[0], 0.0));
        s.loads.push(force(occ[0], 1000.0, [0.0, 0.0, -100.0]));
        let r = run_static(&p, &Linked::new(), asm(&p, a), &s).unwrap();
        let saved = SimResults::of_static(&s, &r, 1_700_000_000);
        let rev = report("Simulation:1", &saved, &[Quantity::Fz]);
        let row = |l: &str| rev.results.iter().find(|x| x.label.starts_with(l)).unwrap();
        // Root stress 100 N · 1000 mm / W.
        let w = r.model.lines[0].section.wu;
        assert!(
            row("Largest normal stress")
                .value
                .starts_with(&format!("{:.2}", 1e5 / w))
        );
        assert_eq!(row("Safety factor").status, Status::Ok);
        assert!(row("Reaction Fixed:1").value.contains("100.0"));
        // Displacement, Mx, My and the user's Fz along the one beam.
        assert_eq!(rev.graphs.len(), 4);
        assert!(rev.input_rows.iter().any(|i| i.label == "Force:1"));
        assert_eq!(rev.inputs, serde_json::to_value(s.inputs()).unwrap());
        assert!(rev.html("R").contains("Reaction Fixed:1"));
    }

    /// The reference cases' summary for the report.
    #[test]
    fn the_reference_summary_counts_the_cases() {
        let t = crate::analysis::reference::summary().unwrap();
        assert!(t.starts_with("Checked against: 15 of 15"), "{t}");
    }

    /// A simulation survives a save.
    #[test]
    fn a_simulation_round_trips() {
        let mut s = sim();
        s.constraints.push(fixed(3, 0.0));
        s.loads.push(force(3, 10.0, [1.0, 2.0, 3.0]));
        s.loads.push(FaLoad {
            kind: FaLoadKind::Continuous {
                member: 3,
                from: 0.0,
                to: 100.0,
                q: [0.0, 0.0, -1.0],
            },
            suppressed: true,
        });
        let t = serde_json::to_string(&s).unwrap();
        let back: Simulation = serde_json::from_str(&t).unwrap();
        assert_eq!(back, s);
    }
}
