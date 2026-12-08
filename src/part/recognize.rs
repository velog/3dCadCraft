//! **Recognize Features** of imported bodies, stage 1: holes and patterns of
//! holes (`docs/spec/7.7b-feature-recognition.md`).
//!
//! Hint-based (Vandenbrande & Requicha 1993): every cylindrical face whose
//! material lies outside it is a hint; the hole is grown from it over the
//! faces of revolution about the same axis (wider bores, cones, planar rings
//! and discs square to the axis) and read along the axis as the shape a Hole
//! feature makes: seat, bore, end. The faces are classified by their display
//! triangles about the hint's axis, so a cone the kernel gave without its
//! analytic surface is still a cone.
//!
//! The proposal ([`propose`]) keeps the import as the base: one Delete Face
//! with Heal per body fills the accepted holes in, then Hole features (with a
//! Rectangular / Circular Pattern where the centres make one) cut them again.
//! It is accepted only when the rebuilt body is the original ([`verify`]):
//! the same volume and no material only one side has.

use std::collections::{HashMap, HashSet};

use crate::kernel::{BRep, Curve, FaceId, Point3, Real, SolidId, Surface, Vector3};

use super::body_op::{BodyOp, BodyOpFeature, DeleteFaceOp};
use super::draft::PullRef;
use super::hole::{
    DrillPoint, FastenerFit, HoleCenter, HoleFeature, HoleSpec, HoleType, SeatType, Termination,
    ThreadSpec,
};
use super::pattern::{PatternDirection, PatternFeature, PatternKind};
use super::shell::FaceRef;
use super::standards::Standards;
use super::work::{LineRef, WorkAxisDef, WorkDef, WorkFeature};
use super::{Feature, PartDocument};

/// A hole found on an imported body.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundHole {
    /// The body (persistent name).
    pub body: String,
    /// Every face of the hole (what Delete Face removes).
    pub faces: Vec<FaceRef>,
    /// The planar face it is drilled from (the hole sketch's face).
    pub entry: FaceRef,
    /// Its centre on the entry plane.
    pub center: Point3,
    /// Unit drilling direction, into the material.
    pub dir: Vector3,
    /// What a Hole feature needs to cut it again.
    pub spec: HoleSpec,
    /// What the standards tables say it is (`Clearance M6 (ISO 273, Normal)`), if anything.
    pub standard: Option<String>,
}

impl FoundHole {
    /// A short description: `Ø6.6 through, counterbore Ø11 × 6.4`.
    pub fn label(&self) -> String {
        describe(&self.spec)
    }
}

/// A shape that looked like a hole and is left alone, with the reason.
#[derive(Clone, Debug, PartialEq)]
pub struct LeftAlone {
    /// The faces of the shape.
    pub faces: Vec<FaceRef>,
    /// A point of it (the seed face's axis point).
    pub at: Point3,
    /// Why it is not proposed.
    pub reason: String,
}

/// How the centres of a group lie.
#[derive(Clone, Debug, PartialEq)]
pub enum Layout {
    /// The centres one by one (a Hole with several centres).
    Centres,
    /// A grid: `n1` along `d1` every `s1`, `n2` along `d2` every `s2`;
    /// the original is the hole at `first`.
    Grid {
        /// Index of the original hole in the group.
        first: usize,
        /// Unit direction 1.
        d1: Vector3,
        /// Count along it.
        n1: usize,
        /// Step along it (mm).
        s1: Real,
        /// Unit direction 2.
        d2: Vector3,
        /// Count along it (1: a single row).
        n2: usize,
        /// Step along it (mm).
        s2: Real,
        /// Places of the grid with no hole: the Pattern's copy numbers to
        /// suppress (`PatternFeature::suppressed`, the original is 1).
        missing: Vec<usize>,
    },
    /// Equal angles round a circle, or along an arc of it.
    Circle {
        /// Index of the original hole in the group.
        first: usize,
        /// The circle's centre.
        center: Point3,
        /// Its axis (unit); the copies follow it counter-clockwise.
        axis: Vector3,
        /// Count of places (holes and gaps).
        n: usize,
        /// Radius (mm).
        radius: Real,
        /// From the first place to the last (radians), a whole turn for a
        /// full circle.
        angle: Real,
        /// Places with no hole: copy numbers to suppress.
        missing: Vec<usize>,
    },
    /// Half the holes, mirrored across a plane.
    Mirror {
        /// A point of the mirror plane.
        point: Point3,
        /// Its normal (unit).
        normal: Vector3,
        /// The half that is made (indices into the group's `holes`).
        half: Vec<usize>,
        /// How that half lies (its `first` indexes into `half`).
        inner: Box<Layout>,
    },
}

impl Layout {
    /// The layout's text after the hole: ` - rectangular pattern 3 × 2, 20 × 15 mm`.
    pub fn label(&self) -> String {
        let gaps = |m: &[usize]| match m.len() {
            0 => String::new(),
            1 => ", 1 place empty".to_owned(),
            k => format!(", {k} places empty"),
        };
        match self {
            Layout::Centres => String::new(),
            Layout::Grid {
                n1,
                s1,
                n2,
                s2,
                missing,
                ..
            } => {
                if *n2 > 1 {
                    format!(
                        " - rectangular pattern {n1} × {n2}, {} × {} mm{}",
                        num(*s1),
                        num(*s2),
                        gaps(missing)
                    )
                } else {
                    format!(
                        " - rectangular pattern {n1}, {} mm{}",
                        num(*s1),
                        gaps(missing)
                    )
                }
            }
            Layout::Circle {
                n,
                radius,
                angle,
                missing,
                ..
            } => {
                let full = (angle - std::f64::consts::TAU).abs() < 1e-9;
                if full {
                    format!(
                        " - circular pattern {n} on Ø{}{}",
                        num(2.0 * radius),
                        gaps(missing)
                    )
                } else {
                    format!(
                        " - circular pattern {n} over {}° on Ø{}{}",
                        num(angle.to_degrees()),
                        num(2.0 * radius),
                        gaps(missing)
                    )
                }
            }
            Layout::Mirror { inner, .. } => format!("{} - mirrored", inner.label()),
        }
    }
}

/// Equal holes drilled from one plane.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleGroup {
    /// Indices into [`Found::holes`].
    pub holes: Vec<usize>,
    /// How they lie.
    pub layout: Layout,
}

impl HoleGroup {
    /// The row's text: `4 × Ø6.6 through - rectangular pattern 2 × 2, 20 × 15 mm`.
    pub fn label(&self, found: &Found) -> String {
        let Some(h) = self.holes.first().map(|&i| &found.holes[i]) else {
            return String::new();
        };
        let n = self.holes.len();
        let mut s = if n > 1 {
            format!("{n} × {}", h.label())
        } else {
            h.label()
        };
        s += &self.layout.label();
        if let Some(t) = &h.standard {
            s += &format!(" ({t})");
        }
        s
    }
}

/// What [`find`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Found {
    /// The holes.
    pub holes: Vec<FoundHole>,
    /// Holes grouped by shape and plane, with their layout.
    pub groups: Vec<HoleGroup>,
    /// Chains of rounds and chamfers (stage 2).
    pub blends: Vec<FoundBlend>,
    /// Pockets, slots, steps and bosses (stage 3).
    pub shapes: Vec<FoundShape>,
    /// The base of the one imported body (stage 4).
    pub base: Option<FoundBase>,
    /// What is left alone.
    pub left: Vec<LeftAlone>,
}

/// One item of [`Found::items`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    /// A hole group.
    Group(usize),
    /// A chain of rounds or chamfers.
    Blend(usize),
    /// A pocket, slot, step or boss.
    Shape(usize),
    /// The base (an Extrude or a Revolve instead of the import).
    Base,
}

impl Found {
    /// How many items there are to accept: the hole groups, then the blends,
    /// then the shapes, then the base (see [`Found::item`]).
    pub fn items(&self) -> usize {
        self.groups.len() + self.blends.len() + self.shapes.len() + usize::from(self.base.is_some())
    }

    /// What item `i` is.
    pub fn item(&self, i: usize) -> Option<Item> {
        let (g, b) = (self.groups.len(), self.blends.len());
        if i < g {
            Some(Item::Group(i))
        } else if i < g + b {
            Some(Item::Blend(i - g))
        } else {
            let k = i - g - b;
            if k < self.shapes.len() {
                Some(Item::Shape(k))
            } else {
                (i < self.items()).then_some(Item::Base)
            }
        }
    }

    /// The faces of item `i` (lit in the view).
    pub fn item_faces(&self, i: usize) -> Vec<String> {
        let refs: Vec<&FaceRef> = match self.item(i) {
            Some(Item::Group(g)) => self.groups[g]
                .holes
                .iter()
                .flat_map(|&h| self.holes[h].faces.iter())
                .collect(),
            Some(Item::Blend(b)) => self.blends[b].faces.iter().collect(),
            Some(Item::Shape(k)) => self.shapes[k].faces.iter().collect(),
            Some(Item::Base) => self.base.iter().flat_map(|b| b.faces.iter()).collect(),
            None => Vec::new(),
        };
        refs.into_iter().map(|f| f.face.clone()).collect()
    }

    /// Item `i`'s text.
    pub fn item_label(&self, i: usize) -> String {
        match self.item(i) {
            Some(Item::Group(g)) => self.groups[g].label(self),
            Some(Item::Blend(b)) => self.blends[b].label(),
            Some(Item::Shape(k)) => self.shapes[k].label(),
            Some(Item::Base) => self
                .base
                .as_ref()
                .map(|b| b.label.clone())
                .unwrap_or_default(),
            None => String::new(),
        }
    }

    /// A copy with face and body names replaced by `map` (those it has).
    pub fn renamed(&self, map: &HashMap<String, String>) -> Found {
        let r = |n: &mut String| {
            if let Some(x) = map.get(n.as_str()) {
                *n = x.clone();
            }
        };
        let mut f = self.clone();
        for h in &mut f.holes {
            r(&mut h.body);
            r(&mut h.entry.face);
            h.faces.iter_mut().for_each(|x| r(&mut x.face));
        }
        for b in &mut f.blends {
            r(&mut b.body);
            b.faces.iter_mut().for_each(|x| r(&mut x.face));
            for e in &mut b.edges {
                e.faces.iter_mut().for_each(r);
            }
        }
        for s in &mut f.shapes {
            r(&mut s.body);
            r(&mut s.sketch_face);
            if let Some(e) = &mut s.end_face {
                r(e);
            }
            s.faces.iter_mut().for_each(|x| r(&mut x.face));
        }
        f.base = None;
        f
    }
}

/// The ids of the part's Import features (their faces are `<id>:…`).
pub fn import_ids(part: &PartDocument) -> Vec<String> {
    part.features
        .iter()
        .filter_map(|f| match f {
            Feature::BodyOp(b) if matches!(b.op, BodyOp::Import(_)) => Some(b.id.clone()),
            _ => None,
        })
        .collect()
}

fn num(x: Real) -> String {
    super::hole::num(x, 2)
}

fn describe(s: &HoleSpec) -> String {
    let mut t = format!("Ø{}", num(s.diameter));
    match s.termination {
        Termination::ThroughAll => t += " through",
        _ => {
            t += &format!(" × {}", num(s.depth));
            if s.drill_point.angled() {
                t += &format!(", point {}°", num(s.point_angle.to_degrees()));
            } else {
                t += ", flat";
            }
        }
    }
    match s.seat {
        SeatType::Counterbore => {
            t += &format!(
                ", counterbore Ø{} × {}",
                num(s.seat_diameter),
                num(s.seat_depth)
            )
        }
        SeatType::Countersink => {
            t += &format!(
                ", countersink Ø{} × {}°",
                num(s.csink_diameter),
                num(s.csink_angle.to_degrees())
            )
        }
        _ => {}
    }
    if let Some(th) = s.tapped_thread() {
        t = format!("{} tapped, {t}", th.designation);
    }
    t
}

// ------------------------------------------------------------ geometry ---

/// A face read about an axis `(o, k)`: `t` along it, `r` from it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    /// A cylinder of radius `r` from `t0` to `t1`, material outside.
    Bore { r: Real, t0: Real, t1: Real },
    /// A cone, radius `r0` at `t0` and `r1` at `t1`, material outside.
    Cone {
        r0: Real,
        r1: Real,
        t0: Real,
        t1: Real,
    },
    /// A planar disc (`r_in` 0) or ring square to the axis at `t`.
    Flat { t: Real, r_in: Real, r_out: Real },
}

struct Ctx<'a> {
    body: &'a BRep,
    tol: Real,
    /// Edge → faces using it.
    edge_faces: HashMap<crate::kernel::EdgeId, Vec<FaceId>>,
    /// Face → its solid.
    solid_of: HashMap<FaceId, SolidId>,
}

impl<'a> Ctx<'a> {
    /// The faces and edges of `body`'s closed solids.
    fn new(body: &'a BRep) -> Self {
        let size = size_of(body);
        let mut ctx = Ctx {
            body,
            tol: (size * 1e-5).max(1e-5),
            edge_faces: HashMap::new(),
            solid_of: HashMap::new(),
        };
        for (sid, s) in body.solids() {
            if s.open || s.mesh {
                continue;
            }
            for sh in &s.shells {
                for &f in &sh.faces {
                    ctx.solid_of.insert(f, sid);
                    for e in face_edges(body, f) {
                        ctx.edge_faces.entry(e).or_default().push(f);
                    }
                }
            }
        }
        ctx
    }
}

fn surface_of(body: &BRep, f: FaceId) -> Option<&Surface> {
    let face = body.face(f)?;
    face.facet_of
        .and_then(|s| body.surface(s))
        .or_else(|| body.surface(face.surface))
}

fn face_edges(body: &BRep, f: FaceId) -> Vec<crate::kernel::EdgeId> {
    let Some(face) = body.face(f) else {
        return Vec::new();
    };
    std::iter::once(&face.outer)
        .chain(&face.inner)
        .flat_map(|l| l.coedges.iter().map(|c| c.edge))
        .collect()
}

impl Ctx<'_> {
    fn neighbours(&self, f: FaceId) -> Vec<FaceId> {
        let mut v = Vec::new();
        for e in face_edges(self.body, f) {
            for &g in self.edge_faces.get(&e).into_iter().flatten() {
                if g != f && !v.contains(&g) {
                    v.push(g);
                }
            }
        }
        v
    }

    /// Whether face `f` goes all the way round the axis (no gap of a quarter turn in its mesh).
    fn full_turn(&self, f: FaceId, o: &Point3, k: &Vector3) -> bool {
        let Some(m) = self.body.face(f).and_then(|x| x.mesh.as_ref()) else {
            return false;
        };
        let x = Vector3::ith(
            (0..3)
                .min_by(|&i, &j| k[i].abs().total_cmp(&k[j].abs()))
                .unwrap_or(0),
            1.0,
        );
        let x = (x - k * x.dot(k)).normalize();
        let y = k.cross(&x);
        let mut a: Vec<Real> = m
            .positions
            .iter()
            .map(|p| {
                let v = p - o;
                v.dot(&y).atan2(v.dot(&x))
            })
            .collect();
        if a.len() < 3 {
            return false;
        }
        a.sort_by(|p, q| p.total_cmp(q));
        let wrap = a[0] + std::f64::consts::TAU - a[a.len() - 1];
        let gap = a.windows(2).map(|w| w[1] - w[0]).fold(wrap, Real::max);
        gap < std::f64::consts::FRAC_PI_2
    }

    /// A circle edge's radius when it is centred on the axis and square to it.
    fn coaxial_circle(&self, e: crate::kernel::EdgeId, o: &Point3, k: &Vector3) -> Option<Real> {
        let edge = self.body.edge(e)?;
        let Curve::Circle(c) = self.body.curve(edge.curve)? else {
            return None;
        };
        let v = c.center - o;
        let off = (v - k * v.dot(k)).norm();
        (off < self.tol && c.normal.cross(k).norm() < 1e-6).then_some(c.radius)
    }

    /// Face `f` read about the axis, if it is a surface of revolution about it
    /// with the material outside (a planar face: square to it, bounded by
    /// circles about it).
    fn piece(&self, f: FaceId, o: &Point3, k: &Vector3) -> Option<Piece> {
        let face = self.body.face(f)?;
        let m = face.mesh.as_ref()?;
        if m.positions.is_empty() {
            return None;
        }
        let mut ts = Vec::with_capacity(m.positions.len());
        let mut rs = Vec::with_capacity(m.positions.len());
        let mut inward = 0.0;
        let mut along = 0.0;
        for (p, n) in m.positions.iter().zip(&m.normals) {
            let v = p - o;
            let t = v.dot(k);
            let radial = v - k * t;
            let r = radial.norm();
            ts.push(t);
            rs.push(r);
            if r > self.tol {
                inward += radial.dot(n) / r;
            }
            along += n.dot(k).abs();
        }
        let count = ts.len() as Real;
        let (t0, t1) = min_max(&ts);
        let (r0, r1) = min_max(&rs);
        let tol = self.tol;
        if t1 - t0 < tol {
            // Square to the axis: every edge a circle about it.
            if along / count < 1.0 - 1e-6 {
                return None;
            }
            let mut radii = Vec::new();
            for e in face_edges(self.body, f) {
                let r = self.coaxial_circle(e, o, k)?;
                if !radii.iter().any(|x: &Real| (x - r).abs() < tol) {
                    radii.push(r);
                }
            }
            return match radii.as_slice() {
                [r] => Some(Piece::Flat {
                    t: (t0 + t1) / 2.0,
                    r_in: 0.0,
                    r_out: *r,
                }),
                [a, b] => Some(Piece::Flat {
                    t: (t0 + t1) / 2.0,
                    r_in: a.min(*b),
                    r_out: a.max(*b),
                }),
                _ => None,
            };
        }
        if inward >= 0.0 {
            return None; // the material is inside: a shaft or a boss
        }
        if r1 - r0 < tol {
            return Some(Piece::Bore {
                r: (r0 + r1) / 2.0,
                t0,
                t1,
            });
        }
        // A cone: r linear in t.
        let (mt, mr) = (
            ts.iter().sum::<Real>() / count,
            rs.iter().sum::<Real>() / count,
        );
        let (mut stt, mut str_) = (0.0, 0.0);
        for (t, r) in ts.iter().zip(&rs) {
            stt += (t - mt) * (t - mt);
            str_ += (t - mt) * (r - mr);
        }
        if stt <= 0.0 {
            return None;
        }
        let b = str_ / stt;
        let a = mr - b * mt;
        let fits = ts
            .iter()
            .zip(&rs)
            .all(|(t, r)| (a + b * t - r).abs() < 10.0 * tol);
        (fits && b.abs() > 1e-4).then_some(Piece::Cone {
            r0: (a + b * t0).max(0.0),
            r1: (a + b * t1).max(0.0),
            t0,
            t1,
        })
    }
}

fn min_max(v: &[Real]) -> (Real, Real) {
    v.iter()
        .fold((Real::INFINITY, Real::NEG_INFINITY), |(a, b), &x| {
            (a.min(x), b.max(x))
        })
}

fn face_ref(body: &BRep, f: FaceId) -> Option<FaceRef> {
    let face = body.face(f)?;
    let name = face.name.clone()?;
    let m = face.mesh.as_ref()?;
    // The centre of the largest triangle: well inside the face.
    let tri = m.triangles.iter().max_by(|a, b| {
        let area = |t: &[u32; 3]| {
            let [p, q, s] = t.map(|i| m.positions[i as usize]);
            (q - p).cross(&(s - p)).norm()
        };
        area(a).total_cmp(&area(b))
    })?;
    let [p, q, s] = tri.map(|i| m.positions[i as usize].coords);
    let c = (p + q + s) / 3.0;
    Some(FaceRef {
        face: name,
        hint: [c.x, c.y, c.z],
    })
}

/// The size of the body's box (the tolerances follow it).
fn size_of(body: &BRep) -> Real {
    let mut lo = Vector3::repeat(Real::INFINITY);
    let mut hi = Vector3::repeat(Real::NEG_INFINITY);
    for (_, f) in body.faces() {
        if let Some(m) = &f.mesh {
            for p in &m.positions {
                lo = lo.inf(&p.coords);
                hi = hi.sup(&p.coords);
            }
        }
    }
    let d = (hi - lo).norm();
    if d.is_finite() { d } else { 1.0 }
}

// --------------------------------------------------------------- holes ---

/// Finds the holes of the part's imported bodies (faces named after an
/// Import feature), groups equal ones and reads their layouts.
pub fn find(part: &PartDocument, tables: &Standards) -> Found {
    let body = &part.body;
    let imports = import_ids(part);
    let imported = |f: FaceId| of_import(body, &imports, f);
    let ctx = Ctx::new(body);
    let mut found = Found::default();
    let mut seen: HashSet<FaceId> = HashSet::new();
    let mut faces: Vec<FaceId> = ctx.solid_of.keys().copied().collect();
    faces.sort();
    for f in faces {
        if seen.contains(&f) || !imported(f) {
            continue;
        }
        let Some(Surface::Cylinder(c)) = surface_of(body, f) else {
            continue;
        };
        let k = c.axis.into_inner();
        let o = c.origin;
        // A hole's bore goes all the way round; a strip of a cylinder is a round.
        if !matches!(ctx.piece(f, &o, &k), Some(Piece::Bore { .. })) || !ctx.full_turn(f, &o, &k) {
            continue;
        }
        // Grow the hole over the faces of revolution about this axis.
        let mut comp = vec![f];
        let mut pieces = HashMap::new();
        if let Some(p) = ctx.piece(f, &o, &k) {
            pieces.insert(f, p);
        }
        let mut i = 0;
        while i < comp.len() {
            for g in ctx.neighbours(comp[i]) {
                if comp.contains(&g) || ctx.solid_of.get(&g) != ctx.solid_of.get(&f) {
                    continue;
                }
                let Some(p) = ctx.piece(g, &o, &k) else {
                    continue;
                };
                if matches!(p, Piece::Flat { .. }) {
                    // Inside the hole only when every neighbour is.
                    let inside = ctx.neighbours(g).iter().all(|&h| {
                        matches!(
                            ctx.piece(h, &o, &k),
                            Some(Piece::Bore { .. } | Piece::Cone { .. })
                        )
                    });
                    if !inside {
                        continue;
                    }
                }
                pieces.insert(g, p);
                comp.push(g);
            }
            i += 1;
        }
        seen.extend(comp.iter().copied());
        let refs: Vec<FaceRef> = comp.iter().filter_map(|&g| face_ref(body, g)).collect();
        let at = o + k * match pieces.get(&f) {
            Some(Piece::Bore { t0, t1, .. }) => (t0 + t1) / 2.0,
            _ => 0.0,
        };
        let left = |reason: &str| LeftAlone {
            faces: refs.clone(),
            at,
            reason: reason.into(),
        };
        if !comp.iter().all(|&g| imported(g)) {
            found.left.push(left(
                "it is not all of the import (a later feature made part of it)",
            ));
            continue;
        }
        let solid = ctx.solid_of[&f];
        let body_name = body
            .solid(solid)
            .and_then(|s| s.name.clone())
            .unwrap_or_default();
        match read_hole(&ctx, &comp, &pieces, &o, &k, tables) {
            Ok((entry, center, dir, spec, standard)) => {
                let Some(entry) = face_ref(body, entry) else {
                    found.left.push(left("its entry face has no name"));
                    continue;
                };
                found.holes.push(FoundHole {
                    body: body_name,
                    faces: refs,
                    entry,
                    center,
                    dir,
                    spec,
                    standard,
                });
            }
            Err(reason) => found.left.push(left(&reason)),
        }
    }
    found.groups = group(&found.holes, ctx.tol, body);
    blends::find_blends(&ctx, &imported, &seen, &mut found);
    shapes::find_shapes(&ctx, &imported, &seen, &mut found);
    // A round inside a pocket (a corner along its walls) is part of the pocket's outline.
    let in_shapes: HashSet<&str> = found
        .shapes
        .iter()
        .flat_map(|s| s.faces.iter().map(|f| f.face.as_str()))
        .collect();
    let blends = std::mem::take(&mut found.blends);
    found.blends = blends
        .into_iter()
        .filter(|b| !b.faces.iter().any(|f| in_shapes.contains(f.face.as_str())))
        .collect();
    let left = std::mem::take(&mut found.left);
    found.left = left
        .into_iter()
        .filter(|l| !l.faces.iter().all(|f| in_shapes.contains(f.face.as_str())))
        .collect();
    if !found.blends.is_empty() {
        shapes_after_blends(part, &imports, &mut found);
    }
    base::find_base(part, &ctx, &mut found);
    found
}

/// Whether face `f` is one of the imports' own (`Import1:F12`, or of a
/// further body `Import1#2:F12`).
fn of_import(body: &BRep, imports: &[String], f: FaceId) -> bool {
    body.face(f)
        .and_then(|x| x.name.as_deref())
        .is_some_and(|n| {
            imports.iter().any(|id| {
                n.strip_prefix(id.as_str()).is_some_and(|r| {
                    let r = r
                        .strip_prefix('#')
                        .map_or(r, |x| x.trim_start_matches(|c: char| c.is_ascii_digit()));
                    r.starts_with(':')
                })
            })
        })
}

/// Rounds and chamfers along a pocket's floor or entry hide it from stage 3
/// (its floor meets no walls): the shapes are read again on a copy of the
/// part with the blends taken back to their edges (the Delete Face the
/// proposal starts with), and the new ones added to `found`.
fn shapes_after_blends(part: &PartDocument, imports: &[String], found: &mut Found) {
    let mut p = part.clone();
    let mut bodies: Vec<(&str, Vec<FaceRef>)> = Vec::new();
    for b in &found.blends {
        match bodies.iter_mut().find(|(n, _)| *n == b.body) {
            Some((_, v)) => v.extend(b.faces.iter().cloned()),
            None => bodies.push((&b.body, b.faces.clone())),
        }
    }
    for (_, faces) in bodies {
        let mut op = DeleteFaceOp::new();
        op.heal = true;
        op.faces = faces;
        match p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(op))) {
            Ok(id) if !p.feature_health.contains_key(&id) => {}
            _ => return,
        }
    }
    let body = &p.body;
    let ctx = Ctx::new(body);
    let holes: HashSet<&str> = found
        .holes
        .iter()
        .flat_map(|h| h.faces.iter().map(|f| f.face.as_str()))
        .collect();
    let taken: HashSet<FaceId> = ctx
        .solid_of
        .keys()
        .copied()
        .filter(|&f| {
            body.face(f)
                .and_then(|x| x.name.as_deref())
                .is_some_and(|n| holes.contains(n))
        })
        .collect();
    let mut more = Found::default();
    shapes::find_shapes(&ctx, &|f| of_import(body, imports, f), &taken, &mut more);
    let known: HashSet<String> = found
        .shapes
        .iter()
        .flat_map(|s| s.faces.iter().map(|f| f.face.clone()))
        .collect();
    let new: Vec<FoundShape> = more
        .shapes
        .into_iter()
        .filter(|s| !s.faces.iter().any(|f| known.contains(&f.face)))
        .collect();
    let names: HashSet<String> = new
        .iter()
        .flat_map(|s| s.faces.iter().map(|f| f.face.clone()))
        .collect();
    found
        .left
        .retain(|l| !l.faces.iter().all(|f| names.contains(&f.face)));
    found.shapes.extend(new);
}

type Read = (FaceId, Point3, Vector3, HoleSpec, Option<String>);

/// The hole made of faces `comp` read along the axis.
fn read_hole(
    ctx: &Ctx,
    comp: &[FaceId],
    pieces: &HashMap<FaceId, Piece>,
    o: &Point3,
    k: &Vector3,
    tables: &Standards,
) -> Result<Read, String> {
    let tol = ctx.tol;
    let (mut lo, mut hi) = (Real::INFINITY, Real::NEG_INFINITY);
    for p in pieces.values() {
        let (a, b) = match *p {
            Piece::Bore { t0, t1, .. } | Piece::Cone { t0, t1, .. } => (t0, t1),
            Piece::Flat { t, .. } => (t, t),
        };
        lo = lo.min(a);
        hi = hi.max(b);
    }
    // The openings: faces next to the hole, at either end.
    let mut ends: [Vec<FaceId>; 2] = [Vec::new(), Vec::new()];
    for &g in comp {
        for h in ctx.neighbours(g) {
            if comp.contains(&h) {
                continue;
            }
            let Some(m) = ctx.body.face(h).and_then(|x| x.mesh.clone()) else {
                continue;
            };
            // Which end it touches: the shared edges' points.
            let shared: Vec<_> = face_edges(ctx.body, g)
                .into_iter()
                .filter(|e| face_edges(ctx.body, h).contains(e))
                .collect();
            let mut ts = Vec::new();
            for e in shared {
                if let Some(ed) = ctx.body.edge(e) {
                    for v in [ed.start, ed.end] {
                        if let Some(v) = ctx.body.vertex(v) {
                            ts.push((v.point - o).dot(k));
                        }
                    }
                }
            }
            if ts.is_empty() {
                ts.extend(m.positions.iter().map(|p| (p - o).dot(k)));
            }
            let mean = ts.iter().sum::<Real>() / ts.len() as Real;
            let end = usize::from((mean - lo).abs() > (hi - mean).abs());
            if !ends[end].contains(&h) {
                ends[end].push(h);
            }
        }
    }
    // An end is an entry when one planar face square to the axis lies there.
    let entry_at = |end: usize| -> Option<FaceId> {
        let t = if end == 0 { lo } else { hi };
        match ends[end].as_slice() {
            [h] => match surface_of(ctx.body, *h) {
                Some(Surface::Plane(p))
                    if p.normal.cross(k).norm() < 1e-6
                        && ((p.origin - o).dot(k) - t).abs() < tol =>
                {
                    Some(*h)
                }
                _ => None,
            },
            _ => None,
        }
    };
    let open = [!ends[0].is_empty(), !ends[1].is_empty()];
    let through = open[0] && open[1];
    if !open[0] && !open[1] {
        return Err("it does not open onto any face".into());
    }
    // The segments in order from either end.
    let seq = |end: usize| -> Vec<(Real, Piece)> {
        // t' measured from the end into the material.
        let (base, s) = if end == 0 { (lo, 1.0) } else { (hi, -1.0) };
        let mut v: Vec<(Real, Piece)> = Vec::new();
        for p in pieces.values() {
            let q = match *p {
                Piece::Bore { r, t0, t1 } => {
                    let (a, b) = ((t0 - base) * s, (t1 - base) * s);
                    Piece::Bore {
                        r,
                        t0: a.min(b),
                        t1: a.max(b),
                    }
                }
                Piece::Cone { r0, r1, t0, t1 } => {
                    let (a, b) = ((t0 - base) * s, (t1 - base) * s);
                    if a <= b {
                        Piece::Cone {
                            r0,
                            r1,
                            t0: a,
                            t1: b,
                        }
                    } else {
                        Piece::Cone {
                            r0: r1,
                            r1: r0,
                            t0: b,
                            t1: a,
                        }
                    }
                }
                Piece::Flat { t, r_in, r_out } => Piece::Flat {
                    t: (t - base) * s,
                    r_in,
                    r_out,
                },
            };
            let key = match q {
                Piece::Bore { t0, .. } | Piece::Cone { t0, .. } => t0,
                Piece::Flat { t, .. } => t,
            };
            // Pieces of one face of revolution (the kernel's halves) are one.
            if !v.iter().any(|(_, x)| same_piece(x, &q, tol)) {
                v.push((key, q));
            }
        }
        // Levels a hair apart are one level (a floor and the bore below it).
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        for i in 1..v.len() {
            if v[i].0 - v[i - 1].0 < 10.0 * tol {
                v[i].0 = v[i - 1].0;
            }
        }
        v.sort_by(|a, b| {
            a.0.total_cmp(&b.0).then_with(|| {
                // At one level a wall comes after the flat that starts it.
                let w = |p: &Piece| u8::from(!matches!(p, Piece::Flat { .. }));
                w(&a.1).cmp(&w(&b.1))
            })
        });
        v
    };
    // Which end to drill from.
    let mut order: Vec<usize> = (0..2).filter(|&e| open[e]).collect();
    if through {
        // A seat says where it was drilled from; else the end facing up the
        // most (+Z, then +Y, then +X), so the holes of one plate agree.
        let has_seat =
            |e: usize| parse(&seq(e), through, tol).is_ok_and(|s| s.seat != SeatType::None);
        let up = |e: usize| {
            let n = if e == 0 { -k } else { *k };
            (n.z, n.y, n.x)
        };
        order.sort_by(|&a, &b| {
            has_seat(b).cmp(&has_seat(a)).then_with(|| {
                up(b)
                    .partial_cmp(&up(a))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        });
    }
    let mut why = String::from("it is entered from a curved or inclined face");
    for end in order {
        let Some(entry) = entry_at(end) else {
            continue;
        };
        match parse(&seq(end), through, tol) {
            Ok(mut spec) => {
                let (dir, t) = if end == 0 { (*k, lo) } else { (-k, hi) };
                let center = o + k * t;
                let standard = match_standard(&mut spec, tables, tol);
                tidy(&mut spec);
                return Ok((entry, center, dir, spec, standard));
            }
            Err(e) => why = e,
        }
    }
    Err(why)
}

fn same_piece(a: &Piece, b: &Piece, tol: Real) -> bool {
    let n = |x: Real, y: Real| (x - y).abs() < tol;
    match (*a, *b) {
        (
            Piece::Bore { r, t0, t1 },
            Piece::Bore {
                r: s,
                t0: u0,
                t1: u1,
            },
        ) => n(r, s) && n(t0, u0) && n(t1, u1),
        (
            Piece::Cone { r0, r1, t0, t1 },
            Piece::Cone {
                r0: s0,
                r1: s1,
                t0: u0,
                t1: u1,
            },
        ) => n(r0, s0) && n(r1, s1) && n(t0, u0) && n(t1, u1),
        (
            Piece::Flat { t, r_in, r_out },
            Piece::Flat {
                t: u,
                r_in: a,
                r_out: b,
            },
        ) => n(t, u) && n(r_in, a) && n(r_out, b),
        _ => false,
    }
}

/// The Hole a segment list (from the entry, `t` into the material) is.
fn parse(seq: &[(Real, Piece)], through: bool, tol: Real) -> Result<HoleSpec, String> {
    let near = |a: Real, b: Real| (a - b).abs() < 10.0 * tol;
    let mut i = 0;
    let mut spec = HoleSpec::simple(1.0, 1.0);
    // The seat.
    let mut seat_r = None;
    match seq {
        [
            (_, Piece::Bore { r: rs, t0, t1: ds }),
            (_, Piece::Flat { t, r_in, r_out }),
            (_, Piece::Bore { r: rb, .. }),
            ..,
        ] if near(*t0, 0.0)
            && near(*t, *ds)
            && near(*r_out, *rs)
            && near(*r_in, *rb)
            && rs > rb =>
        {
            spec.seat = SeatType::Counterbore;
            spec.seat_diameter = 2.0 * rs;
            spec.seat_depth = *ds;
            seat_r = Some(*rb);
            i = 2;
        }
        [
            (_, Piece::Cone { r0, r1, t0, t1 }),
            (_, Piece::Bore { r: rb, .. }),
            ..,
        ] if near(*t0, 0.0) && r0 > r1 && near(*r1, *rb) => {
            spec.seat = SeatType::Countersink;
            spec.csink_diameter = 2.0 * r0;
            spec.csink_angle = 2.0 * ((r0 - r1) / (t1 - t0)).atan();
            seat_r = Some(*rb);
            i = 1;
        }
        _ => {}
    }
    let Some((_, Piece::Bore { r, t0, t1 })) = seq.get(i) else {
        return Err("its shape along the axis is not a hole's".into());
    };
    if seat_r.is_none() && !near(*t0, 0.0) {
        return Err("its bore does not start at the entry face".into());
    }
    if seat_r.is_some_and(|rb| !near(rb, *r)) {
        return Err("its seat does not match its bore".into());
    }
    spec.diameter = 2.0 * r;
    let rest = &seq[i + 1..];
    match rest {
        [] if through => {
            spec.termination = Termination::ThroughAll;
            spec.drill_point = DrillPoint::Flat;
            spec.depth = *t1;
        }
        [(_, Piece::Flat { t, r_in, r_out })] if !through && near(*t, *t1) && *r_in < tol => {
            if !near(*r_out, *r) {
                return Err("its bottom does not match its bore".into());
            }
            spec.termination = Termination::Distance;
            spec.drill_point = DrillPoint::Flat;
            spec.depth = *t1;
        }
        [
            (
                _,
                Piece::Cone {
                    r0,
                    r1,
                    t0: c0,
                    t1: c1,
                },
            ),
        ] if !through && near(*c0, *t1) && near(*r0, *r) && *r1 < 100.0 * tol => {
            spec.termination = Termination::Distance;
            spec.drill_point = DrillPoint::Angle;
            spec.depth = *t1;
            spec.point_angle = 2.0 * (r0 / (c1 - c0)).atan();
        }
        _ => return Err("it has other shapes along its bore (steps, grooves)".into()),
    }
    if spec.seat == SeatType::Counterbore && spec.seat_depth >= spec.depth - tol {
        return Err("its counterbore is as deep as the hole".into());
    }
    Ok(spec)
}

/// Rounds the spec's numbers, so equal holes give equal specs.
fn tidy(s: &mut HoleSpec) {
    let mm = |x: &mut Real| *x = (*x * 1e6).round() / 1e6;
    let rad = |x: &mut Real| {
        let d = (x.to_degrees() * 1e4).round() / 1e4;
        *x = d.to_radians();
    };
    mm(&mut s.diameter);
    mm(&mut s.depth);
    mm(&mut s.seat_diameter);
    mm(&mut s.seat_depth);
    mm(&mut s.csink_diameter);
    rad(&mut s.point_angle);
    rad(&mut s.csink_angle);
}

/// The standards tables' name for the bore: a clearance hole of a fastener
/// size or a tapped hole's minor diameter (then the spec becomes that type);
/// a tap drill size is named only.
fn match_standard(spec: &mut HoleSpec, tables: &Standards, tol: Real) -> Option<String> {
    let d = spec.diameter;
    let eq = |x: Real| (x - d).abs() < tol.max(1e-4);
    let clearance = || {
        let mut best: Option<(&str, &str, FastenerFit)> = None;
        for row in &tables.clearance {
            for fit in [FastenerFit::Normal, FastenerFit::Close, FastenerFit::Loose] {
                if eq(row.diameter(fit)) && best.is_none() {
                    best = Some((&row.standard, &row.size, fit));
                }
            }
        }
        best
    };
    let thread = || {
        tables.threads.iter().find_map(|t| {
            (!t.taper)
                .then(|| {
                    t.rows
                        .iter()
                        .find(|r| eq(r.minor))
                        .map(|r| (t.name.as_str(), r.designation.as_str()))
                })
                .flatten()
        })
    };
    let as_clearance = |spec: &mut HoleSpec, (st, size, fit): (&str, &str, FastenerFit)| {
        spec.hole_type = HoleType::Clearance;
        spec.clearance = Some(super::hole::ClearanceSpec {
            standard: st.to_owned(),
            fastener: String::new(),
            size: size.to_owned(),
            fit,
        });
        Some(format!("Clearance {size} ({st}, {})", fit.label()))
    };
    let as_tapped = |spec: &mut HoleSpec, (table, designation): (&str, &str)| {
        let th = ThreadSpec::from_table(tables, table, designation, true)?;
        spec.hole_type = HoleType::Tapped;
        spec.diameter = th.minor;
        spec.thread = Some(th);
        Some(format!("Tapped {designation}"))
    };
    // A seat goes with a clearance hole; a plain hole is first a thread.
    if spec.seat != SeatType::None {
        if let Some(c) = clearance() {
            return as_clearance(spec, c);
        }
    } else if let Some(t) = thread()
        && let Some(s) = as_tapped(spec, t)
    {
        return Some(s);
    }
    if let Some(c) = clearance() {
        return as_clearance(spec, c);
    }
    tables.threads.iter().find_map(|t| {
        t.rows
            .iter()
            .find(|r| eq(r.tap_drill))
            .map(|r| format!("tap drill of {}", r.designation))
    })
}

// -------------------------------------------------------------- groups ---

/// Groups equal holes drilled from one plane and reads their layouts.
fn group(holes: &[FoundHole], tol: Real, body: &BRep) -> Vec<HoleGroup> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (i, h) in holes.iter().enumerate() {
        let same = |g: &Vec<usize>| {
            let a = &holes[g[0]];
            a.body == h.body
                && a.spec == h.spec
                && a.dir.dot(&h.dir) > 1.0 - 1e-9
                && (h.center - a.center).dot(&a.dir).abs() < tol
        };
        match groups.iter_mut().find(|g| same(g)) {
            Some(g) => g.push(i),
            None => groups.push(vec![i]),
        }
    }
    groups
        .into_iter()
        .map(|g| {
            let pts: Vec<Point3> = g.iter().map(|&i| holes[i].center).collect();
            let layout = layout(&pts, &holes[g[0]].dir, tol, body);
            HoleGroup { holes: g, layout }
        })
        .collect()
}

/// The layout of centres `pts` in a plane square to `n`.
fn layout(pts: &[Point3], n: &Vector3, tol: Real, body: &BRep) -> Layout {
    let l = pattern_layout(pts, n, tol, body);
    if l != Layout::Centres {
        return l;
    }
    mirror_layout(pts, n, tol, body).unwrap_or(Layout::Centres)
}

/// A grid or a circle through every centre, in this order: a whole circle
/// round a cylinder of the body, a full grid, a whole circle, an arc round a
/// cylinder of the body, a grid with empty places, an arc.
fn pattern_layout(pts: &[Point3], n: &Vector3, tol: Real, body: &BRep) -> Layout {
    if pts.len() < 2 {
        return Layout::Centres;
    }
    let circle = circle_layout(pts, n, tol);
    let round = |c: &Layout| match c {
        Layout::Circle { center, axis, .. } => {
            coaxial_cylinder(body, center, axis, tol, &HashSet::new()).is_some()
        }
        _ => false,
    };
    let whole = |c: &Layout| match c {
        Layout::Circle { angle, missing, .. } => {
            (angle - std::f64::consts::TAU).abs() < 1e-9 && missing.is_empty()
        }
        _ => false,
    };
    let (whole_c, arc) = match circle {
        Some(c) if whole(&c) => (Some(c), None),
        other => (None, other),
    };
    // Four corners of a square are both a grid and a circle: a circle only
    // round a cylinder of the body (a flange's bore or rim).
    if let Some(c) = &whole_c
        && round(c)
    {
        return c.clone();
    }
    if let Some(g) = grid_layout(pts, n, tol, false) {
        return g;
    }
    if let Some(c) = whole_c {
        return c;
    }
    if let Some(c) = &arc
        && round(c)
    {
        return c.clone();
    }
    if let Some(g) = grid_layout(pts, n, tol, true) {
        return g;
    }
    arc.unwrap_or(Layout::Centres)
}

/// Half of the centres mirrored onto the other half across a plane square to
/// the entry plane, no centre on it; the half's own layout inside. Planes
/// are tried from the pairs of the first centre with each other one.
fn mirror_layout(pts: &[Point3], n: &Vector3, tol: Real, body: &BRep) -> Option<Layout> {
    if pts.len() < 2 || !pts.len().is_multiple_of(2) {
        return None;
    }
    let tol10 = 10.0 * tol;
    let mut best: Option<(u8, Layout)> = None;
    for j in 1..pts.len() {
        let d = pts[j] - pts[0];
        let Some(m) = (d - n * d.dot(n)).try_normalize(1e-9) else {
            continue;
        };
        let q = Point3::from((pts[0].coords + pts[j].coords) / 2.0);
        let side = |p: &Point3| (p - q).dot(&m);
        if pts.iter().any(|p| side(p).abs() < tol10) {
            continue;
        }
        let image = |p: &Point3| p - m * (2.0 * side(p));
        let paired = pts
            .iter()
            .all(|p| pts.iter().any(|r| (r - image(p)).norm() < tol10));
        if !paired {
            continue;
        }
        // The half on the side of the first centre is made.
        let s0 = side(&pts[0]).signum();
        let half: Vec<usize> = (0..pts.len())
            .filter(|&i| side(&pts[i]).signum() == s0)
            .collect();
        let hp: Vec<Point3> = half.iter().map(|&i| pts[i]).collect();
        let inner = pattern_layout(&hp, n, tol, body);
        // A plane of the part's origin first, then a mid plane of two faces.
        let rank = if mirror_origin_plane(&q, &m).is_some() {
            0
        } else if mid_faces(body, &q, &m, tol, &HashSet::new()).is_some() {
            1
        } else {
            2
        };
        if best.as_ref().is_none_or(|(r, _)| rank < *r) {
            best = Some((
                rank,
                Layout::Mirror {
                    point: q,
                    normal: m,
                    half,
                    inner: Box::new(inner),
                },
            ));
        }
    }
    best.map(|(_, l)| l)
}

/// The origin plane through `q` with normal `±m`, if it is one.
fn mirror_origin_plane(q: &Point3, m: &Vector3) -> Option<super::OriginPlane> {
    use super::OriginPlane;
    let k = (0..3).find(|&k| m[k].abs() > 1.0 - 1e-9)?;
    if q[k].abs() > 1e-6 {
        return None;
    }
    Some(match k {
        0 => OriginPlane::YZ,
        1 => OriginPlane::XZ,
        _ => OriginPlane::XY,
    })
}

/// Two parallel planar faces of the body (not in `skip`) whose middle is the
/// plane through `q` with normal `m`: the faces farthest out on either side.
fn mid_faces(
    body: &BRep,
    q: &Point3,
    m: &Vector3,
    tol: Real,
    skip: &HashSet<String>,
) -> Option<(String, String)> {
    let mut lo: Option<(Real, String)> = None;
    let mut hi: Option<(Real, String)> = None;
    for (f, face) in body.faces() {
        let Some(Surface::Plane(pl)) = surface_of(body, f) else {
            continue;
        };
        let Some(name) = face.name.clone() else {
            continue;
        };
        if pl.normal.cross(m).norm() > 1e-9 || skip.contains(&name) {
            continue;
        }
        let t = (pl.origin - q).dot(m);
        if t < 0.0 && lo.as_ref().is_none_or(|(x, _)| t < *x) {
            lo = Some((t, name));
        } else if t > 0.0 && hi.as_ref().is_none_or(|(x, _)| t > *x) {
            hi = Some((t, name));
        }
    }
    let ((a, na), (b, nb)) = (lo?, hi?);
    ((a + b).abs() < 10.0 * tol).then_some((nb, na))
}

/// A cylindrical face of the body (not named in `skip`) about the line
/// through `c` along `axis`.
fn coaxial_cylinder(
    body: &BRep,
    c: &Point3,
    axis: &Vector3,
    tol: Real,
    skip: &HashSet<String>,
) -> Option<String> {
    body.faces()
        .find_map(|(f, face)| match surface_of(body, f) {
            Some(Surface::Cylinder(cy)) => {
                let v = cy.origin - c;
                let on = cy.axis.cross(axis).norm() < 1e-6 && (v - axis * v.dot(axis)).norm() < tol;
                let name = face.name.clone()?;
                (on && !skip.contains(&name)).then_some(name)
            }
            _ => None,
        })
}

/// Centres on one circle at equal steps: round the whole of it, or along an
/// arc (at least 3 centres) — the arc starts after the widest gap, and
/// smaller gaps inside it are empty places.
fn circle_layout(pts: &[Point3], n: &Vector3, tol: Real) -> Option<Layout> {
    use std::f64::consts::TAU;
    if pts.len() < 3 {
        return None;
    }
    let (a, b, c) = (pts[0], pts[1], pts[2]);
    let (u, v) = (b - a, c - a);
    let w = u.cross(&v);
    if w.norm() < tol * tol {
        return None;
    }
    let center = a
        + (v.cross(&w) * u.norm_squared() + w.cross(&u) * v.norm_squared())
            / (2.0 * w.norm_squared());
    let radius = (a - center).norm();
    if radius < tol
        || pts
            .iter()
            .any(|p| ((p - center).norm() - radius).abs() > 10.0 * tol)
    {
        return None;
    }
    let x = (a - center) / radius;
    let y = n.cross(&x);
    let ang_of = |p: &Point3| {
        let d = p - center;
        let t = d.dot(&y).atan2(d.dot(&x));
        // The first point is at 0; a hair below it is 0 too, not a whole turn.
        if t < -1e-9 { t + TAU } else { t.max(0.0) }
    };
    let mut order: Vec<(Real, usize)> = pts
        .iter()
        .enumerate()
        .map(|(i, p)| (ang_of(p), i))
        .collect();
    order.sort_by(|p, q| p.0.total_cmp(&q.0));
    let m = order.len();
    let close = |t: Real, s: Real| (t - s).abs() * radius < 10.0 * tol;
    // Whole circle, equal steps.
    let step = TAU / m as Real;
    if order
        .iter()
        .enumerate()
        .all(|(i, (t, _))| close(*t, step * i as Real))
    {
        return Some(Layout::Circle {
            first: 0,
            center,
            axis: *n,
            n: m,
            radius,
            angle: TAU,
            missing: Vec::new(),
        });
    }
    // Gaps between neighbours, the last one round to the first.
    let gap = |i: usize| {
        let (t0, t1) = (order[i].0, order[(i + 1) % m].0);
        if i + 1 == m { t1 + TAU - t0 } else { t1 - t0 }
    };
    let widest = (0..m).max_by(|&i, &j| gap(i).total_cmp(&gap(j)))?;
    let g = (0..m)
        .filter(|&i| i != widest)
        .map(gap)
        .fold(Real::INFINITY, Real::min);
    if !g.is_finite() || g * radius <= 10.0 * tol {
        return None;
    }
    let start = (widest + 1) % m;
    let t0 = order[start].0;
    let mut places = Vec::with_capacity(m);
    for k in 0..m {
        let t = (order[(start + k) % m].0 - t0).rem_euclid(TAU);
        let slot = (t / g).round();
        if !close(t, slot * g) {
            return None;
        }
        places.push(slot as usize);
    }
    let count = places.last().copied()? + 1;
    // The arc must stay short of the whole turn and be mostly holes.
    if (count as Real - 1.0) * g >= TAU - g / 2.0 || count > 2 * m {
        return None;
    }
    let missing: Vec<usize> = (0..count)
        .filter(|s| !places.contains(s))
        .map(|s| s + 1)
        .collect();
    Some(Layout::Circle {
        first: order[start].1,
        center,
        axis: *n,
        n: count,
        radius,
        angle: g * (count - 1) as Real,
        missing,
    })
}

fn distinct(v: &[Real], tol: Real) -> Vec<Real> {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.total_cmp(b));
    let mut out: Vec<Real> = Vec::new();
    for x in s {
        if out.last().is_none_or(|l| x - l > tol) {
            out.push(x);
        }
    }
    out
}

fn evenly(v: &[Real], tol: Real) -> Option<Real> {
    let s = v.get(1)? - v[0];
    v.windows(2)
        .all(|w| (w[1] - w[0] - s).abs() < tol)
        .then_some(s)
}

/// A grid through every centre, each row and column with a centre in it;
/// `gaps`: places of the grid may be empty (at most half of them, the
/// original's corner taken), else every place has a centre.
fn grid_layout(pts: &[Point3], n: &Vector3, tol: Real, gaps: bool) -> Option<Layout> {
    let tol = 10.0 * tol;
    // Candidate first directions: the origin axes, then from the first point
    // to each other one; both ways, so the original can be any corner.
    let mut base: Vec<Vector3> = vec![Vector3::x(), Vector3::y(), Vector3::z()];
    base.extend(
        pts.iter()
            .skip(1)
            .filter_map(|p| (p - pts[0]).try_normalize(1e-12)),
    );
    let dirs = base.iter().flat_map(|d| [*d, -d]);
    for d in dirs {
        let d1 = d - n * d.dot(n);
        let Some(d1) = d1.try_normalize(1e-9) else {
            continue;
        };
        if d.cross(&d1).norm() > 1e-9 {
            continue; // not in the plane
        }
        let d2 = n.cross(&d1);
        let a: Vec<Real> = pts.iter().map(|p| p.coords.dot(&d1)).collect();
        let b: Vec<Real> = pts.iter().map(|p| p.coords.dot(&d2)).collect();
        let (ua, ub) = (distinct(&a, tol), distinct(&b, tol));
        let cells = ua.len() * ub.len();
        if cells != pts.len() && !(gaps && cells > pts.len() && cells <= 2 * pts.len()) {
            continue;
        }
        let (Some(s1), Some(s2)) = (
            evenly(&ua, tol).or((ua.len() == 1).then_some(0.0)),
            evenly(&ub, tol).or((ub.len() == 1).then_some(0.0)),
        ) else {
            continue;
        };
        let at = |x: Real, y: Real| {
            a.iter()
                .zip(&b)
                .position(|(p, q)| (p - x).abs() < tol && (q - y).abs() < tol)
        };
        // The original is the first corner.
        let Some(first) = at(ua[0], ub[0]) else {
            continue;
        };
        // A single column runs along the first direction.
        let swap = ua.len() == 1;
        let (d1, u1, s1, d2, u2, s2) = if swap {
            (d2, &ub, s2, d1, &ua, 0.0)
        } else {
            (d1, &ua, s1, d2, &ub, s2)
        };
        let mut missing = Vec::new();
        for (j, y) in u2.iter().enumerate() {
            for (i, x) in u1.iter().enumerate() {
                let (p, q) = if swap { (*y, *x) } else { (*x, *y) };
                if at(p, q).is_none() {
                    missing.push(j * u1.len() + i + 1);
                }
            }
        }
        if !gaps && !missing.is_empty() {
            continue;
        }
        return Some(Layout::Grid {
            first,
            d1,
            n1: u1.len(),
            s1,
            d2,
            n2: u2.len(),
            s2,
            missing,
        });
    }
    None
}

// ------------------------------------------------------------ proposal ---

/// The part with the accepted groups modelled as features.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// The part with the new features (regenerated).
    pub part: PartDocument,
    /// Ids of the features added, in history order.
    pub added: Vec<String>,
    /// Items left out, with the reason (index as in [`Found::items`]).
    pub dropped: Vec<(usize, String)>,
}

/// Adds the features of items `accepted` (see [`Found::items`]: hole groups,
/// then blends) to a copy of `part`: per body one Delete Face with Heal of
/// their faces, then a Hole per group (`patterns`: one hole + a Pattern or a
/// Mirror where the layout is one) and a Fillet / Chamfer per size of
/// blend. Holes come before the blends; when that does not rebuild, the
/// other way round. Each item must rebuild the original body ([`verify`]);
/// one that does not is left out and listed in [`Proposal::dropped`].
pub fn propose(
    part: &PartDocument,
    found: &Found,
    accepted: &[usize],
    patterns: bool,
) -> Result<Proposal, String> {
    let mixed = accepted
        .iter()
        .any(|&i| matches!(found.item(i), Some(Item::Group(_))))
        && accepted
            .iter()
            .any(|&i| matches!(found.item(i), Some(Item::Blend(_))));
    let orders: &[bool] = if mixed { &[false, true] } else { &[false] };
    let attempt =
        |items: &[usize], flips: &HashSet<usize>| -> Result<(PartDocument, Vec<String>), String> {
            let shapes = items
                .iter()
                .any(|&i| matches!(found.item(i), Some(Item::Shape(_))));
            // Pockets and bosses healed away with the rest, else filled / cut off.
            let fills: &[bool] = if shapes { &[false, true] } else { &[false] };
            let mut first = None;
            for &fill in fills {
                for &blends_first in orders {
                    match build(part, found, items, patterns, blends_first, fill, flips)
                        .and_then(|(p, added)| verify(part, &p).map(|()| (p, added)))
                    {
                        Ok(x) => return Ok(x),
                        Err(e) => {
                            first.get_or_insert(e);
                        }
                    }
                }
            }
            Err(first.unwrap_or_else(|| "nothing to recognise".into()))
        };
    // Everything at once first; when that does not check, item by item.
    let mut flips = HashSet::new();
    if let Ok((p, added)) = attempt(accepted, &flips) {
        return Ok(Proposal {
            part: p,
            added,
            dropped: Vec::new(),
        });
    }
    let mut good = Vec::new();
    let mut dropped = Vec::new();
    for &g in accepted {
        let one = HashSet::new();
        match attempt(&[g], &one) {
            Ok(_) => good.push(g),
            Err(e) => {
                // A two-distance chamfer may have its distances the other way round.
                let flippable = match found.item(g) {
                    Some(Item::Blend(b)) => found.blends[b].can_flip(),
                    _ => false,
                };
                let flipped: HashSet<usize> = [g].into();
                if flippable && attempt(&[g], &flipped).is_ok() {
                    flips.insert(g);
                    good.push(g);
                } else {
                    dropped.push((g, e));
                }
            }
        }
    }
    if good.is_empty() {
        return Err(dropped
            .first()
            .map(|(_, e)| e.clone())
            .unwrap_or_else(|| "nothing to recognise".into()));
    }
    // The base may not go with what needs a fill: then without it.
    let (p, added) = match attempt(&good, &flips) {
        Ok(x) => x,
        Err(e) => {
            let Some(k) = good.iter().position(|&i| found.item(i) == Some(Item::Base)) else {
                return Err(e);
            };
            dropped.push((good.remove(k), e));
            attempt(&good, &flips)?
        }
    };
    Ok(Proposal {
        part: p,
        added,
        dropped,
    })
}

fn err(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn build(
    part: &PartDocument,
    found: &Found,
    items: &[usize],
    patterns: bool,
    blends_first: bool,
    fill: bool,
    flips: &HashSet<usize>,
) -> Result<(PartDocument, Vec<String>), String> {
    let mut p = part.clone();
    let mut added = Vec::new();
    let pick = |f: fn(Item) -> Option<usize>| -> Vec<usize> {
        items
            .iter()
            .filter_map(|&i| found.item(i).and_then(f))
            .collect()
    };
    let groups = pick(|x| match x {
        Item::Group(g) => Some(g),
        _ => None,
    });
    let blends = pick(|x| match x {
        Item::Blend(b) => Some(b),
        _ => None,
    });
    let shapes = pick(|x| match x {
        Item::Shape(k) => Some(k),
        _ => None,
    });
    // Fill the holes in and take the blends back to their edges, body by body.
    let mut bodies: Vec<&str> = Vec::new();
    let mut faces: HashMap<&str, Vec<FaceRef>> = HashMap::new();
    for &g in &groups {
        let grp = found.groups.get(g).ok_or("no such group")?;
        for &i in &grp.holes {
            let h = &found.holes[i];
            if !bodies.contains(&h.body.as_str()) {
                bodies.push(&h.body);
            }
            faces
                .entry(&h.body)
                .or_default()
                .extend(h.faces.iter().cloned());
        }
    }
    for &b in &blends {
        let bl = found.blends.get(b).ok_or("no such blend")?;
        if bl.ring.is_some() {
            continue;
        }
        if !bodies.contains(&bl.body.as_str()) {
            bodies.push(&bl.body);
        }
        faces
            .entry(&bl.body)
            .or_default()
            .extend(bl.faces.iter().cloned());
    }
    if !fill {
        for &k in &shapes {
            let sh = found.shapes.get(k).ok_or("no such shape")?;
            if !bodies.contains(&sh.body.as_str()) {
                bodies.push(&sh.body);
            }
            faces
                .entry(&sh.body)
                .or_default()
                .extend(sh.faces.iter().cloned());
        }
    }
    let healed_shapes = !fill && !shapes.is_empty();
    let title = match (groups.is_empty(), blends.is_empty(), healed_shapes) {
        (false, true, false) => "Recognized Holes",
        (true, false, false) => "Recognized Blends",
        (true, true, true) => "Recognized Shapes",
        _ => "Recognized Features",
    };
    let size = size_of(&part.body);
    for b in bodies {
        if faces.get(b).is_none_or(Vec::is_empty) {
            continue;
        }
        let mut op = DeleteFaceOp::new();
        op.heal = true;
        op.faces = faces.remove(b).unwrap_or_default();
        let id = p
            .add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(op)))
            .map_err(err)?;
        if let Some(h) = p.feature_health.get(&id) {
            return Err(format!("the faces cannot be removed: {h}"));
        }
        // The browser says what it is for.
        if let Some(k) = p.features.iter().position(|f| f.id() == id) {
            // Unique among the features: a second body or a second run counts on.
            let taken = |n: &str| p.features.iter().any(|f| f.name() == n);
            let name = (1..)
                .map(|i| match i {
                    1 => title.to_owned(),
                    _ => format!("{title} {i}"),
                })
                .find(|n| !taken(n))
                .unwrap_or_default();
            p.rename_feature(k, &name).map_err(err)?;
        }
        added.push(id);
    }
    // Chamfers of whole circles: their rings put back.
    for &b in &blends {
        if let Some(r) = &found.blends[b].ring {
            let ids = base::ring_fill(&mut p, r, found.blends[b].convex)?;
            if let Some(id) = ids.last() {
                name_feature(&mut p, id, "Recognized Chamfer Fill");
            }
            added.extend(ids);
        }
    }
    // The base made again (stage 4): the import goes, the rest is built on
    // the new feature with the peeled body's names mapped onto it.
    let base = items.iter().any(|&i| found.item(i) == Some(Item::Base));
    let rebuilt;
    let found = if base {
        if fill {
            return Err("the base is made only when the pockets heal".into());
        }
        let (q, f2, ids) = base::rebuild(part, &p, found)?;
        p = q;
        added = ids;
        rebuilt = f2;
        &rebuilt
    } else {
        found
    };
    // Pockets and bosses: taken off the base, then made again, a shape on the
    // floor / top of another after it.
    let mut renames: HashMap<String, String> = HashMap::new();
    let mut todo: Vec<&FoundShape> = shapes.iter().map(|&k| &found.shapes[k]).collect();
    while !todo.is_empty() {
        let k = (0..todo.len())
            .find(|&k| {
                !todo
                    .iter()
                    .any(|o| o.end_face.as_deref() == Some(todo[k].sketch_face.as_str()))
            })
            .unwrap_or(0);
        let s = todo.remove(k);
        let face = renames
            .get(&s.sketch_face)
            .cloned()
            .unwrap_or_else(|| s.sketch_face.clone());
        let face = if fill {
            let id = shapes::remove(&mut p, s, &face, 1e-6)?;
            name_feature(&mut p, &id, "Recognized Shape Removal");
            added.push(id.clone());
            // The fill's cap may have taken the entry face's place.
            if p.body
                .faces()
                .any(|(_, x)| x.name.as_deref() == Some(face.as_str()))
            {
                face
            } else {
                format!("{id}:Start")
            }
        } else {
            face
        };
        let id = shapes::make(&mut p, s, &face, (size * 0.01).max(0.5), 1e-6)?;
        if let Some(e) = &s.end_face {
            renames.insert(e.clone(), format!("{id}:End"));
        }
        added.push(id);
    }
    if blends_first {
        add_blends(&mut p, &part.body, found, &blends, flips, &mut added)?;
        add_holes(&mut p, found, &groups, patterns, &renames, &mut added)?;
    } else {
        add_holes(&mut p, found, &groups, patterns, &renames, &mut added)?;
        add_blends(&mut p, &part.body, found, &blends, flips, &mut added)?;
    }
    Ok((p, added))
}

/// One Fillet / Chamfer per body and size of the blends `blends` (indices
/// into `found.blends`; `flips`: items whose two distances go the other way).
fn add_blends(
    p: &mut PartDocument,
    orig: &BRep,
    found: &Found,
    blends: &[usize],
    flips: &HashSet<usize>,
    added: &mut Vec<String>,
) -> Result<(), String> {
    type Set<'a> = (
        &'a FoundBlend,
        bool,
        Vec<crate::part::blend::EdgeRef>,
        HashSet<&'a str>,
    );
    let mut sets: Vec<Set> = Vec::new();
    for &b in blends {
        let bl = &found.blends[b];
        let flip = flips.contains(&(b + found.groups.len()));
        let own = bl.faces.iter().map(|f| f.face.as_str());
        match sets
            .iter_mut()
            .find(|(x, f, _, _)| x.body == bl.body && x.shape == bl.shape && *f == flip)
        {
            Some((_, _, e, n)) => {
                e.extend(bl.edges.iter().cloned());
                n.extend(own);
            }
            None => sets.push((bl, flip, bl.edges.clone(), own.collect())),
        }
    }
    // The larger first (a pocket's corner rounds before its floor's, which
    // end on them), and a round running along another one after it.
    let size = |s: &Set| match s.0.shape {
        BlendShape::Fillet { radius } => radius,
        BlendShape::Chamfer { d1, d2 } => d1.max(d2),
    };
    sets.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let mut ordered: Vec<Set> = Vec::new();
    while !sets.is_empty() {
        let k = (0..sets.len())
            .find(|&k| {
                !sets.iter().enumerate().any(|(j, o)| {
                    j != k
                        && sets[k]
                            .2
                            .iter()
                            .any(|e| e.faces.iter().any(|f| o.3.contains(f.as_str())))
                })
            })
            .unwrap_or(0);
        ordered.push(sets.remove(k));
    }
    for (bl, flip, mut edges, _) in ordered {
        // Faces made again since (a pocket's walls and floor, a round this
        // one runs along) are found by their place on the original body.
        let present = |n: &str| p.body.faces().any(|(_, x)| x.name.as_deref() == Some(n));
        if edges.iter().any(|e| e.faces.iter().any(|f| !present(f))) {
            let map = base::face_map(orig, &p.body);
            for e in &mut edges {
                for f in &mut e.faces {
                    if !present(f)
                        && let Some(n) = map.get(f.as_str())
                    {
                        *f = n.clone();
                    }
                }
            }
        }
        let mut def = bl.feature(flip);
        def.edges = edges;
        let what = def.command();
        let id = p.add_blend(def).map_err(err)?;
        if let Some(h) = p.feature_health.get(&id) {
            return Err(format!("the {} does not rebuild: {h}", what.to_lowercase()));
        }
        added.push(id);
    }
    Ok(())
}

/// The Holes (and their Patterns / Mirrors) of hole groups `groups`.
fn add_holes(
    p: &mut PartDocument,
    found: &Found,
    groups: &[usize],
    patterns: bool,
    renames: &HashMap<String, String>,
    added: &mut Vec<String>,
) -> Result<(), String> {
    // Faces that go with the holes and blends: no reference may lean on them.
    let gone: HashSet<String> = found
        .holes
        .iter()
        .flat_map(|h| h.faces.iter())
        .chain(found.blends.iter().flat_map(|b| b.faces.iter()))
        .chain(found.shapes.iter().flat_map(|s| s.faces.iter()))
        .map(|f| f.face.clone())
        .collect();
    // Cut them again.
    for &g in groups {
        let grp = &found.groups[g];
        let first = &found.holes[grp.holes[0]];
        let all = || {
            grp.holes
                .iter()
                .map(|&i| found.holes[i].center)
                .collect::<Vec<_>>()
        };
        let one = |k: usize| vec![found.holes[grp.holes[k]].center];
        let is_pattern = |l: &Layout| matches!(l, Layout::Grid { .. } | Layout::Circle { .. });
        let (centres, pattern, mirror) = match (&grp.layout, patterns) {
            (Layout::Grid { first: k, .. } | Layout::Circle { first: k, .. }, true) => {
                (one(*k), Some(&grp.layout), None)
            }
            (
                Layout::Mirror {
                    point,
                    normal,
                    half,
                    inner,
                },
                true,
            ) => match inner.as_ref() {
                Layout::Grid { first: k, .. } | Layout::Circle { first: k, .. } => {
                    (one(half[*k]), Some(inner.as_ref()), Some((point, normal)))
                }
                _ => (
                    half.iter()
                        .map(|&k| found.holes[grp.holes[k]].center)
                        .collect(),
                    None,
                    Some((point, normal)),
                ),
            },
            _ => (all(), None, None),
        };
        let (si, ids) = p
            .create_hole_sketch(
                renames.get(&first.entry.face).unwrap_or(&first.entry.face),
                &centres,
            )
            .map_err(err)?;
        shapes::dimension_sketch(p, si, 1e-6);
        let mut def = HoleFeature::new(first.spec.clone());
        def.sketch = p.sketches[si].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        def.solids = vec![first.body.clone()];
        let hole = p.add_hole(def).map_err(err)?;
        if let Some(h) = p.feature_health.get(&hole) {
            return Err(format!("the hole does not rebuild: {h}"));
        }
        added.push(hole.clone());
        let mut made = vec![hole];
        if let Some(l) = pattern.filter(|l| is_pattern(l)) {
            let ids = add_pattern(p, l, &made[0], &gone)?;
            if let Some(last) = ids.last() {
                made.push(last.clone());
            }
            added.extend(ids);
        }
        if let Some((q, m)) = mirror {
            added.extend(add_mirror(p, q, m, &made, &gone)?);
        }
    }
    Ok(())
}

/// An origin axis along `±d` (through `at` when `through`), else a straight
/// edge of the body along `±d` (a grid's direction needs no place), else a
/// hidden Fixed work axis. The flag: the line runs against `d`.
fn axis_ref(
    p: &mut PartDocument,
    at: &Point3,
    d: &Vector3,
    through: bool,
    gone: &HashSet<String>,
    added: &mut Vec<String>,
) -> Result<(LineRef, bool), String> {
    for k in 0..3 {
        let c = d[k];
        let others = (0..3).filter(|&j| j != k).all(|j| d[j].abs() < 1e-9);
        if others && c.abs() > 0.5 {
            let on = !through || {
                let v = at.coords;
                (v - Vector3::ith(k, 1.0) * v[k]).norm() < 1e-6
            };
            if on {
                return Ok((LineRef::Origin(k), c < 0.0));
            }
        }
    }
    if !through && let Some((line, flip)) = body_edge_along(p, d, gone) {
        return Ok((line, flip));
    }
    let mut w = WorkFeature::new(WorkDef::Axis(WorkAxisDef::Fixed {
        origin: [at.x, at.y, at.z],
        dir: [d.x, d.y, d.z],
    }));
    w.visible = false;
    let id = p.add_work(w).map_err(err)?;
    added.push(id.clone());
    Ok((LineRef::Work(id), false))
}

/// A straight edge of the body along `±d` with a name of its own, between
/// faces that stay (none in `gone`); the longest.
fn body_edge_along(
    p: &PartDocument,
    d: &Vector3,
    gone: &HashSet<String>,
) -> Option<(LineRef, bool)> {
    let body = &p.body;
    let mut count: HashMap<&str, usize> = HashMap::new();
    for (_, e) in body.edges() {
        if let Some(n) = &e.name {
            *count.entry(n.as_str()).or_default() += 1;
        }
    }
    let mut best: Option<(Real, String, bool)> = None;
    for (_, e) in body.edges() {
        let Some(name) = &e.name else { continue };
        if count.get(name.as_str()) != Some(&1) || edge_faces_named(name).any(|f| gone.contains(f))
        {
            continue;
        }
        let line = LineRef::Edge(name.clone());
        let Ok((_, dir)) = line.resolve(body, &p.work) else {
            continue;
        };
        if dir.cross(d).norm() > 1e-9 {
            continue;
        }
        let len = match (body.vertex(e.start), body.vertex(e.end)) {
            (Some(a), Some(b)) => (b.point - a.point).norm(),
            _ => 0.0,
        };
        if best.as_ref().is_none_or(|(l, _, _)| len > *l + 1e-9) {
            best = Some((len, name.clone(), dir.dot(d) < 0.0));
        }
    }
    best.map(|(_, n, f)| (LineRef::Edge(n), f))
}

/// The face names in an edge's name `E[<a>|<b>]`.
fn edge_faces_named(name: &str) -> impl Iterator<Item = &str> {
    name.strip_prefix("E[")
        .and_then(|r| r.split(']').next())
        .into_iter()
        .flat_map(|r| r.split('|'))
}

/// A unit vector square to `m`.
fn perpendicular(m: &Vector3) -> Vector3 {
    let k = (0..3)
        .min_by(|&i, &j| m[i].abs().total_cmp(&m[j].abs()))
        .unwrap_or(0);
    m.cross(&Vector3::ith(k, 1.0)).normalize()
}

fn add_pattern(
    p: &mut PartDocument,
    layout: &Layout,
    hole: &str,
    gone: &HashSet<String>,
) -> Result<Vec<String>, String> {
    let mut added = Vec::new();
    let mut def = match layout {
        Layout::Grid {
            d1,
            n1,
            s1,
            d2,
            n2,
            s2,
            missing,
            ..
        } => {
            let o = Point3::origin();
            let mut first = PatternDirection::new();
            let (l1, f1) = axis_ref(p, &o, d1, false, gone, &mut added)?;
            first.dir = Some(PullRef::Line(l1));
            first.flip = f1;
            first.count = *n1 as u32;
            first.spacing = *s1;
            let second = if *n2 > 1 {
                let (l2, f2) = axis_ref(p, &o, d2, false, gone, &mut added)?;
                let mut s = PatternDirection::new();
                s.dir = Some(PullRef::Line(l2));
                s.flip = f2;
                s.count = *n2 as u32;
                s.spacing = *s2;
                Some(s)
            } else {
                None
            };
            let mut def = PatternFeature::rectangular();
            def.kind = PatternKind::Rectangular { first, second };
            def.suppressed = missing.clone();
            def
        }
        Layout::Circle {
            center,
            axis,
            n,
            angle,
            missing,
            ..
        } => {
            // The axis of a cylinder of the body that stays, else a line.
            let (line, flip) = match coaxial_cylinder(
                &p.body,
                center,
                axis,
                1e-6_f64.max(size_of(&p.body) * 1e-5),
                gone,
            ) {
                Some(face) => {
                    let mut w = WorkFeature::new(WorkDef::Axis(WorkAxisDef::RevolvedFace { face }));
                    w.visible = false;
                    let id = p.add_work(w).map_err(err)?;
                    added.push(id.clone());
                    let flip = p.work.axes.get(&id).is_some_and(|(_, d)| d.dot(axis) < 0.0);
                    (LineRef::Work(id), flip)
                }
                None => axis_ref(p, center, axis, true, gone, &mut added)?,
            };
            let mut def = PatternFeature::circular();
            def.kind = PatternKind::Circular {
                axis: Some(line),
                flip,
                count: *n as u32,
                angle: *angle,
                fitted: true,
                midplane: false,
            };
            def.suppressed = missing.clone();
            def
        }
        Layout::Centres | Layout::Mirror { .. } => return Ok(added),
    };
    def.features = vec![hole.to_owned()];
    let id = p.add_pattern(def).map_err(err)?;
    if let Some(h) = p.feature_health.get(&id) {
        return Err(format!("the pattern does not rebuild: {h}"));
    }
    added.push(id);
    Ok(added)
}

/// A Mirror of `features` across the plane through `q` with normal `m`: an
/// origin plane, else the mid plane of two faces of the body, else a hidden
/// Fixed work plane.
fn add_mirror(
    p: &mut PartDocument,
    q: &Point3,
    m: &Vector3,
    features: &[String],
    gone: &HashSet<String>,
) -> Result<Vec<String>, String> {
    use super::placement::PlaneRef;
    use super::work::WorkPlaneDef;
    let mut added = Vec::new();
    let tol = (size_of(&p.body) * 1e-5).max(1e-5);
    let plane = if let Some(o) = mirror_origin_plane(q, m) {
        PlaneRef::Origin(o)
    } else {
        let def = match mid_faces(&p.body, q, m, tol, gone) {
            Some((a, b)) => WorkPlaneDef::Midplane {
                a: PlaneRef::Face(a),
                b: PlaneRef::Face(b),
            },
            None => {
                let x = perpendicular(m);
                WorkPlaneDef::Fixed {
                    origin: [q.x, q.y, q.z],
                    normal: [m.x, m.y, m.z],
                    x_axis: [x.x, x.y, x.z],
                }
            }
        };
        let mut w = WorkFeature::new(WorkDef::Plane(def));
        w.visible = false;
        let id = p.add_work(w).map_err(err)?;
        added.push(id.clone());
        PlaneRef::Work(id)
    };
    let mut def = PatternFeature::mirror();
    def.kind = PatternKind::Mirror { plane: Some(plane) };
    def.features = features.to_vec();
    let id = p.add_pattern(def).map_err(err)?;
    if let Some(h) = p.feature_health.get(&id) {
        return Err(format!("the mirror does not rebuild: {h}"));
    }
    added.push(id);
    Ok(added)
}

// -------------------------------------------------------------- verify ---

fn triangles(part: &PartDocument) -> Vec<[Point3; 3]> {
    let mut v = Vec::new();
    for (_, f) in part.body.faces() {
        if let Some(m) = &f.mesh {
            v.extend(
                m.triangles
                    .iter()
                    .map(|t| t.map(|i| m.positions[i as usize])),
            );
        }
    }
    v
}

/// The volume inside closed triangles, its tetrahedra taken from the first
/// vertex: from the part origin, a part 100 m away summed terms of ~10¹⁰
/// mm³ to a few thousand and lost the digits that count.
fn volume(tris: &[[Point3; 3]]) -> Real {
    let Some(o) = tris.first().map(|t| t[0]) else {
        return 0.0;
    };
    tris.iter()
        .map(|[p, q, s]| (p - o).dot(&(q - o).cross(&(s - o))) / 6.0)
        .sum()
}

/// Whether `rebuilt` is the body of `original`: the same volume within
/// `1e-4 · V` (or `1e-3 ·` the area, the meshes' sag) and no material only one side has (distances both ways within
/// `1e-4 ·` the part size, at least 0.02 mm: the display meshes' own sag).
pub fn verify(original: &PartDocument, rebuilt: &PartDocument) -> Result<(), String> {
    if !rebuilt.feature_health.is_empty() {
        let (id, h) = rebuilt
            .feature_health
            .iter()
            .next()
            .map(|(a, b)| (a.clone(), b.clone()))
            .unwrap_or_default();
        return Err(format!("{id}: {h}"));
    }
    let (a, b) = (triangles(original), triangles(rebuilt));
    let (va, vb) = (volume(&a), volume(&b));
    // Two display meshes of one curved face lie inside it by different sags:
    // a torus of tube radius 2 lost 0.24 % as imported, 0.32 % rebuilt. The
    // distances below still catch a missing feature.
    let area = |t: &[[Point3; 3]]| {
        t.iter()
            .map(|[p, q, s]| (q - p).cross(&(s - p)).norm() / 2.0)
            .sum::<Real>()
    };
    let sag = 1e-3 * area(&a).min(area(&b));
    if (va - vb).abs() > (1e-4 * va.abs()).max(sag) {
        return Err(format!(
            "the rebuilt body is not the same (volume {vb:.3} instead of {va:.3} mm³)"
        ));
    }
    let size = size_of(&original.body);
    // The display meshes stand up to 0.01 mm off the exact faces.
    let tol = (1e-4 * size).max(0.02);
    let c = crate::kernel::exact::distance::compare(&a, &b, tol, (size / 100.0).max(0.25));
    if c.a_to_b.area <= 0.0 || c.b_to_a.area <= 0.0 {
        return Err("the bodies could not be compared".into());
    }
    let worst = c.a_to_b.max.max(c.b_to_a.max);
    if worst > tol {
        return Err(format!(
            "the rebuilt body is not the same ({} mm apart)",
            super::hole::num(worst, 3)
        ));
    }
    Ok(())
}

/// Renames feature `id` to `title` (numbered when taken).
fn name_feature(p: &mut PartDocument, id: &str, title: &str) {
    if let Some(k) = p.features.iter().position(|f| f.id() == id) {
        let taken = |n: &str| p.features.iter().any(|f| f.name() == n);
        let name = (1..)
            .map(|i| match i {
                1 => title.to_owned(),
                _ => format!("{title} {i}"),
            })
            .find(|n| !taken(n))
            .unwrap_or_default();
        let _ = p.rename_feature(k, &name);
    }
}

#[path = "recognize_blends.rs"]
mod blends;
pub use blends::{BlendRing, BlendShape, FoundBlend};

#[path = "recognize_shapes.rs"]
mod shapes;
pub use shapes::{FoundShape, Seg, ShapeKind};

#[path = "recognize_base.rs"]
mod base;
pub use base::{BaseKind, FoundBase};

#[cfg(test)]
#[path = "recognize_tests.rs"]
mod tests;
