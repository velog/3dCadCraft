//! The **Loft** feature (Inventor: 3D Model → Create → Loft), see
//! `docs/spec/5.2-loft.md`.
//!
//! A body through sections in order: closed sketch profiles, the outer loop
//! of a planar face, or a point at either end. Two sections give ruled
//! sides, three or more one smooth face per segment through all of them
//! (the exact kernel's `loft`); a point end is a pyramid (`loft_to_point`).

use serde::{Deserialize, Serialize};

use crate::kernel::exact::{self as kx, ExactSolid};
use crate::kernel::{
    BRep, Curve, Plane, Point3, ProfileSegment, Real, Segment2, TessellationOptions, Vector3,
};
use crate::sketch::PointId;

use super::PartSketch;
use super::exact::Fail;
use super::extrude::{ProfileRef, kernel_profile};
use super::params::FeatureParams;
use super::placement::{PlaneRef, WorkGeom};
use super::shell::FaceRef;
use super::sweep::PathRef;
use super::{Operation, Output};

/// One section of a loft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum LoftSection {
    /// A closed region of a sketch.
    Profile {
        /// `id` of the sketch.
        sketch: String,
        /// The region.
        profile: ProfileRef,
    },
    /// A sketch point (first or last section only).
    Point {
        /// `id` of the sketch.
        sketch: String,
        /// The point.
        point: PointId,
    },
    /// The outer loop of a planar face.
    FaceLoop(FaceRef),
    /// A chain of model edges, e.g. a surface's free edges (format revision 41): two such
    /// sections give a surface bridging them (Output Surface).
    Edges(Vec<super::surface_op::SurfEdge>),
}

impl LoftSection {
    /// The sketch it uses.
    pub fn sketch_id(&self) -> Option<&str> {
        match self {
            LoftSection::Profile { sketch, .. } | LoftSection::Point { sketch, .. } => Some(sketch),
            LoftSection::FaceLoop(_) | LoftSection::Edges(_) => None,
        }
    }
}

/// A boundary condition of an end section or a rail (Conditions tab).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConditionKind {
    /// No condition.
    #[default]
    Free,
    /// Tangent (G1) to the neighbouring face.
    Tangent,
    /// At an angle to the section plane.
    Direction,
    /// Smooth (G2) with the neighbouring face.
    Smooth,
    /// A point end: a sharp tip.
    SharpPoint,
    /// A point end: a rounded tip.
    TangentPoint,
    /// A point end: rounded, tangent to a plane.
    TangentToPlane,
}

/// A condition with its angle and weight.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftCondition {
    /// The kind.
    pub kind: ConditionKind,
    /// Angle to the section plane (radians, 0…π; π/2 perpendicular).
    #[serde(default = "right")]
    pub angle: Real,
    /// How far the condition reaches (unitless; see
    /// [`crate::kernel::exact::reach`]).
    #[serde(default = "one")]
    pub weight: Real,
    /// Tangent to Plane (a point section): the plane the tip is tangent to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<PlaneRef>,
}

impl ConditionKind {
    /// Inventor's name of the condition.
    pub fn label(self) -> &'static str {
        match self {
            ConditionKind::Free => "Free",
            ConditionKind::Tangent => "Tangent",
            ConditionKind::Direction => "Direction",
            ConditionKind::Smooth => "Smooth (G2)",
            ConditionKind::SharpPoint => "Sharp Point",
            ConditionKind::TangentPoint => "Tangent",
            ConditionKind::TangentToPlane => "Tangent to Plane",
        }
    }

    /// Whether it uses the Angle field.
    pub fn has_angle(self) -> bool {
        self == ConditionKind::Direction
    }

    /// Whether it uses the Weight field.
    pub fn has_weight(self) -> bool {
        matches!(
            self,
            ConditionKind::Direction
                | ConditionKind::Tangent
                | ConditionKind::Smooth
                | ConditionKind::TangentPoint
                | ConditionKind::TangentToPlane
        )
    }
}

fn right() -> Real {
    std::f64::consts::FRAC_PI_2
}

fn one() -> Real {
    1.0
}

impl Default for LoftCondition {
    fn default() -> Self {
        Self {
            kind: ConditionKind::Free,
            angle: right(),
            weight: one(),
            plane: None,
        }
    }
}

/// What guides the shape between the sections.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum LoftGuide {
    /// Rails (none: the sections alone).
    #[default]
    Rails,
    /// A centre line.
    CenterLine,
    /// Area Loft along a centre line.
    AreaLoft,
}

/// A placed section of an Area Loft.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlacedSection {
    /// Position along the centre line (0…1 when proportional, else mm).
    pub position: Real,
    /// Position as a fraction of the centre line's length.
    #[serde(default)]
    pub proportional: bool,
    /// Area (mm²) or scale factor.
    pub size: Real,
    /// `size` is a scale factor (else an area).
    #[serde(default)]
    pub scale: bool,
    /// Driving (else driven: size follows).
    #[serde(default)]
    pub driving: bool,
}

/// A manual point mapping (Transition tab, a Point Set): one point per
/// section.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MapPoint {
    /// A point on each section, in section order (model space). Kept in
    /// step with `positions` for files read by older builds.
    pub points: Vec<[Real; 3]>,
    /// Where each point lies on its section's outline: 0…1 of the outer
    /// loop's length from its first vertex (Inventor's Position). When set
    /// (one per section) it wins over `points`, so the points follow edits
    /// of the sections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub positions: Vec<Real>,
}

/// A loft through sections.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LoftFeature {
    /// Immutable identity, the prefix of its topology names.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The sections, in order.
    pub sections: Vec<LoftSection>,
    /// Rails, Center Line or Area Loft.
    #[serde(default)]
    pub guide: LoftGuide,
    /// Rails.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rails: Vec<PathRef>,
    /// The centre line (Center Line, Area Loft).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_line: Option<PathRef>,
    /// Placed sections (Area Loft).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub placed: Vec<PlacedSection>,
    /// The last section joins the first (a ring).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed_loop: bool,
    /// No edges between tangent faces.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub merge_tangent_faces: bool,
    /// Conditions by section index (missing: Free).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conditions: Vec<LoftCondition>,
    /// Condition weights reach as [`kx::reach`] (saturating: a heavy weight bends further
    /// without folding the loft back). `false` for a loft saved before it: weight × the
    /// distance to the next section, so old files keep their shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub weight_reach: bool,
    /// Automatic Mapping (Transition tab).
    #[serde(default = "yes")]
    pub automatic_mapping: bool,
    /// Manual point sets (without Automatic Mapping).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub map_points: Vec<MapPoint>,
    /// Boolean operation with the body.
    #[serde(default)]
    pub operation: Operation,
    /// Solid or surface.
    #[serde(default)]
    pub output: Output,
    /// Bodies the operation works on (by body name); empty = the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub solids: Vec<String>,
    /// Parameter names and equations.
    #[serde(default, skip_serializing_if = "FeatureParams::is_empty")]
    pub params: FeatureParams,
    /// The preset the feature was made with (name only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preset: Option<String>,
}

fn yes() -> bool {
    true
}

impl LoftFeature {
    /// A loft through `sections` (id and name are set by
    /// [`super::PartDocument::add_loft`]).
    pub fn new(sections: Vec<LoftSection>) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            sections,
            guide: LoftGuide::Rails,
            rails: Vec::new(),
            center_line: None,
            placed: Vec::new(),
            closed_loop: false,
            merge_tangent_faces: false,
            conditions: Vec::new(),
            weight_reach: true,
            automatic_mapping: true,
            map_points: Vec::new(),
            operation: Operation::NewSolid,
            output: Output::Solid,
            solids: Vec::new(),
            params: FeatureParams::default(),
            preset: None,
        }
    }

    /// Every sketch it uses, sections first.
    pub fn sketch_ids(&self) -> Vec<&str> {
        let all = self
            .sections
            .iter()
            .map(LoftSection::sketch_id)
            .chain(self.rails.iter().map(PathRef::sketch_id))
            .chain(self.center_line.iter().map(PathRef::sketch_id));
        let mut v: Vec<&str> = Vec::new();
        for s in all.flatten() {
            if !s.is_empty() && !v.contains(&s) {
                v.push(s);
            }
        }
        v
    }

    /// The condition of section `k`.
    pub fn condition(&self, k: usize) -> LoftCondition {
        self.conditions.get(k).cloned().unwrap_or_default()
    }

    /// Whether manual point mapping is in use.
    pub fn manual_mapping(&self) -> bool {
        !self.automatic_mapping && !self.map_points.is_empty()
    }

    /// Whether it needs the guided builder (rails, a centre line, Area
    /// Loft, conditions, point mapping, Closed Loop, a rounded tip or a
    /// pointed tip with more than one other section). Merge Tangent Faces
    /// takes it too, but only where it can merge (see [`Self::build_in`]).
    pub fn guided(&self) -> bool {
        let points = self
            .sections
            .iter()
            .filter(|s| matches!(s, LoftSection::Point { .. }))
            .count();
        (self.guide == LoftGuide::Rails && !self.rails.is_empty())
            || self.guide != LoftGuide::Rails
            || self.closed_loop
            || self.manual_mapping()
            || (points > 0 && self.sections.len() > 2)
            || self.conditions.iter().any(|c| {
                matches!(
                    c.kind,
                    ConditionKind::Tangent
                        | ConditionKind::Direction
                        | ConditionKind::Smooth
                        | ConditionKind::TangentPoint
                        | ConditionKind::TangentToPlane
                )
            })
    }

    /// The loft's solid, before its operation. `bodies`: the part's bodies so far (solids and
    /// surface bodies), which edge sections are found on.
    pub(super) fn build_in(
        &self,
        sketches: &[PartSketch],
        spaces: &[super::sketch3d::Sketch3d],
        body: &BRep,
        bodies: &[ExactSolid],
        works: &WorkGeom,
    ) -> Result<Vec<ExactSolid>, Fail> {
        use Fail::User;
        if self
            .sections
            .iter()
            .any(|s| matches!(s, LoftSection::Edges(_)))
        {
            return self.bridge(bodies).map(|s| vec![s]);
        }
        let kernel = |e: String| User(format!("the geometry kernel cannot build it ({e})"));
        let surface = self.output == Output::Surface;
        if surface && (self.guided() || self.closed_loop) {
            return Err(User(
                "Surface output with rails, a centre line, conditions, point mapping or Closed Loop is not supported yet"
                    .into(),
            ));
        }
        let n = self.sections.len();
        if n < 2 {
            return Err(User("select at least two sections".into()));
        }
        self.check_conditions().map_err(User)?;
        let points: Vec<usize> = (0..n)
            .filter(|&k| matches!(self.sections[k], LoftSection::Point { .. }))
            .collect();
        if points.iter().any(|&k| k != 0 && k + 1 != n) {
            return Err(User(
                "a point can only be the first or the last section".into(),
            ));
        }
        if !points.is_empty() && surface {
            return Err(User(
                "a surface loft to a point is not supported yet".into(),
            ));
        }
        if !points.is_empty() {
            if self.closed_loop {
                return Err(User("a loft to a point cannot be a closed loop".into()));
            }
            if (self.guide == LoftGuide::Rails && !self.rails.is_empty())
                || self.guide != LoftGuide::Rails
            {
                return Err(User(
                    "a loft to a point with rails or a centre line is not supported yet".into(),
                ));
            }
            if self.manual_mapping() {
                return Err(User(
                    "point mapping on a loft to a point is not supported yet".into(),
                ));
            }
            if n == 2 && points.len() == 2 {
                return Err(User("a loft needs a section between two points".into()));
            }
            if n - points.len() == 1 {
                let k = (0..n).find(|k| !points.contains(k)).unwrap_or(0);
                if self.condition(k).kind != ConditionKind::Free {
                    return Err(User(format!(
                        "section {} lies between the tip and nothing else: a condition there is \
                         not supported yet",
                        k + 1
                    )));
                }
            }
        }
        if !points.is_empty() && !self.guided() {
            // The kernel's own loft to a point takes straight sides only;
            // curved sections go through the stations (a sharp tip).
            let (pk, sk) = if points[0] == 0 { (0, 1) } else { (1, 0) };
            let apex = self.point(sketches, pk).map_err(User)?;
            let (plane, prof) = self.profile(sketches, body, sk).map_err(User)?;
            if prof.all_lines() {
                let s = kx::loft_to_point(&plane, &prof, apex, &self.id).map_err(kernel)?;
                return Ok(vec![s]);
            }
            let g = self
                .guided_input(sketches, spaces, body, works, vec![(plane, &prof)])
                .map_err(User)?;
            return kx::loft_guided(&g, &self.id).map(|s| vec![s]).map_err(User);
        }
        let secs = self.profiles(sketches, body).map_err(User)?;
        for (k, w) in secs.windows(2).enumerate() {
            let (a, b) = (&w[0].0, &w[1].0);
            let same = a.normal.cross(&b.normal).norm() < 1e-9
                && (b.origin - a.origin).dot(&a.normal).abs() < 1e-6;
            if same {
                let first = self.profile_index(k);
                return Err(User(format!(
                    "sections {} and {} lie in the same plane",
                    first + 1,
                    first + 2
                )));
            }
        }
        if self.closed_loop && n < 3 {
            return Err(User("Closed Loop needs at least three sections".into()));
        }
        // Merge Tangent Faces goes through the stations (our matched loft joins the tangent
        // pieces); on sections with holes or a surface it is left out (the faces stay one per
        // segment, as before the option had logic: files saved with it on still build).
        let merge =
            self.merge_tangent_faces && !surface && !secs.iter().any(|(_, p)| p.has_holes());
        self.check_curved_contact(body, &secs).map_err(User)?;
        let refs: Vec<(Plane, &kx::ExactProfile)> =
            secs.iter().map(|(p, s)| (p.clone(), s)).collect();
        if self.guided() || merge {
            let g = self
                .guided_input(sketches, spaces, body, works, refs)
                .map_err(User)?;
            return kx::loft_guided(&g, &self.id).map(|s| vec![s]).map_err(User);
        }
        let s = if surface {
            kx::loft_surface(&refs, &self.id).map_err(kernel)?
        } else {
            kx::loft(&refs, &self.id).map_err(kernel)?
        };
        Ok(vec![s])
    }

    /// The surface bodies a Loft with Output Solid sews into its solid (edge sections of whole
    /// boundaries): they leave the part, as Stitch's inputs do.
    pub(super) fn sewn_surfaces(&self, sheets: &[ExactSolid]) -> Vec<String> {
        if self.output != Output::Solid {
            return Vec::new();
        }
        let mut out = Vec::new();
        for s in &self.sections {
            let LoftSection::Edges(chain) = s else {
                return Vec::new();
            };
            let Some(e) = chain.first() else {
                continue;
            };
            if let Some(Some((i, _))) =
                kx::faces_in_solids(sheets, &[(e.face.as_str(), Point3::from(e.hint))]).pop()
                && let Some(n) = sheets[i].name.clone()
            {
                out.push(n);
            }
        }
        out
    }

    /// Two edge sections bridged (G0 to both): open chains by one surface (Output Surface);
    /// whole boundaries of two surfaces by one face per pair of sides — with Output Solid the two
    /// surfaces and the bridges become one solid. No rails, centre line or conditions yet.
    fn bridge(&self, bodies: &[ExactSolid]) -> Result<ExactSolid, Fail> {
        use Fail::User;
        let solid = self.output == Output::Solid;
        let chains: Vec<&Vec<super::surface_op::SurfEdge>> = self
            .sections
            .iter()
            .map(|s| match s {
                LoftSection::Edges(e) => Ok(e),
                _ => Err(User(
                    "edge sections go with edge sections only (two of them) for now".into(),
                )),
            })
            .collect::<Result<_, _>>()?;
        let [a, b] = chains.as_slice() else {
            return Err(User(
                "a loft between edges takes two edge sections for now".into(),
            ));
        };
        // Conditions: Free or Tangent at each edge section (the bridge leaves the edges tangent
        // to their surface); rails, a centre line and the other conditions not yet.
        let weights = [0, 1].map(|k| {
            let c = self.condition(k);
            (c.kind == ConditionKind::Tangent).then_some(c.weight)
        });
        let other_condition = self
            .conditions
            .iter()
            .any(|c| !matches!(c.kind, ConditionKind::Free | ConditionKind::Tangent));
        let plain = Self {
            conditions: Vec::new(),
            ..self.clone()
        };
        if plain.guided() || other_condition {
            return Err(User(
                "a loft between edges with rails, a centre line or conditions other than Tangent is not supported yet"
                    .into(),
            ));
        }
        // Each section: the body holding its edges, and a point on each edge.
        let side = |chain: &[super::surface_op::SurfEdge], k: usize| {
            let refs: Vec<(&str, Point3)> = chain
                .iter()
                .map(|e| (e.face.as_str(), Point3::from(e.hint)))
                .collect();
            let found = kx::faces_in_solids(bodies, &refs);
            let mut owner: Option<usize> = None;
            for (e, f) in chain.iter().zip(found) {
                let Some((i, _)) = f else {
                    return Err(User(format!(
                        "section {k}: the edge along {} no longer exists",
                        e.face
                    )));
                };
                if owner.is_some_and(|o| o != i) {
                    return Err(User(format!(
                        "section {k}: its edges belong to different bodies"
                    )));
                }
                owner = Some(i);
            }
            let i = owner.ok_or_else(|| User(format!("section {k} has no edges")))?;
            let pts: Vec<Point3> = chain.iter().map(|e| Point3::from(e.hint)).collect();
            Ok((i, pts))
        };
        let (ia, pa) = side(a, 1)?;
        let (ib, pb) = side(b, 2)?;
        let bridge =
            kx::surface_ops::bridge_edges(&bodies[ia], &pa, &bodies[ib], &pb, weights, &self.id)
                .map_err(|e| User(format!("the geometry kernel cannot bridge the edges ({e})")))?;
        if !solid {
            return Ok(bridge);
        }
        // Output Solid: the two surfaces and the bridges sewn into one body, every face facing
        // out — a surface made the other way round is turned over first (B, A, then both).
        let (sa, sb) = (&bodies[ia], &bodies[ib]);
        let (ta, tb) = (
            kx::surface_ops::reversed(sa).ok(),
            kx::surface_ops::reversed(sb).ok(),
        );
        let mut tries: Vec<(&ExactSolid, &ExactSolid)> = vec![(sa, sb)];
        if let Some(t) = &tb {
            tries.push((sa, t));
        }
        if let Some(t) = &ta {
            tries.push((t, sb));
        }
        if let (Some(x), Some(y)) = (&ta, &tb) {
            tries.push((x, y));
        }
        let mut last = String::from("no try");
        let mut found = None;
        for (a, b) in tries {
            match kx::surface_ops::stitch(&[a, b, &bridge], BRIDGE_STITCH, false, &self.id) {
                // Closed: Stitch has turned the shell to face out (vendor `stitch`).
                Ok(r) if !r.is_open() => {
                    found = Some(r);
                    break;
                }
                Ok(_) => {
                    last = concat!(
                        "they leave openings: a hole of one surface without a hole to pair with ",
                        "on the other, or edges that do not meet; use Output Surface"
                    )
                    .into()
                }
                Err(e) => last = e,
            }
        }
        let r = found.ok_or_else(|| {
            User(format!(
                "the surfaces and the bridges cannot be sewn ({last})"
            ))
        })?;
        if r.is_open() {
            return Err(User(
                concat!(
                    "the bridges and the two surfaces do not close a volume ",
                    "(pick whole boundaries, or set Output to Surface)"
                )
                .into(),
            ));
        }
        Ok(r)
    }

    /// Refuses conditions that do not fit their section (Inventor: Tangent
    /// and Smooth next to a face or body, Direction on sketches, the point
    /// conditions on point sections, conditions on the end sections only).
    fn check_conditions(&self) -> Result<(), String> {
        let n = self.sections.len();
        for (k, c) in self.conditions.iter().enumerate().take(n) {
            let sec = &self.sections[k];
            let point = matches!(sec, LoftSection::Point { .. });
            let end = k == 0 || k + 1 == n;
            match c.kind {
                ConditionKind::Free => {}
                ConditionKind::SharpPoint
                | ConditionKind::TangentPoint
                | ConditionKind::TangentToPlane
                    if !point =>
                {
                    return Err(format!(
                        "section {} is not a point (point conditions apply to point sections)",
                        k + 1
                    ));
                }
                ConditionKind::SharpPoint | ConditionKind::TangentPoint => {}
                ConditionKind::TangentToPlane => {
                    if c.plane.is_none() {
                        return Err("Tangent to Plane: select the plane (a planar face or a \
                                    work plane)"
                            .into());
                    }
                }
                ConditionKind::Tangent | ConditionKind::Direction | ConditionKind::Smooth
                    if point =>
                {
                    return Err(format!(
                        "section {} is a point: use a point condition",
                        k + 1
                    ));
                }
                ConditionKind::Tangent | ConditionKind::Direction | ConditionKind::Smooth
                    if !end =>
                {
                    return Err(format!(
                        "section {}: conditions apply to the first and the last section only",
                        k + 1
                    ));
                }
                ConditionKind::Tangent | ConditionKind::Direction | ConditionKind::Smooth
                    if self.closed_loop =>
                {
                    return Err("a closed loop has no end sections to take conditions".into());
                }
                ConditionKind::Tangent | ConditionKind::Smooth => {}
                ConditionKind::Direction => {
                    if matches!(sec, LoftSection::FaceLoop(_)) {
                        return Err(format!(
                            "Direction applies to sketch sections (section {} is a face loop: \
                             use Tangent)",
                            k + 1
                        ));
                    }
                }
            }
            if c.kind.has_angle() && !(0.0..=std::f64::consts::PI).contains(&c.angle) {
                return Err("the angle must be between 0 and 180 deg".into());
            }
            if c.kind.has_weight() && !(c.weight >= 0.0 && c.weight <= 50.0) {
                return Err("the weight must be between 0 and 50".into());
            }
        }
        Ok(())
    }

    /// Refuses Join / Cut / Intersect of a loft whose section is the outline
    /// of a face with curved neighbours (the top of a cylinder): the exact
    /// Boolean along that shared curved edge took 2–4 minutes or failed
    /// (measured: a Ø20 cylinder, 118 s then "no result"; with Smooth 229 s).
    fn check_curved_contact(
        &self,
        body: &BRep,
        secs: &[(Plane, kx::ExactProfile)],
    ) -> Result<(), String> {
        if self.operation == Operation::NewSolid {
            return Ok(());
        }
        for (j, (plane, prof)) in secs.iter().enumerate() {
            let k = self.profile_index(j);
            let face = match self.sections.get(k) {
                Some(LoftSection::FaceLoop(f)) => Some(f.clone()),
                Some(LoftSection::Profile { .. }) => face_under(body, plane, prof),
                _ => None,
            };
            let Some(f) = face else { continue };
            let Some(id) = super::shell::face_near(body, &f.face, Point3::from(f.hint)) else {
                continue;
            };
            let curved = body.face(id).is_some_and(|x| {
                x.outer.coedges.iter().any(|ce| {
                    body.edge_faces(ce.edge)
                        .into_iter()
                        .any(|g| g != id && body.face_plane(g).is_none())
                })
            });
            if curved {
                return Err(format!(
                    "section {} lies on a face next to curved faces: joining or cutting a loft \
                     along that curved edge is not supported yet (the exact Boolean does not \
                     finish); use New Solid",
                    k + 1
                ));
            }
        }
        Ok(())
    }

    /// The index in `sections` of the `j`-th section that is not a point.
    fn profile_index(&self, j: usize) -> usize {
        (0..self.sections.len())
            .filter(|&k| !matches!(self.sections[k], LoftSection::Point { .. }))
            .nth(j)
            .unwrap_or(j)
    }

    /// Every section but the points: planes and profiles, in order.
    fn profiles(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
    ) -> Result<Vec<(Plane, kx::ExactProfile)>, String> {
        (0..self.sections.len())
            .filter(|&k| !matches!(self.sections[k], LoftSection::Point { .. }))
            .map(|k| self.profile(sketches, body, k))
            .collect()
    }

    /// The guided builder's input (`sections`: [`Self::profiles`]).
    fn guided_input<'a>(
        &self,
        sketches: &[PartSketch],
        spaces: &[super::sketch3d::Sketch3d],
        body: &BRep,
        works: &WorkGeom,
        sections: Vec<(Plane, &'a kx::ExactProfile)>,
    ) -> Result<kx::GuidedLoft<'a>, String> {
        let n = self.sections.len();
        let near = sections
            .first()
            .map(|s| s.0.origin)
            .unwrap_or_else(Point3::origin);
        let rails = if self.guide == LoftGuide::Rails {
            self.rails
                .iter()
                .enumerate()
                .map(|(j, r)| {
                    r.resolve_with(sketches, spaces, body, near)
                        .map(|g| g.polyline())
                        .map_err(|e| format!("rail {}: {e}", j + 1))
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        let center = match self.guide {
            LoftGuide::Rails => None,
            LoftGuide::CenterLine | LoftGuide::AreaLoft => {
                let c = self
                    .center_line
                    .as_ref()
                    .filter(|c| !c.is_empty())
                    .ok_or("select the centre line")?;
                Some(
                    c.resolve_with(sketches, spaces, body, near)
                        .map_err(|e| format!("centre line: {e}"))?
                        .polyline(),
                )
            }
        };
        let area = (self.guide == LoftGuide::AreaLoft).then(|| {
            self.placed
                .iter()
                .filter(|p| p.driving)
                .map(|p| kx::LoftPlaced {
                    position: p.position,
                    proportional: p.proportional,
                    size: p.size,
                    scale: p.scale,
                })
                .collect()
        });
        let end = |k: usize| -> Result<kx::LoftEnd, String> {
            let c = self.condition(k);
            let sec = self.sections.get(k);
            if matches!(sec, Some(LoftSection::Point { .. })) {
                let point = self.point(sketches, k)?;
                return Ok(match c.kind {
                    ConditionKind::TangentPoint => kx::LoftEnd::Apex {
                        point,
                        round: true,
                        weight: c.weight,
                        plane: None,
                    },
                    ConditionKind::TangentToPlane => {
                        let r = c
                            .plane
                            .as_ref()
                            .ok_or("Tangent to Plane: select the plane")?;
                        let pl = super::placement::plane_of(r, body, works)
                            .map_err(|e| format!("Tangent to Plane: {e}"))?;
                        kx::LoftEnd::Apex {
                            point,
                            round: true,
                            weight: c.weight,
                            plane: Some(pl.normal.into_inner()),
                        }
                    }
                    _ => kx::LoftEnd::Apex {
                        point,
                        round: false,
                        weight: c.weight,
                        plane: None,
                    },
                });
            }
            Ok(match c.kind {
                ConditionKind::Direction => kx::LoftEnd::Direction {
                    angle: c.angle,
                    weight: c.weight,
                },
                ConditionKind::Tangent | ConditionKind::Smooth => kx::LoftEnd::Tangent {
                    dirs: match sec {
                        Some(LoftSection::FaceLoop(f)) => tangent_dirs(body, f)?,
                        Some(LoftSection::Profile { .. }) => {
                            let (plane, prof) = self.profile(sketches, body, k)?;
                            let f = face_under(body, &plane, &prof).ok_or_else(|| {
                                format!(
                                    "{} needs the section next to the body: section {} is a \
                                     sketch profile that does not lie on the outline of a face",
                                    c.kind.label(),
                                    k + 1
                                )
                            })?;
                            tangent_dirs(body, &f)?
                        }
                        _ => return Err("the section no longer exists".into()),
                    },
                    weight: c.weight,
                    smooth: c.kind == ConditionKind::Smooth,
                },
                _ => kx::LoftEnd::Free,
            })
        };
        let map = if self.manual_mapping() {
            (0..self.map_points.len())
                .map(|m| {
                    (0..sections.len())
                        .map(|k| self.map_point(sketches, body, m, k))
                        .collect::<Option<Vec<_>>>()
                        .ok_or_else(|| {
                            format!(
                                "point set {} needs one point on each of the {} sections",
                                m + 1,
                                sections.len()
                            )
                        })
                })
                .collect::<Result<Vec<_>, _>>()?
        } else {
            Vec::new()
        };
        Ok(kx::GuidedLoft {
            sections,
            rails,
            center,
            area,
            start: end(0)?,
            end: end(n - 1)?,
            map,
            closed: self.closed_loop,
            merge_tangent: self.merge_tangent_faces,
            weight_reach: self.weight_reach,
        })
    }

    /// Runs `f` on the guided builder's input (previews, Section
    /// Dimensions, default point sets).
    fn with_guided<T>(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        works: &WorkGeom,
        f: impl FnOnce(&kx::GuidedLoft) -> Result<T, String>,
    ) -> Result<T, String> {
        let secs = self.profiles(sketches, body)?;
        let refs: Vec<(Plane, &kx::ExactProfile)> =
            secs.iter().map(|(p, s)| (p.clone(), s)).collect();
        let g = self.guided_input(sketches, &[], body, works, refs)?;
        f(&g)
    }

    /// The guided loft's stations (outlines in model space), for previews.
    pub fn stations(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        works: &WorkGeom,
    ) -> Result<Vec<Vec<Point3>>, String> {
        self.with_guided(sketches, body, works, kx::loft_stations)
    }

    /// The centre line as the loft runs along it (Center Line, Area Loft).
    pub fn center_line_info(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        works: &WorkGeom,
    ) -> Result<kx::LoftCenterLine, String> {
        self.with_guided(sketches, body, works, kx::loft_center_line)
    }

    /// Area Loft: the section area (mm²) at each distance (mm along the
    /// centre line from the first section).
    pub fn areas_at(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        works: &WorkGeom,
        at: &[Real],
    ) -> Result<Vec<Real>, String> {
        self.with_guided(sketches, body, works, |g| kx::area_loft_areas(g, at))
    }

    /// Distance (mm from the first section along the centre line) of a
    /// placed section.
    pub fn placed_distance(&self, p: &PlacedSection, span: Real) -> Real {
        if p.proportional {
            p.position * span
        } else {
            p.position
        }
    }

    /// Inventor's default point sets (Automatic Mapping turned off): one
    /// position per section each.
    pub fn default_point_sets(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        works: &WorkGeom,
    ) -> Result<Vec<MapPoint>, String> {
        let mut def = self.clone();
        def.automatic_mapping = true;
        def.map_points.clear();
        let sets = def.with_guided(sketches, body, works, kx::default_point_sets)?;
        let secs = self.profiles(sketches, body)?;
        Ok(sets
            .into_iter()
            .map(|pts| {
                let positions = pts
                    .iter()
                    .zip(&secs)
                    .map(|(q, (pl, prof))| kx::outline_position(pl, prof, q).map_or(0.0, |x| x.0))
                    .collect();
                MapPoint {
                    points: pts.iter().map(|q| [q.x, q.y, q.z]).collect(),
                    positions,
                }
            })
            .collect())
    }

    /// The model point of point set `m` on (non-point) section `j`: from its
    /// position when set, else the stored point.
    pub fn map_point(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        m: usize,
        j: usize,
    ) -> Option<Point3> {
        let set = self.map_points.get(m)?;
        if let Some(&pos) = set.positions.get(j) {
            let (pl, prof) = self.profile(sketches, body, self.profile_index(j)).ok()?;
            return kx::outline_point(&pl, &prof, pos);
        }
        set.points.get(j).map(|p| Point3::from(*p))
    }

    /// The position (0…1 along its outline) of model point `q` on section
    /// `j` (not a point), and how far `q` is from the outline (mm).
    pub fn outline_position(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        j: usize,
        q: &Point3,
    ) -> Option<(Real, Real)> {
        let (pl, prof) = self.profile(sketches, body, self.profile_index(j)).ok()?;
        kx::outline_position(&pl, &prof, q)
    }

    /// Section `k`'s plane and outer outline (model space; for picking map
    /// points). `None` for a point section or a missing one.
    pub fn section_outline(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        k: usize,
    ) -> Option<(Plane, Vec<Point3>)> {
        let (plane, prof) = self.profile(sketches, body, k).ok()?;
        let pts = kx::profile_outline(&plane, &prof);
        Some((plane, pts))
    }

    /// The area (mm²) of section `k` (Area Loft's driven sections).
    pub fn section_area(&self, sketches: &[PartSketch], body: &BRep, k: usize) -> Option<Real> {
        self.profile(sketches, body, k)
            .ok()
            .map(|(_, p)| kx::profile_area(&p))
    }

    /// Moves section `k` one place up (`up`) or down, its condition with it.
    /// Map points follow (their per-section entries are swapped); returns
    /// whether it moved.
    pub fn move_section(&mut self, k: usize, up: bool) -> bool {
        let n = self.sections.len();
        let j = if up {
            k.checked_sub(1)
        } else {
            (k + 1 < n).then_some(k + 1)
        };
        let Some(j) = j.filter(|_| k < n) else {
            return false;
        };
        self.sections.swap(k, j);
        if self.conditions.len() < n {
            self.conditions.resize(n, LoftCondition::default());
        }
        self.conditions.swap(k, j);
        while self
            .conditions
            .last()
            .is_some_and(|c| *c == LoftCondition::default())
        {
            self.conditions.pop();
        }
        for m in &mut self.map_points {
            if m.points.len() > k.max(j) {
                m.points.swap(k, j);
            }
            if m.positions.len() > k.max(j) {
                m.positions.swap(k, j);
            }
        }
        true
    }

    /// Removes section `k` (its condition and map points with it).
    pub fn remove_section(&mut self, k: usize) {
        if k >= self.sections.len() {
            return;
        }
        self.sections.remove(k);
        if k < self.conditions.len() {
            self.conditions.remove(k);
        }
        for m in &mut self.map_points {
            if k < m.points.len() {
                m.points.remove(k);
            }
            if k < m.positions.len() {
                m.positions.remove(k);
            }
        }
    }

    /// A point section's model point.
    fn point(&self, sketches: &[PartSketch], k: usize) -> Result<Point3, String> {
        let Some(LoftSection::Point { sketch, point }) = self.sections.get(k) else {
            return Err("not a point section".into());
        };
        let ps = sketches
            .iter()
            .find(|s| &s.id == sketch)
            .ok_or_else(|| format!("sketch {sketch} is missing"))?;
        let p = ps
            .sketch
            .point(*point)
            .ok_or("the section point no longer exists")?
            .position;
        Ok(ps.sketch.plane.point_at(p.x, p.y))
    }

    /// A region or face loop section: its plane and profile.
    fn profile(
        &self,
        sketches: &[PartSketch],
        body: &BRep,
        k: usize,
    ) -> Result<(Plane, kx::ExactProfile), String> {
        match self.sections.get(k) {
            Some(LoftSection::Profile { sketch, profile }) => {
                let ps = sketches
                    .iter()
                    .find(|s| &s.id == sketch)
                    .ok_or_else(|| format!("sketch {sketch} is missing"))?;
                let regions = ps.sketch.regions();
                let region = profile
                    .resolve(&regions)
                    .ok_or_else(|| format!("section {} no longer exists in its sketch", k + 1))?;
                let (outer, holes) = kernel_profile(region);
                Ok((ps.sketch.plane.clone(), kx::profile(&outer, &holes)?))
            }
            Some(LoftSection::FaceLoop(f)) => face_profile(body, f),
            Some(LoftSection::Edges(_)) => Err(format!(
                "section {} is a chain of edges (only with another edge section)",
                k + 1
            )),
            Some(LoftSection::Point { .. }) => Err(format!(
                "section {} is a point (only the first or the last may be)",
                k + 1
            )),
            None => Err("the section no longer exists".into()),
        }
    }
}

/// How far a bridge's own edges may be from the surfaces' edges when they are sewn (mm): the
/// bridge's edges are cubic splines through points on the surfaces' edges.
const BRIDGE_STITCH: Real = 0.01;

/// The planar face of `body` on `plane` whose outer loop is the profile's
/// outline (a sketch on a face, its profile the face's boundary): Tangent
/// and Smooth of a sketch section follow that face's neighbours.
fn face_under(body: &BRep, plane: &Plane, prof: &kx::ExactProfile) -> Option<FaceRef> {
    let pts = kx::profile_outline(plane, prof);
    let size = pts
        .iter()
        .map(|p| (p - pts[0]).norm())
        .fold(0.0, Real::max)
        .max(1.0);
    let tol = 0.01 + 1e-3 * size;
    let opts = TessellationOptions::default();
    body.faces().find_map(|(f, face)| {
        let fp = body.face_plane(f)?;
        let on = fp.normal.cross(&plane.normal).norm() < 1e-6
            && (fp.origin - plane.origin).dot(&plane.normal).abs() < tol;
        if !on {
            return None;
        }
        let outline: Vec<Point3> = face
            .outer
            .coedges
            .iter()
            .filter_map(|ce| body.sample_edge(ce.edge, &opts).ok())
            .flatten()
            .collect();
        if outline.len() < 2 {
            return None;
        }
        // Every profile point near the face's outline, and the other way round.
        let near = |q: &Point3, set: &[Point3]| {
            set.windows(2).any(|w| {
                let d = w[1] - w[0];
                let t = if d.norm_squared() > 0.0 {
                    ((q - w[0]).dot(&d) / d.norm_squared()).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (q - (w[0] + d * t)).norm() < tol
            })
        };
        let fits = pts.iter().all(|q| near(q, &outline))
            && outline.iter().step_by(4).all(|q| near(q, &pts));
        if !fits {
            return None;
        }
        let name = face.name.clone()?;
        let c = pts[0];
        Some(FaceRef {
            face: name,
            hint: [c.x, c.y, c.z],
        })
    })
}

/// The normal curvature of a face's display mesh at `q` along the unit
/// direction `d` (`d` continues past the edge, so the face lies along
/// `u = −d`): from the vertex normals of the nearest vertices that way,
/// `(n − n_q)·u / ((v − q)·u)` averaged (positive where the face bulges
/// outwards).
fn mesh_curvature(mesh: &crate::kernel::TriangleMesh, q: &Point3, d: &Vector3) -> Real {
    let Some((i0, _)) = mesh
        .positions
        .iter()
        .enumerate()
        .map(|(i, p)| (i, (p - q).norm()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
    else {
        return 0.0;
    };
    let (p0, n0) = (
        mesh.positions[i0],
        mesh.normals.get(i0).copied().unwrap_or_default(),
    );
    // Into the face, along u = −d: the normal turns by κ·(offset along u)
    // in the direction u (a principal direction across a straight edge).
    let u = -d;
    let mut near: Vec<(Real, Real)> = mesh
        .positions
        .iter()
        .zip(&mesh.normals)
        .filter_map(|(v, n)| {
            let off = v - p0;
            let (l, a) = (off.norm(), off.dot(&u));
            if l < 1e-6 {
                return None;
            }
            (a / l > 0.7).then(|| (l, (n - n0).dot(&u) / a))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    let k: Vec<Real> = near.iter().take(6).map(|x| x.1).collect();
    if k.is_empty() {
        0.0
    } else {
        k.iter().sum::<Real>() / k.len() as Real
    }
}

/// Tangent / Smooth condition of a face-loop section: at points along the
/// face's outline, the direction its neighbouring face runs on in past the
/// edge, that face's normal and its curvature along the direction.
fn tangent_dirs(body: &BRep, r: &FaceRef) -> Result<Vec<kx::EdgeDir>, String> {
    let f = super::shell::face_near(body, &r.face, Point3::from(r.hint))
        .ok_or_else(|| format!("the face {} no longer exists", r.face))?;
    let face = body.face(f).ok_or("the section face no longer exists")?;
    let opts = TessellationOptions::default();
    let mut out = Vec::new();
    for ce in &face.outer.coedges {
        let Some(adj) = body.edge_faces(ce.edge).into_iter().find(|&g| g != f) else {
            continue;
        };
        let Some(mesh) = body.face(adj).and_then(|x| x.mesh.clone()) else {
            continue;
        };
        let pts = body
            .sample_edge(ce.edge, &opts)
            .map_err(|e| e.to_string())?;
        for w in pts.windows(2) {
            let q = nalgebra::center(&w[0], &w[1]);
            let Some(t) = (w[1] - w[0]).try_normalize(1e-12) else {
                continue;
            };
            // The neighbour's triangle nearest the point: its normal and a
            // point inside it.
            let best = mesh
                .triangles
                .iter()
                .filter_map(|tri| {
                    let [a, b, c] = tri.map(|i| mesh.positions.get(i as usize).copied());
                    let (a, b, c) = (a?, b?, c?);
                    let g = Point3::from((a.coords + b.coords + c.coords) / 3.0);
                    let nrm = (b - a).cross(&(c - a)).try_normalize(1e-18)?;
                    Some(((g - q).norm(), g, nrm))
                })
                .min_by(|x, y| x.0.total_cmp(&y.0));
            let Some((_, inside, nrm)) = best else {
                continue;
            };
            let Some(mut d) = t.cross(&nrm).try_normalize(1e-12) else {
                continue;
            };
            if (q - inside).dot(&d) < 0.0 {
                d = -d;
            }
            // The outward normal: the mesh's vertex normal nearest q.
            let normal = mesh
                .positions
                .iter()
                .zip(&mesh.normals)
                .min_by(|a, b| (a.0 - q).norm().total_cmp(&(b.0 - q).norm()))
                .map_or(nrm, |x| *x.1);
            let normal = normal.try_normalize(1e-12).unwrap_or(nrm);
            out.push(kx::EdgeDir {
                at: q,
                dir: d,
                normal,
                curvature: mesh_curvature(&mesh, &q, &d),
            });
        }
    }
    if out.is_empty() {
        return Err("the section face has no neighbouring faces to be tangent to".into());
    }
    Ok(out)
}

/// The outer loop of a planar face as a profile on its plane: lines and
/// arcs exactly, other edges by their points.
fn face_profile(body: &BRep, r: &FaceRef) -> Result<(Plane, kx::ExactProfile), String> {
    let f = super::shell::face_near(body, &r.face, Point3::from(r.hint))
        .ok_or_else(|| format!("the face {} no longer exists", r.face))?;
    let plane = body.face_plane(f).ok_or("the section face is not planar")?;
    let face = body.face(f).ok_or("the section face no longer exists")?;
    let opts = TessellationOptions::default();
    let mut segs = Vec::new();
    for (k, ce) in face.outer.coedges.iter().enumerate() {
        let mut pts = body
            .sample_edge(ce.edge, &opts)
            .map_err(|e| e.to_string())?;
        if ce.sense != crate::kernel::Sense::Same {
            pts.reverse();
        }
        let uv: Vec<nalgebra::Point2<Real>> = pts.iter().map(|p| plane.project(p)).collect();
        let (Some(&a), Some(&b)) = (uv.first(), uv.last()) else {
            continue;
        };
        let name = format!("{}.e{k}", r.face);
        let curve = body.edge(ce.edge).and_then(|e| body.curve(e.curve));
        match curve {
            Some(Curve::Line(_)) => segs.push(ProfileSegment {
                geometry: Segment2::Line { a, b },
                name,
            }),
            Some(Curve::Circle(c)) => {
                let cc = plane.project(&c.center);
                let sweep: Real = uv
                    .windows(2)
                    .map(|w| {
                        let (p, q) = (w[0] - cc, w[1] - cc);
                        p.perp(&q).atan2(p.dot(&q))
                    })
                    .sum();
                segs.push(ProfileSegment {
                    geometry: Segment2::Arc {
                        c: cc,
                        r: c.radius,
                        a0: (a.y - cc.y).atan2(a.x - cc.x),
                        sweep,
                    },
                    name,
                });
            }
            _ => {
                for (j, w) in uv.windows(2).enumerate() {
                    segs.push(ProfileSegment {
                        geometry: Segment2::Line { a: w[0], b: w[1] },
                        name: format!("{name}.{j}"),
                    });
                }
            }
        }
    }
    if segs.is_empty() {
        return Err("the section face has no outline".into());
    }
    Ok((plane, kx::profile(&segs, &[])?))
}

#[cfg(test)]
#[path = "loft_tests.rs"]
mod tests;
