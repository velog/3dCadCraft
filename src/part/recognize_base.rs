//! Recognize Features, stage 4: the base of an imported body
//! (`docs/spec/7.7b-feature-recognition.md`, stage 4).
//!
//! What is left once the holes, blends, pockets and bosses are peeled off
//! (the body after the Delete Face) is read in two ways:
//!
//! - a **prism** along a direction (the origin axes first, then the normals
//!   of its planar faces and the axes of its cylinders): every face either a
//!   wall along it (planes and cylinders parallel to it) or one of two planar
//!   caps square to it at the body's two ends; it becomes a sketch of the
//!   cap's outline and an Extrude: on the origin plane square to an origin
//!   axis (or a work plane offset from it, when the body does not reach that
//!   plane), else on a hidden work plane on the low cap;
//! - a **body of revolution** about an axis (the origin axes, then the axes
//!   of its circular edges): every edge a circle about it (or a seam in a
//!   plane through it) and every face's section a straight line or an arc
//!   between its two rims (read from its display triangles, so a cone or a
//!   torus the kernel gave without its analytic surface is still
//!   recognised); the sections, closed along the axis, become a sketch on an
//!   origin plane through an origin axis, else on a hidden work plane
//!   through a hidden work axis, and a full Revolve.
//!
//! The sketch is dimensioned from the part origin ([`super::shapes::dimension`]).
//! The new base must be the peeled body (the same check as every other
//! item); then the import is deleted, the names of the peeled body's faces
//! are mapped to the new feature's faces by geometry, and the rest of the
//! proposal is built on it with those names.

use super::shapes::{Seg, draw_on, region_at};
use super::*;
use crate::part::placement::{OriginPlane, PlaneRef};
use crate::part::revolve::{AxisRef, RevolveFeature};
use crate::part::work::WorkPlaneDef;
use crate::part::{ExtentDirection, ExtrudeFeature, SketchPlacement};

/// Where a meridian's `(r, z)` lies in space.
type ToWorld = Box<dyn Fn(Real, Real) -> Point3>;

/// What the base becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseKind {
    /// A sketch + Extrude along a direction.
    Extrude,
    /// A sketch + Revolve about an axis.
    Revolve,
}

/// A line: the point of it nearest the part origin and a unit direction
/// (its first non-zero component positive).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line3 {
    /// The point nearest the origin.
    pub o: Point3,
    /// Unit direction.
    pub a: Vector3,
}

impl Line3 {
    fn new(p: Point3, d: Vector3) -> Option<Self> {
        let mut a = d.try_normalize(1e-12)?;
        if let Some(k) = (0..3).find(|&k| a[k].abs() > 1e-9)
            && a[k] < 0.0
        {
            a = -a;
        }
        let o = p - a * p.coords.dot(&a);
        Some(Self { o, a })
    }

    /// The origin axis it is along (0 = X, 1 = Y, 2 = Z), if any.
    pub fn origin_axis(&self) -> Option<usize> {
        (0..3).find(|&k| self.a[k] > 1.0 - 1e-9)
    }

    /// An origin axis itself (through the origin).
    pub fn is_origin_axis(&self, tol: Real) -> Option<usize> {
        self.origin_axis().filter(|_| self.o.coords.norm() < tol)
    }

    fn same(&self, other: &Line3, tol: Real) -> bool {
        self.a.cross(&other.a).norm() < 1e-9 && (self.o - other.o).norm() < tol
    }

    /// `(r, z)` of `p` about the line.
    fn rz(&self, p: &Point3) -> (Real, Real) {
        let v = p - self.o;
        let z = v.dot(&self.a);
        ((v - self.a * z).norm(), z)
    }
}

/// The base of the part's one imported body.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundBase {
    /// The body (persistent name).
    pub body: String,
    /// The Import feature it replaces.
    pub import: String,
    /// Its faces no other item takes (lit in the view).
    pub faces: Vec<FaceRef>,
    /// How it is read on the original body (the proposal reads it again on
    /// the peeled body).
    pub kind: BaseKind,
    /// The direction of the prism / the axis of revolution.
    pub axis: Line3,
    /// Its text: `Base: Extrude 80 × 60 along Z, 20 long`.
    pub label: String,
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

fn axis_name(l: &Line3, tol: Real) -> String {
    match l.is_origin_axis(tol) {
        Some(k) => AXES[k].to_owned(),
        None => "its own axis".to_owned(),
    }
}

/// The directions a prism may run along: the origin axes, then the normals
/// of planar faces and the axes of cylinders among `faces`.
fn directions(ctx: &Ctx, faces: &[FaceId]) -> Vec<Line3> {
    let mut v: Vec<Line3> = [2, 1, 0]
        .iter()
        .filter_map(|&k| Line3::new(Point3::origin(), Vector3::ith(k, 1.0)))
        .collect();
    for &f in faces {
        let d = match surface_of(ctx.body, f) {
            Some(Surface::Cylinder(c)) => Some(c.axis.into_inner()),
            _ => ctx.flat(f).map(|pl| pl.normal.into_inner()),
        };
        if let Some(l) = d.and_then(|d| Line3::new(Point3::origin(), d))
            && !v.iter().any(|x| x.a.cross(&l.a).norm() < 1e-9)
        {
            v.push(l);
        }
    }
    v
}

/// The axes a turned body may have: the origin axes, then the axes of the
/// circular edges of `faces`.
fn axes_of(ctx: &Ctx, faces: &[FaceId]) -> Vec<Line3> {
    let tol = (ctx.tol * 10.0).max(1e-4);
    let mut v: Vec<Line3> = [2, 1, 0]
        .iter()
        .filter_map(|&k| Line3::new(Point3::origin(), Vector3::ith(k, 1.0)))
        .collect();
    for &f in faces {
        for e in face_edges(ctx.body, f) {
            let Some(Curve::Circle(c)) = ctx.body.edge(e).and_then(|x| ctx.body.curve(x.curve))
            else {
                continue;
            };
            if let Some(l) = Line3::new(c.center, c.normal.into_inner())
                && !v.iter().any(|x| x.same(&l, tol))
            {
                v.push(l);
            }
        }
    }
    v
}

/// Finds the base of a part made of one Import of one solid, from its faces
/// no item in `found` takes; else a reason in `found.left`.
pub(super) fn find_base(part: &PartDocument, ctx: &Ctx, found: &mut Found) {
    let imports = import_ids(part);
    let [import] = imports.as_slice() else {
        return;
    };
    if part.features.len() != 1 {
        return;
    }
    let solids: Vec<SolidId> = {
        let mut v: Vec<SolidId> = ctx.solid_of.values().copied().collect();
        v.sort();
        v.dedup();
        v
    };
    let [sid] = solids.as_slice() else {
        return;
    };
    let Some(body) = ctx.body.solid(*sid).and_then(|s| s.name.clone()) else {
        return;
    };
    let taken: HashSet<&str> = found
        .holes
        .iter()
        .flat_map(|h| h.faces.iter())
        .chain(found.blends.iter().flat_map(|b| b.faces.iter()))
        .chain(found.shapes.iter().flat_map(|s| s.faces.iter()))
        .map(|f| f.face.as_str())
        .collect();
    let faces: Vec<FaceId> = ctx
        .solid_of
        .keys()
        .copied()
        .filter(|&f| {
            ctx.body
                .face(f)
                .and_then(|x| x.name.as_deref())
                .is_none_or(|n| !taken.contains(n))
        })
        .collect();
    let refs: Vec<FaceRef> = faces
        .iter()
        .filter_map(|&f| face_ref(ctx.body, f))
        .collect();
    let tol = ctx.tol * 10.0;
    for l in directions(ctx, &faces) {
        if let Ok((cap, h0, h1)) = prism_faces(ctx, &faces, &l.a) {
            let u = super::perpendicular(&l.a);
            let w = l.a.cross(&u);
            let (a, b) = (spread(ctx.body, &faces, &u), spread(ctx.body, &faces, &w));
            let size = match disc(ctx.body, cap, tol) {
                Some(r) => format!("Ø{}", num(2.0 * r)),
                None => format!("{} × {}", num(a.max(b)), num(a.min(b))),
            };
            found.base = Some(FoundBase {
                body,
                import: import.clone(),
                faces: refs,
                kind: BaseKind::Extrude,
                label: format!(
                    "Base: Extrude {size} along {}, {} long",
                    axis_name(&l, tol),
                    num(h1 - h0)
                ),
                axis: l,
            });
            return;
        }
    }
    for l in axes_of(ctx, &faces) {
        if turned_faces(ctx, &faces, &l) {
            let mut refs = refs;
            release_turned(ctx, &l, found, &mut refs);
            let pts: Vec<(Real, Real)> = faces
                .iter()
                .filter_map(|&f| ctx.body.face(f)?.mesh.as_ref())
                .flat_map(|m| m.positions.iter())
                .map(|p| l.rz(p))
                .collect();
            let r = pts.iter().map(|x| x.0).fold(0.0, Real::max);
            let (z0, z1) = min_max(&pts.iter().map(|x| x.1).collect::<Vec<_>>());
            found.base = Some(FoundBase {
                body,
                import: import.clone(),
                faces: refs,
                kind: BaseKind::Revolve,
                label: format!(
                    "Base: Revolve Ø{} × {} about {}",
                    num(2.0 * r),
                    num(z1 - z0),
                    axis_name(&l, tol)
                ),
                axis: l,
            });
            return;
        }
    }
    found.left.push(LeftAlone {
        faces: refs,
        at: middle(ctx.body, &faces),
        reason: "the base is neither a prism nor a body of revolution (not recognised yet)".into(),
    });
}

/// Rounds and chamfers turned about the base's axis go into its section
/// (the kernel's Delete Face cannot take a cone off a turned body), and so
/// do shapes that border them (read only once they were taken off).
fn release_turned(ctx: &Ctx, l: &Line3, found: &mut Found, refs: &mut Vec<FaceRef>) {
    let by_name: HashMap<&str, FaceId> = ctx
        .solid_of
        .keys()
        .filter_map(|&f| Some((ctx.body.face(f)?.name.as_deref()?, f)))
        .collect();
    let ids = |faces: &[FaceRef]| -> Vec<FaceId> {
        faces
            .iter()
            .filter_map(|r| by_name.get(r.face.as_str()).copied())
            .collect()
    };
    let mut freed: Vec<FaceId> = Vec::new();
    let blends = std::mem::take(&mut found.blends);
    for b in blends {
        let f = ids(&b.faces);
        if f.len() == b.faces.len() && turned_faces(ctx, &f, l) {
            refs.extend(b.faces.iter().cloned());
            freed.extend(f);
        } else {
            found.blends.push(b);
        }
    }
    if freed.is_empty() {
        return;
    }
    let shapes = std::mem::take(&mut found.shapes);
    for s in shapes {
        let f = ids(&s.faces);
        let borders = f
            .iter()
            .any(|&g| ctx.neighbours(g).iter().any(|h| freed.contains(h)));
        if borders && turned_faces(ctx, &f, l) {
            refs.extend(s.faces.iter().cloned());
        } else {
            found.shapes.push(s);
        }
    }
}

/// The middle of the faces' display triangles' box.
fn middle(body: &BRep, faces: &[FaceId]) -> Point3 {
    let mut lo = Vector3::repeat(Real::INFINITY);
    let mut hi = Vector3::repeat(Real::NEG_INFINITY);
    for m in faces.iter().filter_map(|&f| body.face(f)?.mesh.as_ref()) {
        for p in &m.positions {
            lo = lo.inf(&p.coords);
            hi = hi.sup(&p.coords);
        }
    }
    Point3::from((lo + hi) / 2.0)
}

/// The extent of the faces' display triangles along `d`.
fn spread(body: &BRep, faces: &[FaceId], d: &Vector3) -> Real {
    let h: Vec<Real> = faces
        .iter()
        .filter_map(|&f| body.face(f)?.mesh.as_ref())
        .flat_map(|m| m.positions.iter())
        .map(|p| p.coords.dot(d))
        .collect();
    let (a, b) = min_max(&h);
    b - a
}

/// The caps of a prism along unit `n` made of `faces`: the planar face at
/// the low end and the heights of the two ends along `n`.
fn prism_faces(ctx: &Ctx, faces: &[FaceId], n: &Vector3) -> Result<(FaceId, Real, Real), String> {
    let h: Vec<Real> = faces
        .iter()
        .filter_map(|&f| ctx.body.face(f)?.mesh.as_ref())
        .flat_map(|m| m.positions.iter())
        .map(|p| p.coords.dot(n))
        .collect();
    if h.is_empty() {
        return Err("it has no triangles".into());
    }
    let (h0, h1) = min_max(&h);
    let t = ctx.tol * 10.0;
    let mut low = Vec::new();
    let mut high = Vec::new();
    for &f in faces {
        if ctx.along(f, n) {
            continue;
        }
        let pl = ctx
            .flat(f)
            .filter(|pl| pl.normal.dot(n).abs() > 1.0 - 1e-9)
            .ok_or("a face is neither a wall nor an end")?;
        let hh = pl.origin.coords.dot(n);
        if (hh - h0).abs() < t && pl.normal.dot(n) < 0.0 {
            low.push(f);
        } else if (hh - h1).abs() < t && pl.normal.dot(n) > 0.0 {
            high.push(f);
        } else {
            return Err("an end lies between the body's ends".into());
        }
    }
    match (low.as_slice(), high.as_slice()) {
        ([a], [_]) => Ok((*a, h0, h1)),
        _ => Err("its ends are not one face each".into()),
    }
}

/// Whether every one of `faces` is turned about `l`: its triangles'
/// `(r, z)` on one line or one circle.
fn turned_faces(ctx: &Ctx, faces: &[FaceId], l: &Line3) -> bool {
    let tol = (ctx.tol * 10.0).max(1e-4);
    faces.iter().all(|&f| {
        let pts = section_points(ctx.body, f, l);
        !pts.is_empty()
            && meridional(ctx.body, f, l, tol)
            && section_curve(&pts, None, tol).is_some()
    })
}

/// Whether face `f`'s normals lie in the planes through `l` (true of every
/// surface of revolution about it): a flat face's three corners lie on a
/// circle in `(r, z)` too, and a tetrahedron passed for a body turned about
/// an axis through its corner.
fn meridional(body: &BRep, f: FaceId, l: &Line3, tol: Real) -> bool {
    let Some(m) = body.face(f).and_then(|x| x.mesh.as_ref()) else {
        return false;
    };
    // Off-meridian part of a normal at `p` (0 on a surface of revolution).
    let skew = |p: &Point3, n: &Vector3| {
        let v = p - l.o;
        let rad = v - l.a * v.dot(&l.a);
        if rad.norm() < tol * 10.0 {
            return 0.0;
        }
        n.dot(&l.a.cross(&rad).normalize()).abs()
    };
    if m.normals.len() == m.positions.len() {
        m.positions
            .iter()
            .zip(&m.normals)
            .all(|(p, n)| skew(p, n) < 1e-2)
    } else {
        // Facet normals lean off a meridian by up to a sixth of the facet's
        // angle.
        m.triangles.iter().all(|t| {
            let [a, b, c] = t.map(|i| m.positions[i as usize]);
            let Some(n) = (b - a).cross(&(c - a)).try_normalize(1e-15) else {
                return true;
            };
            skew(&Point3::from((a.coords + b.coords + c.coords) / 3.0), &n) < 0.15
        })
    }
}

fn section_points(body: &BRep, f: FaceId, l: &Line3) -> Vec<(Real, Real)> {
    body.face(f)
        .and_then(|x| x.mesh.as_ref())
        .map(|m| m.positions.iter().map(|p| l.rz(p)).collect())
        .unwrap_or_default()
}

/// A meridian piece in `(r, z)`: from `a` to `b`, through `m` when it is an
/// arc about `c`.
#[derive(Clone, Copy, Debug)]
struct Piece2 {
    a: (Real, Real),
    b: (Real, Real),
    arc: Option<((Real, Real), (Real, Real))>,
    /// A whole circle about the arc's centre (a whole torus: `a` = `b`).
    whole: bool,
}

/// The radius of face `f` when its outline is one circle (pieces of one
/// circle), else `None`.
fn disc(body: &BRep, f: FaceId, tol: Real) -> Option<Real> {
    let mut first: Option<(Point3, Real)> = None;
    for e in face_edges(body, f) {
        let edge = body.edge(e)?;
        let Curve::Circle(c) = body.curve(edge.curve)? else {
            return None;
        };
        match first {
            None => first = Some((c.center, c.radius)),
            Some((o, r)) if (o - c.center).norm() < tol && (r - c.radius).abs() < tol => {}
            Some(_) => return None,
        }
    }
    first.map(|(_, r)| r)
}

fn d2(a: (Real, Real), b: (Real, Real)) -> Real {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// The line or circle all of `pts` lie on (within `tol`), between `ends`
/// when given (else between the two points farthest apart): `None` = a line,
/// `Some((centre, mid))` = an arc; outer `None` = neither.
#[allow(clippy::type_complexity)]
fn section_curve(
    pts: &[(Real, Real)],
    ends: Option<((Real, Real), (Real, Real))>,
    tol: Real,
) -> Option<Option<((Real, Real), (Real, Real))>> {
    let (a, b) = match ends {
        Some(e) => e,
        None => {
            let a = *pts.first()?;
            let b = *pts
                .iter()
                .max_by(|p, q| d2(a, **p).total_cmp(&d2(a, **q)))?;
            let a2 = *pts
                .iter()
                .max_by(|p, q| d2(b, **p).total_cmp(&d2(b, **q)))?;
            (a2, b)
        }
    };
    let ab = d2(a, b);
    if ab < tol {
        return None;
    }
    let off = |p: &(Real, Real)| ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)) / ab;
    let m = *pts
        .iter()
        .max_by(|p, q| off(p).abs().total_cmp(&off(q).abs()))?;
    if off(&m).abs() < tol {
        return Some(None);
    }
    // The circle through a, b and m.
    let (ax, ay, bx, by, cx, cy) = (a.0, a.1, b.0, b.1, m.0, m.1);
    let d = 2.0 * (ax * (by - cy) + bx * (cy - ay) + cx * (ay - by));
    if d.abs() < 1e-12 {
        return None;
    }
    let sq = |x: Real, y: Real| x * x + y * y;
    let ux = (sq(ax, ay) * (by - cy) + sq(bx, by) * (cy - ay) + sq(cx, cy) * (ay - by)) / d;
    let uy = (sq(ax, ay) * (cx - bx) + sq(bx, by) * (ax - cx) + sq(cx, cy) * (bx - ax)) / d;
    let r = d2((ux, uy), a);
    pts.iter()
        .all(|p| (d2((ux, uy), *p) - r).abs() < tol)
        .then_some(Some(((ux, uy), m)))
}

/// Whether `pts` go all round centre `c` (no gap of a quarter turn): the
/// section of a whole torus face, not of a patch of one.
fn whole_turn(pts: &[(Real, Real)], c: (Real, Real)) -> bool {
    let mut a: Vec<Real> = pts.iter().map(|p| (p.1 - c.1).atan2(p.0 - c.0)).collect();
    if a.len() < 4 {
        return false;
    }
    a.sort_by(Real::total_cmp);
    let wrap = a[0] + std::f64::consts::TAU - a[a.len() - 1];
    a.windows(2)
        .map(|w| w[1] - w[0])
        .chain(std::iter::once(wrap))
        .all(|g| g < std::f64::consts::FRAC_PI_2)
}

/// The meridian of a body turned about `l`: one closed loop (or more) of
/// pieces in `(r, z)`, closed along the axis.
fn meridian(ctx: &Ctx, l: &Line3) -> Result<Vec<Vec<Piece2>>, String> {
    let body = ctx.body;
    let a = l.a;
    let tol = (ctx.tol * 10.0).max(1e-4);
    let mut pieces: Vec<Piece2> = Vec::new();
    for &f in ctx.solid_of.keys() {
        let mut rims: Vec<(Real, Real)> = Vec::new();
        for e in face_edges(body, f) {
            let edge = body.edge(e).ok_or("an edge is missing")?;
            match body.curve(edge.curve).ok_or("a curve is missing")? {
                Curve::Circle(c) => {
                    let (off, z) = l.rz(&c.center);
                    if c.normal.dot(&a).abs() < 1e-6 && (c.center - l.o).dot(&c.normal).abs() < tol
                    {
                        // A seam of a sphere or torus: in a plane through the axis.
                        continue;
                    }
                    if c.normal.cross(&a).norm() > 1e-6 || off > tol {
                        return Err("an edge is not round about the axis".into());
                    }
                    let q = (c.radius, z);
                    if !rims.iter().any(|x| d2(*x, q) < tol) {
                        rims.push(q);
                    }
                }
                Curve::Line(_) => {
                    // A seam: in a plane through the axis.
                    let (Some(p), Some(q)) = (body.vertex(edge.start), body.vertex(edge.end))
                    else {
                        continue;
                    };
                    let nrm = (p.point - l.o).cross(&(q.point - p.point));
                    if nrm.norm() > tol && nrm.normalize().dot(&a).abs() > 1e-6 {
                        return Err("an edge is not round about the axis".into());
                    }
                }
                Curve::BSpline(c) => {
                    // A free-form edge (a NURBS torus' or sphere's): a rim when
                    // every point of it has one (r, z), a seam when it lies in
                    // one plane through the axis.
                    let samples: Vec<Point3> = (0..=16)
                        .map(|i| {
                            let t = edge.range.min
                                + (edge.range.max - edge.range.min) * i as Real / 16.0;
                            c.point_at(t)
                        })
                        .collect();
                    let rz: Vec<(Real, Real)> = samples.iter().map(|p| l.rz(p)).collect();
                    if rz.iter().all(|q| d2(*q, rz[0]) < tol) {
                        let q = rz[0];
                        if q.0 >= tol && !rims.iter().any(|x| d2(*x, q) < tol) {
                            rims.push(q);
                        }
                        continue;
                    }
                    let side = |p: &Point3| {
                        let v = p - l.o;
                        let r = v - a * v.dot(&a);
                        r.try_normalize(1e-12)
                    };
                    let dirs: Vec<Vector3> = samples
                        .iter()
                        .filter(|p| l.rz(p).0 > tol)
                        .filter_map(side)
                        .collect();
                    let flat = dirs
                        .first()
                        .is_some_and(|d0| dirs.iter().all(|d| d.dot(d0) > 1.0 - 1e-6));
                    if !flat {
                        return Err("an edge is not round about the axis".into());
                    }
                }
            }
        }
        if !meridional(body, f, l, tol) {
            return Err("a face is not turned about the axis".into());
        }
        let pts = section_points(body, f, l);
        // A whole circle in the section (a whole torus, or a face of one
        // however its edges cut it: bounded by seams, by one rim, or the
        // rest round a patch), whatever its rims.
        if let Some(Some((c, m))) = section_curve(&pts, None, tol)
            && whole_turn(&pts, c)
        {
            let r = d2(c, m);
            if c.0 - r < tol {
                return Err("a face closes in a way not recognised yet".into());
            }
            let piece = Piece2 {
                a: (c.0 + r, c.1),
                b: (c.0 + r, c.1),
                arc: Some((c, (c.0 - r, c.1))),
                whole: true,
            };
            let same = |x: &Piece2| {
                x.whole
                    && x.arc
                        .is_some_and(|(xc, _)| d2(xc, c) < tol && d2(x.a, piece.a) < tol)
            };
            if !pieces.iter().any(same) {
                pieces.push(piece);
            }
            continue;
        }
        let ends = match rims.as_slice() {
            [p, q] => (*p, *q),
            [p] => {
                // Closed at the axis: a disc, or a tip / pole.
                let q = pts
                    .iter()
                    .min_by(|x, y| x.0.total_cmp(&y.0))
                    .copied()
                    .ok_or("a face has no triangles")?;
                if q.0 > tol * 10.0 {
                    return Err("a face closes in a way not recognised yet".into());
                }
                (*p, (0.0, q.1))
            }
            _ => return Err("a face has not two rims".into()),
        };
        let arc = section_curve(&pts, Some(ends), tol)
            .ok_or("a face is neither straight nor round in section (not recognised yet)")?;
        let piece = Piece2 {
            a: ends.0,
            b: ends.1,
            arc,
            whole: false,
        };
        // The same piece again (a face the kernel cut in sectors): the same
        // ends and the same curve between them; a half torus on its flat
        // ring has an arc and a line between the same two points.
        let side = |p: &Piece2, q: (Real, Real)| {
            let (a, b) = (p.a, p.b);
            ((b.0 - a.0) * (q.1 - a.1) - (b.1 - a.1) * (q.0 - a.0)).signum()
        };
        let same = |x: &Piece2| {
            let ends = (d2(x.a, piece.a) < tol && d2(x.b, piece.b) < tol)
                || (d2(x.a, piece.b) < tol && d2(x.b, piece.a) < tol);
            ends && match (x.arc, piece.arc) {
                (None, None) => true,
                (Some((xc, xm)), Some((pc, pm))) => d2(xc, pc) < tol && side(x, xm) == side(x, pm),
                _ => false,
            }
        };
        if !pieces.iter().any(same) {
            pieces.push(piece);
        }
    }
    // Pieces of a whole circle (a patch of a torus) are in it.
    let wholes: Vec<((Real, Real), Real)> = pieces
        .iter()
        .filter(|p| p.whole)
        .filter_map(|p| p.arc.map(|(c, _)| (c, d2(c, p.a))))
        .collect();
    pieces.retain(|p| {
        p.whole
            || !p.arc.is_some_and(|(c, _)| {
                let r = d2(c, p.a);
                wholes
                    .iter()
                    .any(|(wc, wr)| d2(*wc, c) < tol && (wr - r).abs() < tol)
            })
    });
    // Close along the axis.
    let mut on_axis: Vec<Real> = Vec::new();
    for p in &pieces {
        for q in [p.a, p.b] {
            if q.0 < tol && !on_axis.iter().any(|z| (z - q.1).abs() < tol) {
                on_axis.push(q.1);
            }
        }
    }
    on_axis.sort_by(Real::total_cmp);
    if !on_axis.len().is_multiple_of(2) {
        return Err("its section does not close along the axis".into());
    }
    for z in on_axis.chunks(2) {
        pieces.push(Piece2 {
            a: (0.0, z[0]),
            b: (0.0, z[1]),
            arc: None,
            whole: false,
        });
    }
    // Chains (a whole circle is a loop of its own).
    let (wholes, mut rest): (Vec<Piece2>, Vec<Piece2>) = pieces.into_iter().partition(|p| p.whole);
    let mut loops: Vec<Vec<Piece2>> = wholes.into_iter().map(|p| vec![p]).collect();
    while let Some(first) = rest.pop() {
        let mut chain = vec![first];
        let start = first.a;
        let mut end = first.b;
        while d2(end, start) > tol {
            let k = rest
                .iter()
                .position(|p| d2(p.a, end) < tol || d2(p.b, end) < tol)
                .ok_or("its section does not close")?;
            let mut p = rest.remove(k);
            if d2(p.a, end) >= tol {
                std::mem::swap(&mut p.a, &mut p.b);
            }
            end = p.b;
            chain.push(p);
        }
        loops.push(chain);
    }
    Ok(loops)
}

/// The origin plane square to axis `k` (its normal's sign along the axis).
fn square_plane(k: usize) -> (OriginPlane, Real) {
    match k {
        0 => (OriginPlane::YZ, 1.0),
        1 => (OriginPlane::XZ, -1.0),
        _ => (OriginPlane::XY, 1.0),
    }
}

/// The origin plane through axis `k` the meridian is drawn on, and where
/// `(r, z)` goes in it.
fn meridian_plane(k: usize) -> (OriginPlane, fn(Real, Real) -> Point3) {
    match k {
        0 => (OriginPlane::XY, |r, z| Point3::new(z, r, 0.0)),
        1 => (OriginPlane::XY, |r, z| Point3::new(r, z, 0.0)),
        _ => (OriginPlane::XZ, |r, z| Point3::new(r, 0.0, z)),
    }
}

/// The base of `peeled` (the body after the Delete Face) as a new part:
/// `part` without its Import, with a sketch + Extrude / Revolve. Returns it
/// and the ids added.
fn make_base(
    part: &PartDocument,
    peeled: &PartDocument,
    base: &FoundBase,
) -> Result<(PartDocument, Vec<String>), String> {
    let ctx = Ctx::new(&peeled.body);
    let faces: Vec<FaceId> = ctx.solid_of.keys().copied().collect();
    let tol = 1e-6_f64.max(ctx.tol * 0.1);
    let mut q = part.clone();
    let k = q
        .features
        .iter()
        .position(|f| f.id() == base.import)
        .ok_or("the import is gone")?;
    q.delete_features(k, crate::part::history::DeleteOptions::default())
        .map_err(err)?;
    let mut added = Vec::new();
    // Read again: the items left in the body may change what it is.
    let t = ctx.tol * 10.0;
    let prism = std::iter::once(base.axis)
        .chain(directions(&ctx, &faces))
        .find_map(|l| prism_faces(&ctx, &faces, &l.a).ok().map(|x| (l, x)));
    let turned = || {
        std::iter::once(base.axis)
            .chain(axes_of(&ctx, &faces))
            .find_map(|l| meridian(&ctx, &l).ok().map(|m| (l, m)))
    };
    let hidden = |q: &mut PartDocument, def: WorkDef, added: &mut Vec<String>| {
        let mut w = WorkFeature::new(def);
        w.visible = false;
        let id = q.add_work(w).map_err(err)?;
        added.push(id.clone());
        Ok::<String, String>(id)
    };
    if let Some((l, (cap, h0, h1))) = prism {
        let face = peeled.body.face(cap).ok_or("its end is missing")?;
        let mut loops = Vec::new();
        for lp in std::iter::once(&face.outer).chain(face.inner.iter()) {
            loops.push(ctx.segments(cap, lp, &[])?);
        }
        let on = |plane| SketchPlacement::on_origin_plane(plane);
        let (placement, direction, distance, distance_b) = match l.origin_axis() {
            Some(k) => {
                let (plane, sign) = square_plane(k);
                // Heights along the plane's normal.
                let (lo, hi) = if sign > 0.0 { (h0, h1) } else { (-h1, -h0) };
                if lo.abs() < t {
                    (on(plane), ExtentDirection::Default, hi, 0.0)
                } else if hi.abs() < t {
                    (on(plane), ExtentDirection::Flipped, -lo, 0.0)
                } else if lo < 0.0 && hi > 0.0 {
                    if (hi + lo).abs() < t {
                        (on(plane), ExtentDirection::Symmetric, hi - lo, 0.0)
                    } else {
                        (on(plane), ExtentDirection::Asymmetric, hi, -lo)
                    }
                } else {
                    let id = hidden(
                        &mut q,
                        WorkDef::Plane(WorkPlaneDef::Offset {
                            base: PlaneRef::Origin(plane),
                            distance: lo,
                        }),
                        &mut added,
                    )?;
                    let pl = SketchPlacement {
                        plane: PlaneRef::Work(id),
                        ..Default::default()
                    };
                    (pl, ExtentDirection::Default, hi - lo, 0.0)
                }
            }
            None => {
                // A plane of its own on the low end.
                let o = Point3::origin() + l.a * h0;
                let x = super::perpendicular(&l.a);
                let id = hidden(
                    &mut q,
                    WorkDef::Plane(WorkPlaneDef::Fixed {
                        origin: [o.x, o.y, o.z],
                        normal: [l.a.x, l.a.y, l.a.z],
                        x_axis: [x.x, x.y, x.z],
                    }),
                    &mut added,
                )?;
                let pl = SketchPlacement {
                    plane: PlaneRef::Work(id),
                    ..Default::default()
                };
                (pl, ExtentDirection::Default, h1 - h0, 0.0)
            }
        };
        let i = draw_on(&mut q, placement, &loops, None, tol)?;
        let seed = interior(&peeled.body, cap).ok_or("its end has no triangles")?;
        let prof = region_at(&q, i, &seed).ok_or("its outline makes no region")?;
        let mut e = ExtrudeFeature::new(vec![prof], distance);
        e.direction = direction;
        e.distance_b = distance_b;
        let id = q.add_extrude(i, e).map_err(err)?;
        added.push(id);
    } else {
        let (l, loops2) = turned()
            .ok_or("the base is neither a prism nor a body of revolution (not recognised yet)")?;
        let u = super::perpendicular(&l.a);
        let (placement, axis, at): (SketchPlacement, AxisRef, ToWorld) = match l.is_origin_axis(t) {
            Some(k) => {
                let (plane, at) = meridian_plane(k);
                (
                    SketchPlacement::on_origin_plane(plane),
                    AxisRef::Origin(k),
                    Box::new(at),
                )
            }
            None => {
                let (o, a) = (l.o, l.a);
                let ax = hidden(
                    &mut q,
                    WorkDef::Axis(WorkAxisDef::Fixed {
                        origin: [o.x, o.y, o.z],
                        dir: [a.x, a.y, a.z],
                    }),
                    &mut added,
                )?;
                let n = u.cross(&a);
                let pl = hidden(
                    &mut q,
                    WorkDef::Plane(WorkPlaneDef::Fixed {
                        origin: [o.x, o.y, o.z],
                        normal: [n.x, n.y, n.z],
                        x_axis: [u.x, u.y, u.z],
                    }),
                    &mut added,
                )?;
                (
                    SketchPlacement {
                        plane: PlaneRef::Work(pl),
                        ..Default::default()
                    },
                    AxisRef::Work(ax),
                    Box::new(move |r, z| o + u * r + a * z),
                )
            }
        };
        let loops: Vec<Vec<Seg>> = loops2
            .iter()
            .map(|lp| {
                lp.iter()
                    .map(|p| match p.arc {
                        Some((c, _)) if p.whole => Seg::Circle {
                            c: at(c.0, c.1),
                            r: d2(c, p.a),
                        },
                        None => Seg::Line {
                            a: at(p.a.0, p.a.1),
                            b: at(p.b.0, p.b.1),
                            open: None,
                        },
                        Some((c, m)) => Seg::Arc {
                            c: at(c.0, c.1),
                            a: at(p.a.0, p.a.1),
                            b: at(p.b.0, p.b.1),
                            m: at(m.0, m.1),
                        },
                    })
                    .collect()
            })
            .collect();
        let i = draw_on(&mut q, placement, &loops, None, tol)?;
        // No seed: the largest region (the section with its voids).
        let far = Point3::new(1e12, 1e12, 1e12);
        let prof = region_at(&q, i, &far).ok_or("its section makes no region")?;
        let def = RevolveFeature::new(vec![prof], axis);
        let id = q.add_revolve(i, def).map_err(err)?;
        added.push(id);
    }
    if let Some(h) = added.last().and_then(|id| q.feature_health.get(id)) {
        return Err(format!("the base does not rebuild: {h}"));
    }
    verify(peeled, &q).map_err(|e| format!("the base is not the body: {e}"))?;
    Ok((q, added))
}

/// The ring of a chamfered circle put back (`convex`: Join, else Cut): its
/// triangle sketched on a hidden work plane through the axis and revolved a
/// whole turn about a hidden work axis. Returns the ids added.
pub(super) fn ring_fill(
    q: &mut PartDocument,
    ring: &super::BlendRing,
    convex: bool,
) -> Result<Vec<String>, String> {
    let mut added = Vec::new();
    let (o, a) = (ring.o, ring.k);
    let u = super::perpendicular(&a);
    let n = u.cross(&a);
    let mut hidden = |q: &mut PartDocument, def: WorkDef| -> Result<String, String> {
        let mut w = WorkFeature::new(def);
        w.visible = false;
        let id = q.add_work(w).map_err(err)?;
        added.push(id.clone());
        Ok(id)
    };
    let ax = hidden(
        q,
        WorkDef::Axis(WorkAxisDef::Fixed {
            origin: [o.x, o.y, o.z],
            dir: [a.x, a.y, a.z],
        }),
    )?;
    let pl = hidden(
        q,
        WorkDef::Plane(WorkPlaneDef::Fixed {
            origin: [o.x, o.y, o.z],
            normal: [n.x, n.y, n.z],
            x_axis: [u.x, u.y, u.z],
        }),
    )?;
    let at = |(r, z): (Real, Real)| o + u * r + a * z;
    let pts = ring.tri.map(at);
    let tri: Vec<Seg> = (0..3)
        .map(|i| Seg::Line {
            a: pts[i],
            b: pts[(i + 1) % 3],
            open: None,
        })
        .collect();
    let placement = SketchPlacement {
        plane: PlaneRef::Work(pl),
        ..Default::default()
    };
    let i = draw_on(q, placement, &[tri], None, 1e-6)?;
    let seed = Point3::from((pts[0].coords + pts[1].coords + pts[2].coords) / 3.0);
    let prof = region_at(q, i, &seed).ok_or("its ring makes no region")?;
    let mut def = RevolveFeature::new(vec![prof], AxisRef::Work(ax));
    def.operation = if convex {
        crate::part::Operation::Join
    } else {
        crate::part::Operation::Cut
    };
    let id = q.add_revolve(i, def).map_err(err)?;
    if let Some(h) = q.feature_health.get(&id) {
        return Err(format!("the chamfer's ring does not rebuild: {h}"));
    }
    added.push(id);
    Ok(added)
}

/// The middle of face `f`'s largest display triangle.
fn interior(body: &BRep, f: FaceId) -> Option<Point3> {
    let m = body.face(f)?.mesh.as_ref()?;
    m.triangles
        .iter()
        .map(|t| t.map(|i| m.positions[i as usize]))
        .max_by(|a, b| area(a).total_cmp(&area(b)))
        .map(|[a, b, c]| Point3::from((a.coords + b.coords + c.coords) / 3.0))
}

fn area([a, b, c]: &[Point3; 3]) -> Real {
    (b - a).cross(&(c - a)).norm()
}

/// Distance from `p` to triangle `abc`.
fn tri_dist(p: &Point3, [a, b, c]: &[Point3; 3]) -> Real {
    let n = (b - a).cross(&(c - a));
    let nn = n.norm();
    if nn > 1e-15 {
        let n = n / nn;
        let q = p - n * (p - a).dot(&n);
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(u, v)| (*v - *u).cross(&(q - *u)).dot(&n) >= -1e-12);
        if inside {
            return (p - q).norm();
        }
    }
    let seg = |u: &Point3, v: &Point3| {
        let d = v - u;
        let t = ((p - u).dot(&d) / d.norm_squared().max(1e-30)).clamp(0.0, 1.0);
        (p - (u + d * t)).norm()
    };
    seg(a, b).min(seg(b, c)).min(seg(c, a))
}

/// Names of `from`'s faces → the names of `to`'s faces in the same place.
pub(super) fn face_map(from: &BRep, to: &BRep) -> HashMap<String, String> {
    let tol = (size_of(from) * 1e-4).max(1e-3);
    let mut out = HashMap::new();
    let targets: Vec<(String, Vec<[Point3; 3]>)> = to
        .faces()
        .filter_map(|(_, f)| {
            let m = f.mesh.as_ref()?;
            Some((
                f.name.clone()?,
                m.triangles
                    .iter()
                    .map(|t| t.map(|i| m.positions[i as usize]))
                    .collect(),
            ))
        })
        .collect();
    for (id, f) in from.faces() {
        let (Some(name), Some(p)) = (f.name.clone(), interior(from, id)) else {
            continue;
        };
        let best = targets
            .iter()
            .map(|(n, tris)| {
                let d = tris
                    .iter()
                    .map(|t| tri_dist(&p, t))
                    .fold(Real::INFINITY, Real::min);
                (d, n)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((d, n)) = best
            && d < tol
        {
            out.insert(name, n.clone());
        }
    }
    out
}

/// Builds the base on `peeled` (the proposal so far, after the Delete Face):
/// the new part, `found` with the peeled body's names mapped onto it, and
/// the ids of the base's features.
pub(super) fn rebuild(
    part: &PartDocument,
    peeled: &PartDocument,
    found: &Found,
) -> Result<(PartDocument, Found, Vec<String>), String> {
    let base = found.base.as_ref().ok_or("there is no base")?;
    let (q, added) = make_base(part, peeled, base)?;
    let mut map = face_map(&peeled.body, &q.body);
    if let Some(id) = added.last() {
        map.insert(base.body.clone(), id.clone());
    }
    Ok((q, found.renamed(&map), added))
}
