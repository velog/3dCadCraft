//! Recognize Features, stage 4: the base of an imported body
//! (`docs/spec/7.7b-feature-recognition.md`, stage 4).
//!
//! What is left once the holes, blends, pockets and bosses are peeled off
//! (the body after the Delete Face) is read in two ways, each about an
//! origin axis:
//!
//! - a **prism** along the axis: every face either a wall along it (planes
//!   and cylinders parallel to it) or one of two planar caps square to it at
//!   the body's two ends; it becomes a sketch of the cap's outline on the
//!   origin plane square to the axis (or a work plane offset from it, when
//!   the body does not reach that plane) and an Extrude;
//! - a **body of revolution** about the axis: every edge a circle about it
//!   (or a seam in a plane through it) and every face's section a straight
//!   line or an arc between its two rims (read from its display triangles,
//!   so a cone or a torus the kernel gave without its analytic surface is
//!   still recognised); the sections, closed along the axis, become a sketch
//!   on an origin plane through the axis and a full Revolve.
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

/// What the base becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BaseKind {
    /// A sketch + Extrude along an origin axis.
    Extrude,
    /// A sketch + Revolve about an origin axis.
    Revolve,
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
    /// The origin axis (0 = X, 1 = Y, 2 = Z).
    pub axis: usize,
    /// Its text: `Base: Extrude 80 × 60 along Z, 20 long`.
    pub label: String,
}

const AXES: [&str; 3] = ["X", "Y", "Z"];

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
    let (lo, hi) = bounds(ctx.body, &faces);
    let size = hi - lo;
    for k in [2, 1, 0] {
        if prism_faces(ctx, &faces, k).is_ok() {
            let (a, b) = across(&size, k);
            found.base = Some(FoundBase {
                body,
                import: import.clone(),
                faces: refs,
                kind: BaseKind::Extrude,
                axis: k,
                label: format!(
                    "Base: Extrude {} × {} along {}, {} long",
                    num(a),
                    num(b),
                    AXES[k],
                    num(size[k])
                ),
            });
            return;
        }
    }
    for k in [2, 1, 0] {
        if turned_faces(ctx, &faces, k) {
            let r = faces
                .iter()
                .filter_map(|&f| ctx.body.face(f)?.mesh.as_ref())
                .flat_map(|m| m.positions.iter())
                .map(|p| rz(p, k).0)
                .fold(0.0, Real::max);
            found.base = Some(FoundBase {
                body,
                import: import.clone(),
                faces: refs,
                kind: BaseKind::Revolve,
                axis: k,
                label: format!(
                    "Base: Revolve Ø{} × {} about {}",
                    num(2.0 * r),
                    num(size[k]),
                    AXES[k]
                ),
            });
            return;
        }
    }
    found.left.push(LeftAlone {
        faces: refs,
        at: Point3::from((lo + hi) / 2.0),
        reason: "the base is neither a prism along an origin axis nor turned about one (not recognised yet)"
            .into(),
    });
}

/// The two sizes across axis `k`, the longer first.
fn across(size: &Vector3, k: usize) -> (Real, Real) {
    let v: Vec<Real> = (0..3).filter(|&j| j != k).map(|j| size[j]).collect();
    (v[0].max(v[1]), v[0].min(v[1]))
}

/// The box of the faces' display triangles.
fn bounds(body: &BRep, faces: &[FaceId]) -> (Vector3, Vector3) {
    let mut lo = Vector3::repeat(Real::INFINITY);
    let mut hi = Vector3::repeat(Real::NEG_INFINITY);
    for &f in faces {
        if let Some(m) = body.face(f).and_then(|x| x.mesh.as_ref()) {
            for p in &m.positions {
                lo = lo.inf(&p.coords);
                hi = hi.sup(&p.coords);
            }
        }
    }
    (lo, hi)
}

/// `(r, z)` of `p` about origin axis `k`.
fn rz(p: &Point3, k: usize) -> (Real, Real) {
    let z = p[k];
    let r = (0..3)
        .filter(|&j| j != k)
        .map(|j| p[j] * p[j])
        .sum::<Real>()
        .sqrt();
    (r, z)
}

/// The caps of a prism along origin axis `k` made of `faces`: the planar
/// face at the low end and the one at the high end (heights along the axis).
fn prism_faces(ctx: &Ctx, faces: &[FaceId], k: usize) -> Result<(FaceId, Real, Real), String> {
    let n = Vector3::ith(k, 1.0);
    let (lo, hi) = bounds(ctx.body, faces);
    let (h0, h1) = (lo[k], hi[k]);
    let t = ctx.tol * 10.0;
    let mut low = Vec::new();
    let mut high = Vec::new();
    for &f in faces {
        if ctx.along(f, &n) {
            continue;
        }
        let pl = ctx
            .flat(f)
            .filter(|pl| pl.normal.dot(&n).abs() > 1.0 - 1e-9)
            .ok_or("a face is neither a wall nor an end")?;
        let h = pl.origin.coords.dot(&n);
        if (h - h0).abs() < t && pl.normal.dot(&n) < 0.0 {
            low.push(f);
        } else if (h - h1).abs() < t && pl.normal.dot(&n) > 0.0 {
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

/// Whether every one of `faces` is turned about origin axis `k`: its
/// triangles' `(r, z)` on one line or one circle.
fn turned_faces(ctx: &Ctx, faces: &[FaceId], k: usize) -> bool {
    let tol = (ctx.tol * 10.0).max(1e-4);
    faces.iter().all(|&f| {
        let pts = section_points(ctx.body, f, k);
        !pts.is_empty() && section_curve(&pts, None, tol).is_some()
    })
}

fn section_points(body: &BRep, f: FaceId, k: usize) -> Vec<(Real, Real)> {
    body.face(f)
        .and_then(|x| x.mesh.as_ref())
        .map(|m| m.positions.iter().map(|p| rz(p, k)).collect())
        .unwrap_or_default()
}

/// A meridian piece in `(r, z)`: from `a` to `b`, through `m` when it is an
/// arc about `c`.
#[derive(Clone, Copy, Debug)]
struct Piece2 {
    a: (Real, Real),
    b: (Real, Real),
    arc: Option<((Real, Real), (Real, Real))>,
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

/// The meridian of a body turned about origin axis `k`: one closed loop (or
/// more) of pieces in `(r, z)`, closed along the axis.
fn meridian(ctx: &Ctx, k: usize) -> Result<Vec<Vec<Piece2>>, String> {
    let body = ctx.body;
    let a = Vector3::ith(k, 1.0);
    let tol = (ctx.tol * 10.0).max(1e-4);
    let mut pieces: Vec<Piece2> = Vec::new();
    for &f in ctx.solid_of.keys() {
        let mut rims: Vec<(Real, Real)> = Vec::new();
        for e in face_edges(body, f) {
            let edge = body.edge(e).ok_or("an edge is missing")?;
            match body.curve(edge.curve).ok_or("a curve is missing")? {
                Curve::Circle(c) => {
                    let off = c.center.coords - a * c.center.coords.dot(&a);
                    if c.normal.cross(&a).norm() > 1e-6 || off.norm() > tol {
                        return Err("an edge is not round about the axis".into());
                    }
                    let q = (c.radius, c.center.coords.dot(&a));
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
                    let nrm = (p.point.coords).cross(&(q.point.coords - p.point.coords));
                    if nrm.norm() > tol && nrm.normalize().dot(&a).abs() > 1e-6 {
                        return Err("an edge is not round about the axis".into());
                    }
                }
                _ => return Err("an edge is not round about the axis".into()),
            }
        }
        let pts = section_points(body, f, k);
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
        };
        let same = |x: &Piece2| {
            (d2(x.a, piece.a) < tol && d2(x.b, piece.b) < tol)
                || (d2(x.a, piece.b) < tol && d2(x.b, piece.a) < tol)
        };
        if !pieces.iter().any(same) {
            pieces.push(piece);
        }
    }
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
        });
    }
    // Chains.
    let mut loops = Vec::new();
    let mut rest = pieces;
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
    let (kind, axis) = std::iter::once(base.axis)
        .chain([2, 1, 0])
        .find_map(|k| prism_faces(&ctx, &faces, k).is_ok().then_some((BaseKind::Extrude, k)))
        .or_else(|| {
            std::iter::once(base.axis)
                .chain([2, 1, 0])
                .find_map(|k| meridian(&ctx, k).is_ok().then_some((BaseKind::Revolve, k)))
        })
        .ok_or("the base is neither a prism along an origin axis nor turned about one (not recognised yet)")?;
    match kind {
        BaseKind::Extrude => {
            let (cap, h0, h1) = prism_faces(&ctx, &faces, axis)?;
            let face = peeled.body.face(cap).ok_or("its end is missing")?;
            let mut loops = Vec::new();
            for l in std::iter::once(&face.outer).chain(face.inner.iter()) {
                loops.push(ctx.segments(cap, l, &[])?);
            }
            let (plane, sign) = square_plane(axis);
            // Heights along the plane's normal.
            let (lo, hi) = if sign > 0.0 { (h0, h1) } else { (-h1, -h0) };
            let t = ctx.tol * 10.0;
            let (placement, direction, distance, distance_b) = if lo.abs() < t {
                (
                    SketchPlacement::on_origin_plane(plane),
                    ExtentDirection::Default,
                    hi,
                    0.0,
                )
            } else if hi.abs() < t {
                (
                    SketchPlacement::on_origin_plane(plane),
                    ExtentDirection::Flipped,
                    -lo,
                    0.0,
                )
            } else if lo < 0.0 && hi > 0.0 {
                let dir = if (hi + lo).abs() < t {
                    ExtentDirection::Symmetric
                } else {
                    ExtentDirection::Asymmetric
                };
                let d = if dir == ExtentDirection::Symmetric {
                    hi - lo
                } else {
                    hi
                };
                (SketchPlacement::on_origin_plane(plane), dir, d, -lo)
            } else {
                let mut w = WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(plane),
                    distance: lo,
                }));
                w.visible = false;
                let id = q.add_work(w).map_err(err)?;
                added.push(id.clone());
                let pl = SketchPlacement {
                    plane: PlaneRef::Work(id),
                    ..Default::default()
                };
                (pl, ExtentDirection::Default, hi - lo, 0.0)
            };
            let i = draw_on(&mut q, placement, &loops, None, tol)?;
            let seed = interior(&peeled.body, cap).ok_or("its end has no triangles")?;
            let prof = region_at(&q, i, &seed).ok_or("its outline makes no region")?;
            let mut e = ExtrudeFeature::new(vec![prof], distance);
            e.direction = direction;
            e.distance_b = distance_b;
            let id = q.add_extrude(i, e).map_err(err)?;
            added.push(id);
        }
        BaseKind::Revolve => {
            let loops2 = meridian(&ctx, axis)?;
            let (plane, at) = meridian_plane(axis);
            let loops: Vec<Vec<Seg>> = loops2
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|p| match p.arc {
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
            let i = draw_on(
                &mut q,
                SketchPlacement::on_origin_plane(plane),
                &loops,
                None,
                tol,
            )?;
            // No seed: the largest region (the section with its voids).
            let far = Point3::new(1e12, 1e12, 1e12);
            let prof = region_at(&q, i, &far).ok_or("its section makes no region")?;
            let def = RevolveFeature::new(vec![prof], AxisRef::Origin(axis));
            let id = q.add_revolve(i, def).map_err(err)?;
            added.push(id);
        }
    }
    if let Some(h) = added.last().and_then(|id| q.feature_health.get(id)) {
        return Err(format!("the base does not rebuild: {h}"));
    }
    verify(peeled, &q).map_err(|e| format!("the base is not the body: {e}"))?;
    Ok((q, added))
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
fn face_map(from: &BRep, to: &BRep) -> HashMap<String, String> {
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
