//! **Measure** (`docs/spec/0.10-physical.md` §Measure): one picked item
//! gives its length, area, volume, radius or position; two give the
//! minimum distance between them (with the two closest points) and, when
//! both have a direction (planar faces, straight edges, axes of
//! cylinders), the angle.
//!
//! Adapted from SolidCraft's `crates/engine/src/cmd/measure_sel.rs`
//! (MIT OR Apache-2.0, see `ATTRIBUTION.md`): the closest pair runs over
//! sampled points and display triangles with caps that keep it interactive.
//! On top of it, analytic values where the geometry is known exactly:
//! straight edges, circles (radius, diameter, arc length), planes (normal,
//! the distance between parallel planes), cylinders and spheres (radius),
//! and a face or a circle made of several kernel pieces (the exact kernel
//! splits a full circle into arcs, a cylinder into half faces) is measured
//! whole.

use crate::kernel::{
    BRep, Curve, EdgeId, FaceId, Point3, Real, Surface, TessellationOptions, Transform3, Vector3,
};

/// What can be measured, by the names the selection uses.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// A face by persistent name (every piece with that name).
    Face(String),
    /// An edge (with the other pieces of its circle, if it is one).
    Edge(EdgeId),
    /// A vertex by persistent name.
    Vertex(String),
    /// A body (solid) by persistent name.
    Body(String),
    /// A point given directly (a work point, a sketch point).
    Point(Point3),
}

/// The measurement of one item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    /// "Face", "Edge", "Vertex", "Body", "Point".
    pub kind: &'static str,
    /// Edge length (mm).
    pub length: Option<Real>,
    /// Face area / body surface area (mm²).
    pub area: Option<Real>,
    /// Body volume (mm³).
    pub volume: Option<Real>,
    /// Radius of a circle, arc, cylinder or sphere (mm).
    pub radius: Option<Real>,
    /// Centre of a circle / sphere, or the position of a point.
    pub position: Option<Point3>,
    /// Sweep of an arc (radians) when it is not a full circle.
    pub arc: Option<Real>,
    /// Plane normal / line direction / cylinder axis (for angles).
    pub direction: Option<Vector3>,
    /// The direction is an axis (a line or a cylinder): its sign does not
    /// matter for the angle.
    pub axis: bool,
}

/// One or two measured items, with the distance and the angle of a pair.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measurement {
    /// The measured items, in the order given.
    pub items: Vec<Item>,
    /// Minimum distance (mm) and its two closest points.
    pub distance: Option<(Real, Point3, Point3)>,
    /// Centre-to-centre distance of two circles / spheres / points (mm).
    pub center_distance: Option<Real>,
    /// Angle between the two directions (degrees).
    pub angle_deg: Option<Real>,
}

/// Caps that keep a measurement interactive on big meshes (SolidCraft's).
const MAX_POINTS: usize = 4000;
const MAX_TRIS: usize = 20000;

/// The geometry of an item for the closest pair.
enum Geo {
    Points(Vec<Point3>),
    Tris(Vec<[Point3; 3]>),
}

/// Measures one or two targets. A third is refused.
pub fn measure(body: &BRep, targets: &[Target]) -> Result<Measurement, String> {
    let placed: Vec<Placed> = targets
        .iter()
        .map(|t| (body, t.clone(), Transform3::identity()))
        .collect();
    measure_placed(&placed)
}

/// A target of a body moved by a rigid transform: an item of an assembly
/// component (its part's body, the occurrence's placement).
pub type Placed<'a> = (&'a BRep, Target, Transform3);

/// What a point Measure can snap to is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapKind {
    /// An end of edges.
    Vertex,
    /// The middle of a straight or free-form edge.
    Midpoint,
    /// The centre of a circle or arc.
    Center,
}

impl SnapKind {
    /// The name next to the point in the view.
    pub fn label(self) -> &'static str {
        match self {
            SnapKind::Vertex => "vertex",
            SnapKind::Midpoint => "midpoint",
            SnapKind::Center => "center",
        }
    }
}

/// The points of a body Measure can snap to (part coordinates): its vertices,
/// the middles of its straight and free-form edges, the centres of its circles
/// and arcs (one for the pieces of a circle). A circle's own middle is left out:
/// the kernel splits circles at places that mean nothing to the user.
pub fn snap_points(body: &BRep) -> Vec<(SnapKind, Point3)> {
    let mut out: Vec<(SnapKind, Point3)> = body
        .vertices()
        .map(|(_, v)| (SnapKind::Vertex, v.point))
        .collect();
    for (_, e) in body.edges() {
        let Some(c) = body.curve(e.curve) else {
            continue;
        };
        let (kind, at) = match c {
            crate::kernel::Curve::Circle(k) => (SnapKind::Center, k.center),
            other => (
                SnapKind::Midpoint,
                other.point_at((e.range.min + e.range.max) / 2.0),
            ),
        };
        if !out
            .iter()
            .any(|(k, p)| *k == kind && (p - at).norm() < 1e-6)
        {
            out.push((kind, at));
        }
    }
    out
}

/// The way from `p` to `q` along X, then Y, then Z: each leg's ends and signed
/// length. A leg of no length (below `tol`) is left out.
pub fn axis_legs(p: &Point3, q: &Point3, tol: Real) -> Vec<(usize, Point3, Point3, Real)> {
    let mut out = Vec::new();
    let mut at = *p;
    for axis in 0..3 {
        let d = q[axis] - p[axis];
        let mut next = at;
        next[axis] = q[axis];
        if d.abs() > tol {
            out.push((axis, at, next, d));
        }
        at = next;
    }
    out
}

/// Measures one or two targets, each in its own body and placement (an
/// assembly's components): items are described in their body, then moved,
/// so the values (lengths, radii, areas) stay exact and the positions,
/// directions and the distance are in the common frame.
pub fn measure_placed(targets: &[Placed]) -> Result<Measurement, String> {
    if targets.is_empty() || targets.len() > 2 {
        return Err("pick one or two items (faces, edges, vertices, bodies)".into());
    }
    let mut out = Measurement::default();
    let mut geos = Vec::new();
    for (body, t, m) in targets {
        let (mut item, geo) = describe(body, t).ok_or("this item can't be measured")?;
        item.position = item.position.map(|p| m * p);
        item.direction = item.direction.map(|d| m * d);
        out.items.push(item);
        geos.push(geo.moved(m));
    }
    if let ([ia, ib], [ga, gb]) = (out.items.as_slice(), geos.as_slice()) {
        out.distance = exact_distance(ia, ib, &targets[0], &targets[1])
            .or_else(|| closest(ga, gb).map(|(p, q)| ((q - p).norm(), p, q)));
        if let (Some(a), Some(b)) = (ia.position, ib.position) {
            out.center_distance = Some((b - a).norm());
        }
        if let (Some(a), Some(b)) = (ia.direction, ib.direction) {
            let c = a.dot(&b).clamp(-1.0, 1.0);
            let c = if ia.axis || ib.axis { c.abs() } else { c };
            out.angle_deg = Some(c.acos().to_degrees());
        }
    }
    Ok(out)
}

impl Geo {
    /// The geometry moved by `m` (the identity is free).
    fn moved(self, m: &Transform3) -> Geo {
        if *m == Transform3::identity() {
            return self;
        }
        match self {
            Geo::Points(v) => Geo::Points(v.into_iter().map(|p| m * p).collect()),
            Geo::Tris(v) => Geo::Tris(v.into_iter().map(|t| t.map(|p| m * p)).collect()),
        }
    }
}

/// Length of one kernel edge piece (a line, an arc, a sampled curve).
fn piece_length(body: &BRep, e: EdgeId) -> Option<Real> {
    let edge = body.edge(e)?;
    Some(match body.curve(edge.curve)? {
        Curve::Line(_) => (body.vertex(edge.end)?.point - body.vertex(edge.start)?.point).norm(),
        Curve::Circle(c) => {
            let s = body.sample_edge(e, &TessellationOptions::default()).ok()?;
            let sweep: Real = s
                .windows(2)
                .map(|w| {
                    let (u, v) = (w[0] - c.center, w[1] - c.center);
                    u.cross(&v).norm().atan2(u.dot(&v))
                })
                .sum();
            c.radius * sweep.min(std::f64::consts::TAU)
        }
        Curve::BSpline(_) => {
            let s = body.sample_edge(e, &TessellationOptions::default()).ok()?;
            s.windows(2).map(|w| (w[1] - w[0]).norm()).sum()
        }
    })
}

/// Measure Loop (Inventor): the length of the closed loop edge `e` belongs
/// to — the boundary loop of face `face` when given (by name), else of a
/// planar face first (the outline of a flat face), with the loop's edges.
pub fn loop_length(body: &BRep, e: EdgeId, face: Option<&str>) -> Option<(Real, Vec<EdgeId>)> {
    let mut loops: Vec<(u8, Vec<EdgeId>)> = Vec::new();
    for (fid, f) in body.faces() {
        for lp in std::iter::once(&f.outer).chain(&f.inner) {
            if lp.coedges.iter().any(|c| c.edge == e) {
                let rank = if face.is_some() && f.name.as_deref() == face {
                    0
                } else if matches!(surface_of(body, fid), Some(Surface::Plane(_))) {
                    1
                } else {
                    2
                };
                loops.push((rank, lp.coedges.iter().map(|c| c.edge).collect()));
            }
        }
    }
    loops.sort_by_key(|(rank, _)| *rank);
    let (_, edges) = loops.into_iter().next()?;
    let len = edges
        .iter()
        .map(|x| piece_length(body, *x))
        .sum::<Option<Real>>()?;
    Some((len, edges))
}

/// Measure Loop of a face (Inventor's Loop with a face picked): every boundary loop of face
/// `face` (by name: all its kernel pieces), its outline and its holes, with their edges.
/// An edge two pieces of the face share (a seam of a cylinder split by the kernel) is no
/// boundary and is left out.
pub fn face_loops_length(body: &BRep, face: &str) -> Option<(Real, Vec<EdgeId>)> {
    let mut count: Vec<(EdgeId, usize)> = Vec::new();
    for (_, f) in body
        .faces()
        .filter(|(_, f)| f.name.as_deref() == Some(face))
    {
        for c in std::iter::once(&f.outer)
            .chain(&f.inner)
            .flat_map(|l| &l.coedges)
        {
            match count.iter_mut().find(|(e, _)| *e == c.edge) {
                Some((_, n)) => *n += 1,
                None => count.push((c.edge, 1)),
            }
        }
    }
    let edges: Vec<EdgeId> = count
        .into_iter()
        .filter(|(_, n)| *n == 1)
        .map(|(e, _)| e)
        .collect();
    if edges.is_empty() {
        return None;
    }
    let len = edges
        .iter()
        .map(|x| piece_length(body, *x))
        .sum::<Option<Real>>()?;
    Some((len, edges))
}

/// Two parallel planar faces: the plane-to-plane distance (exact).
fn exact_distance(a: &Item, b: &Item, ta: &Placed, tb: &Placed) -> Option<(Real, Point3, Point3)> {
    let ((body_a, Target::Face(na), ma), (body_b, Target::Face(nb), mb)) = (ta, tb) else {
        return None;
    };
    let (da, db) = (a.direction?, b.direction?);
    if a.axis || b.axis || da.dot(&db).abs() < 1.0 - 1e-9 {
        return None;
    }
    let oa = ma * plane_of(body_a, na)?.origin;
    let pb = plane_of(body_b, nb)?;
    let d = (mb * pb.origin - oa).dot(&da).abs();
    // The closest points: the second face's origin projected onto the first.
    let q = mb
        * face_points(body_b, nb)
            .into_iter()
            .next()
            .unwrap_or(pb.origin);
    let p = q - da * (q - oa).dot(&da);
    Some((d, p, q))
}

fn faces_named<'a>(body: &'a BRep, name: &'a str) -> impl Iterator<Item = FaceId> + 'a {
    body.faces()
        .filter(move |(_, f)| f.name.as_deref() == Some(name))
        .map(|(id, _)| id)
}

/// The analytic surface of a face (the exact one of a faceted face).
fn surface_of(body: &BRep, f: FaceId) -> Option<&Surface> {
    let face = body.face(f)?;
    body.surface(face.facet_of.unwrap_or(face.surface))
}

fn plane_of(body: &BRep, name: &str) -> Option<crate::kernel::Plane> {
    let f = faces_named(body, name).next()?;
    match surface_of(body, f)? {
        Surface::Plane(p) => Some(p.clone()),
        _ => None,
    }
}

fn face_tris(body: &BRep, f: FaceId) -> Vec<[Point3; 3]> {
    let Ok(m) = body.face_mesh(f, &TessellationOptions::default()) else {
        return Vec::new();
    };
    m.triangles
        .iter()
        .filter_map(|t| {
            Some([
                *m.positions.get(t[0] as usize)?,
                *m.positions.get(t[1] as usize)?,
                *m.positions.get(t[2] as usize)?,
            ])
        })
        .collect()
}

fn face_points(body: &BRep, name: &str) -> Vec<Point3> {
    faces_named(body, name)
        .flat_map(|f| face_tris(body, f))
        .map(|[a, b, c]| Point3::from((a.coords + b.coords + c.coords) / 3.0))
        .collect()
}

fn tri_area([a, b, c]: &[Point3; 3]) -> Real {
    (b - a).cross(&(c - a)).norm() * 0.5
}

/// The face pieces, the edge's circle pieces, … as an item + geometry.
fn describe(body: &BRep, t: &Target) -> Option<(Item, Geo)> {
    Some(match t {
        Target::Point(p) => (
            Item {
                kind: "Point",
                position: Some(*p),
                ..Item::default()
            },
            Geo::Points(vec![*p]),
        ),
        Target::Vertex(name) => {
            let v = body.vertex(body.find_vertex(name)?)?;
            (
                Item {
                    kind: "Vertex",
                    position: Some(v.point),
                    ..Item::default()
                },
                Geo::Points(vec![v.point]),
            )
        }
        Target::Face(name) => {
            let faces: Vec<FaceId> = faces_named(body, name).collect();
            let first = *faces.first()?;
            let tris: Vec<[Point3; 3]> = faces.iter().flat_map(|f| face_tris(body, *f)).collect();
            let area = tris.iter().map(tri_area).sum();
            let mut item = Item {
                kind: "Face",
                area: Some(area),
                ..Item::default()
            };
            match surface_of(body, first)? {
                Surface::Plane(p) => item.direction = Some(p.normal.into_inner()),
                Surface::Cylinder(c) => {
                    item.radius = Some(c.radius);
                    item.direction = Some(c.axis.into_inner());
                    item.axis = true;
                }
                Surface::Sphere(s) => {
                    item.radius = Some(s.radius);
                    item.position = Some(s.center);
                }
                _ => {}
            }
            (item, Geo::Tris(tris))
        }
        Target::Edge(e) => edge_item(body, *e)?,
        Target::Body(name) => {
            let (_, solid) = body
                .solids()
                .find(|(_, s)| s.name.as_deref() == Some(name.as_str()))?;
            let tris: Vec<[Point3; 3]> = solid
                .shells
                .iter()
                .flat_map(|sh| sh.faces.iter())
                .flat_map(|f| face_tris(body, *f))
                .collect();
            let area = tris.iter().map(tri_area).sum();
            // Divergence theorem over the (outward) display triangles.
            let volume: Real = tris
                .iter()
                .map(|[a, b, c]| a.coords.dot(&b.coords.cross(&c.coords)) / 6.0)
                .sum();
            (
                Item {
                    kind: "Body",
                    area: Some(area),
                    volume: (!solid.open).then_some(volume.abs()),
                    ..Item::default()
                },
                Geo::Tris(tris),
            )
        }
    })
}

/// A straight edge (exact length, direction), a circle or arc (radius,
/// centre, exact length; the pieces of one circle sharing its two faces
/// are one item), or a free-form edge (sampled length).
fn edge_item(body: &BRep, e: EdgeId) -> Option<(Item, Geo)> {
    let edge = body.edge(e)?;
    let opts = TessellationOptions::default();
    let curve = body.curve(edge.curve)?;
    match curve {
        Curve::Line(_) => {
            let a = body.vertex(edge.start)?.point;
            let b = body.vertex(edge.end)?.point;
            let dir = (b - a).try_normalize(1e-12);
            let pts = body.sample_edge(e, &opts).ok()?;
            Some((
                Item {
                    kind: "Edge",
                    length: Some((b - a).norm()),
                    direction: dir,
                    axis: true,
                    ..Item::default()
                },
                Geo::Points(densify(&pts)),
            ))
        }
        Curve::Circle(c) => {
            let pieces = circle_pieces(body, e, c);
            let mut pts = Vec::new();
            let mut sweep = 0.0;
            for p in &pieces {
                let Ok(s) = body.sample_edge(*p, &opts) else {
                    continue;
                };
                // Exact sweep from the samples' angles about the centre.
                for w in s.windows(2) {
                    let (u, v) = (w[0] - c.center, w[1] - c.center);
                    sweep += u.cross(&v).norm().atan2(u.dot(&v));
                }
                pts.extend(densify(&s));
            }
            let full = sweep >= std::f64::consts::TAU - 1e-6;
            let sweep = sweep.min(std::f64::consts::TAU);
            Some((
                Item {
                    kind: "Edge",
                    length: Some(c.radius * sweep),
                    radius: Some(c.radius),
                    position: Some(c.center),
                    arc: (!full).then_some(sweep),
                    direction: Some(c.normal.into_inner()),
                    axis: true,
                    ..Item::default()
                },
                Geo::Points(pts),
            ))
        }
        Curve::BSpline(_) => {
            let pts = body.sample_edge(e, &opts).ok()?;
            let len = pts.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
            Some((
                Item {
                    kind: "Edge",
                    length: Some(len),
                    ..Item::default()
                },
                Geo::Points(densify(&pts)),
            ))
        }
    }
}

/// The edges on the same circle as `e` between the same two faces (by
/// name): the kernel's pieces of one visible circle.
fn circle_pieces(body: &BRep, e: EdgeId, c: &crate::kernel::Circle) -> Vec<EdgeId> {
    let names = |x: EdgeId| {
        let mut n: Vec<Option<String>> = body
            .edge_faces(x)
            .into_iter()
            .map(|f| body.face(f).and_then(|f| f.name.clone()))
            .collect();
        n.sort();
        n
    };
    let own = names(e);
    let tol = 1e-6 * c.radius.max(1.0);
    let same = |d: &crate::kernel::Circle| {
        (d.center - c.center).norm() < tol
            && (d.radius - c.radius).abs() < tol
            && d.normal.dot(&c.normal).abs() > 1.0 - 1e-9
    };
    let mut out: Vec<EdgeId> = body
        .edges()
        .filter(|(id, x)| {
            *id == e
                || matches!(body.curve(x.curve), Some(Curve::Circle(d)) if same(d))
                    && names(*id) == own
        })
        .map(|(id, _)| id)
        .collect();
    if out.is_empty() {
        out.push(e);
    }
    out
}

fn sample<T: Copy>(v: &[T], max: usize) -> Vec<T> {
    let step = v.len().div_ceil(max).max(1);
    v.iter().step_by(step).copied().collect()
}

/// A polyline with extra points so no gap is longer than 1/64 of it.
fn densify(pts: &[Point3]) -> Vec<Point3> {
    let total: Real = pts.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
    let step = (total / 64.0).max(1e-9);
    let mut out = Vec::new();
    for w in pts.windows(2) {
        let n = (((w[1] - w[0]).norm() / step).ceil() as usize).clamp(1, 64);
        for k in 0..n {
            out.push(w[0] + (w[1] - w[0]) * (k as Real / n as Real));
        }
    }
    out.extend(pts.last().copied());
    out
}

pub(crate) fn closest_on_triangle(p: Point3, a: Point3, b: Point3, c: Point3) -> Point3 {
    let n = (b - a).cross(&(c - a));
    if let Some(nn) = n.try_normalize(1e-18) {
        let q = p - nn * (p - a).dot(&nn);
        if [(a, b), (b, c), (c, a)]
            .iter()
            .all(|(u, v)| (v - u).cross(&(q - u)).dot(&n) >= -1e-12)
        {
            return q;
        }
    }
    let on_seg = |u: Point3, v: Point3| {
        let d = v - u;
        let l2 = d.dot(&d);
        let t = if l2 > 0.0 {
            ((p - u).dot(&d) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        u + d * t
    };
    [on_seg(a, b), on_seg(b, c), on_seg(c, a)]
        .into_iter()
        .min_by(|x, y| (x - p).norm().total_cmp(&(y - p).norm()))
        .unwrap_or(a)
}

/// Closest pair of points between two pieces of geometry.
fn closest(a: &Geo, b: &Geo) -> Option<(Point3, Point3)> {
    // Each point against every triangle, but a triangle whose box is
    // farther than the best pair so far is skipped, and touching ends the
    // search (a body against its own face took 1 s brute force).
    let pts_to_tris = |pts: &[Point3], tris: &[[Point3; 3]]| -> Option<(Point3, Point3)> {
        let pts = sample(pts, MAX_POINTS);
        let tris = sample(tris, MAX_TRIS);
        let boxes: Vec<(Point3, Point3)> = tris
            .iter()
            .map(|[a, b, c]| (a.inf(b).inf(c), a.sup(b).sup(c)))
            .collect();
        let box_dist = |p: &Point3, (lo, hi): &(Point3, Point3)| {
            let d = (lo - p).sup(&(p - hi)).sup(&Vector3::zeros());
            d.norm()
        };
        let mut best: Option<(Real, Point3, Point3)> = None;
        for p in &pts {
            for (t, bx) in tris.iter().zip(&boxes) {
                if best.is_some_and(|(bd, _, _)| box_dist(p, bx) >= bd) {
                    continue;
                }
                let q = closest_on_triangle(*p, t[0], t[1], t[2]);
                let d = (q - p).norm();
                if best.is_none_or(|(bd, _, _)| d < bd) {
                    best = Some((d, *p, q));
                }
            }
            if best.is_some_and(|(bd, _, _)| bd < 1e-9) {
                break;
            }
        }
        best.map(|(_, p, q)| (p, q))
    };
    let verts = |tris: &[[Point3; 3]]| -> Vec<Point3> {
        tris.iter().flat_map(|t| t.iter().copied()).collect()
    };
    match (a, b) {
        (Geo::Points(p), Geo::Points(q)) => {
            let (p, q) = (sample(p, MAX_POINTS), sample(q, MAX_POINTS));
            let mut best: Option<(Real, Point3, Point3)> = None;
            for x in &p {
                for y in &q {
                    let d = (y - x).norm();
                    if best.is_none_or(|(bd, _, _)| d < bd) {
                        best = Some((d, *x, *y));
                    }
                }
            }
            best.map(|(_, x, y)| (x, y))
        }
        (Geo::Points(p), Geo::Tris(t)) => pts_to_tris(p, t),
        (Geo::Tris(t), Geo::Points(p)) => pts_to_tris(p, t).map(|(x, y)| (y, x)),
        (Geo::Tris(t1), Geo::Tris(t2)) => {
            // Every triangle against every other under a bounding volume hierarchy, exact
            // triangle to triangle (edge against edge too: two crossed cylinders come nearest
            // between their walls, at no vertex). Sampled vertices are the fallback.
            if let Some(c) = crate::kernel::exact::distance::closest(t1, t2) {
                return Some((c.a, c.b));
            }
            let ab = pts_to_tris(&verts(t1), t2);
            let ba = pts_to_tris(&verts(t2), t1).map(|(x, y)| (y, x));
            [ab, ba]
                .into_iter()
                .flatten()
                .min_by(|x, y| (x.1 - x.0).norm().total_cmp(&(y.1 - y.0).norm()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::PartDocument;

    fn close(a: Real, b: Real, tol: Real) -> bool {
        (a - b).abs() <= tol
    }

    fn edge_between(body: &BRep, f1: &str, f2: &str) -> EdgeId {
        let (a, b) = (body.find_face(f1).unwrap(), body.find_face(f2).unwrap());
        body.edges()
            .map(|(id, _)| id)
            .find(|e| {
                let fs = body.edge_faces(*e);
                fs.contains(&a) && fs.contains(&b)
            })
            .unwrap()
    }

    #[test]
    fn box_face_edge_body_and_pairs() {
        for (l, w, h) in [(40.0, 30.0, 20.0), (10.0, 10.0, 10.0), (100.0, 5.0, 2.0)] {
            let p = PartDocument::with_box("Box1", [l, w, h]).unwrap();
            let b = &p.body;
            let top = measure(b, &[Target::Face("Box1:Top".into())]).unwrap();
            assert!(close(top.items[0].area.unwrap(), l * w, 1e-9 * l * w));
            let body = measure(b, &[Target::Body("Box1".into())]).unwrap();
            assert!(close(
                body.items[0].volume.unwrap(),
                l * w * h,
                1e-9 * l * w * h
            ));
            // Top and bottom: parallel planes, exact distance h, angle 180°.
            let pair = measure(
                b,
                &[
                    Target::Face("Box1:Top".into()),
                    Target::Face("Box1:Bottom".into()),
                ],
            )
            .unwrap();
            assert!(close(pair.distance.unwrap().0, h, 1e-9));
            assert!(close(pair.angle_deg.unwrap(), 180.0, 1e-9));
            // Top and a side: 90°, touching.
            let side = measure(
                b,
                &[
                    Target::Face("Box1:Top".into()),
                    Target::Face("Box1:Front".into()),
                ],
            )
            .unwrap();
            assert!(close(side.angle_deg.unwrap(), 90.0, 1e-9));
            assert!(side.distance.unwrap().0 < 1e-6);
            let e = edge_between(b, "Box1:Top", "Box1:Front");
            let len = measure(b, &[Target::Edge(e)]).unwrap().items[0]
                .length
                .unwrap();
            assert!(close(len, l, 1e-9) || close(len, w, 1e-9));
        }
    }

    /// Two components of an assembly: the same box placed twice, the second
    /// moved up and turned. The values stay exact and the distance, the
    /// angle and the positions are in the assembly's frame.
    #[test]
    fn items_of_two_placed_bodies() {
        use nalgebra::{Translation3, UnitQuaternion};
        for (l, w, h, gap) in [
            (40.0, 30.0, 20.0, 15.0),
            (10.0, 10.0, 10.0, 0.5),
            (100.0, 5.0, 2.0, 70.0),
        ] {
            let p = PartDocument::with_box("Box1", [l, w, h]).unwrap();
            let b = &p.body;
            let lifted = Transform3::from_parts(
                Translation3::new(0.0, 0.0, h + gap),
                UnitQuaternion::from_axis_angle(&Vector3::z_axis(), 0.7),
            );
            let face = |n: &str| Target::Face(n.into());
            let m = measure_placed(&[
                (b, face("Box1:Top"), Transform3::identity()),
                (b, face("Box1:Bottom"), lifted),
            ])
            .unwrap();
            // Parallel planes: the exact gap, facing each other (180°).
            assert!(close(m.distance.unwrap().0, gap, 1e-9), "{:?}", m.distance);
            assert!(close(m.angle_deg.unwrap(), 180.0, 1e-6));
            assert!(close(m.items[1].area.unwrap(), l * w, 1e-9 * l * w));
            // A turned vertical edge keeps its length, its direction is Z.
            let e = edge_between(b, "Box1:Front", "Box1:Right");
            let m = measure_placed(&[(b, Target::Edge(e), lifted)]).unwrap();
            assert!(close(m.items[0].length.unwrap(), h, 1e-9));
            assert!(m.items[0].direction.unwrap().z.abs() > 1.0 - 1e-9);
            // Bodies apart: the minimum distance is the gap.
            let m = measure_placed(&[
                (b, Target::Body("Box1".into()), Transform3::identity()),
                (b, Target::Body("Box1".into()), lifted),
            ])
            .unwrap();
            assert!(close(m.distance.unwrap().0, gap, 1e-6), "{:?}", m.distance);
        }
    }

    /// Two blocks turned 45° about crossing axes come nearest between two of their edges, at
    /// no vertex of either: the clearance is the gap between those skew edges exactly (sampled
    /// vertices gave more).
    #[test]
    fn edge_to_edge_clearance_of_turned_blocks() {
        use nalgebra::{Translation3, UnitQuaternion};
        let p = PartDocument::with_box("Box1", [40.0, 10.0, 10.0]).unwrap();
        let b = &p.body;
        let half = std::f64::consts::FRAC_PI_4;
        let s = 5.0 * std::f64::consts::SQRT_2; // centre to edge of a turned 10 x 10 section
        for gap in [0.5, 3.0, 12.0] {
            // The box's centre is at (20, 5, 5); move it to the origin before turning.
            let a = Transform3::from_parts(
                Translation3::new(0.0, 0.0, 0.0),
                UnitQuaternion::from_axis_angle(&Vector3::x_axis(), half),
            ) * Transform3::from_parts(
                Translation3::new(-20.0, -5.0, -5.0),
                UnitQuaternion::identity(),
            );
            let c = Transform3::from_parts(
                Translation3::new(0.0, 0.0, 2.0 * s + gap),
                UnitQuaternion::from_axis_angle(&Vector3::z_axis(), std::f64::consts::FRAC_PI_2)
                    * UnitQuaternion::from_axis_angle(&Vector3::x_axis(), half),
            ) * Transform3::from_parts(
                Translation3::new(-20.0, -5.0, -5.0),
                UnitQuaternion::identity(),
            );
            let m = measure_placed(&[
                (b, Target::Body("Box1".into()), a),
                (b, Target::Body("Box1".into()), c),
            ])
            .unwrap();
            let (d, pa, pb) = m.distance.unwrap();
            assert!(close(d, gap, 1e-9), "{gap}: {d}");
            // Both points in the middle of their edges, above the origin.
            assert!(pa.coords.xy().norm() < 1e-6 && pb.coords.xy().norm() < 1e-6);
        }
    }

    /// A cylinder R on the box top: the side face gives the radius and the
    /// axis; its top circle (kernel pieces) is measured whole, 2πR.
    #[test]
    fn cylinder_radius_and_whole_circle() {
        use crate::part::{ExtrudeFeature, Operation, ProfileRef, SketchOptions, SketchPlacement};
        for r in [2.0, 5.0, 8.0] {
            let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 10.0]).unwrap();
            let opts = SketchOptions {
                auto_project_origin: false,
                auto_reference_edges: false,
                ..Default::default()
            };
            let j = p
                .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
                .unwrap();
            let c = p.sketches[j]
                .sketch
                .plane
                .project(&Point3::new(20.0, 15.0, 10.0));
            p.sketches[j].sketch.add_circle(c, r).unwrap();
            let rg = p.sketches[j].sketch.regions();
            let mut ex =
                ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 6.0);
            ex.operation = Operation::Join;
            p.add_extrude(j, ex).unwrap();
            let b = &p.body;
            let side = b
                .faces()
                .find(|(_, f)| {
                    matches!(
                        b.surface(f.facet_of.unwrap_or(f.surface)),
                        Some(Surface::Cylinder(_))
                    )
                })
                .and_then(|(_, f)| f.name.clone())
                .unwrap();
            // Loop of the whole side face: both rims, the seams left out (spec 0.21 M2).
            let (len, _) = face_loops_length(b, &side).unwrap();
            let rims = 2.0 * std::f64::consts::TAU * r;
            assert!(close(len, rims, 1e-6 * rims), "{len} vs {rims}");
            // The box top: its outline and the post's foot.
            let (len, _) = face_loops_length(b, "Box1:Top").unwrap();
            let want = 140.0 + std::f64::consts::TAU * r;
            assert!(close(len, want, 1e-6 * want), "{len} vs {want}");
            let m = measure(b, &[Target::Face(side.clone())]).unwrap();
            assert!(close(m.items[0].radius.unwrap(), r, 1e-9));
            let side_area = m.items[0].area.unwrap();
            let want = std::f64::consts::TAU * r * 6.0;
            assert!(close(side_area, want, 2e-3 * want), "{side_area} vs {want}");
            let top_circle = b
                .edges()
                .find(|(_, e)| {
                    matches!(b.curve(e.curve), Some(Curve::Circle(c))
                        if (c.center.z - 16.0).abs() < 1e-6)
                })
                .map(|(id, _)| id)
                .unwrap();
            let m = measure(b, &[Target::Edge(top_circle)]).unwrap();
            let it = &m.items[0];
            assert!(close(it.radius.unwrap(), r, 1e-9));
            assert!(it.arc.is_none(), "the whole circle, not one piece");
            assert!(close(it.length.unwrap(), std::f64::consts::TAU * r, 1e-6));
            // Circle centre to a point above it.
            let m = measure(
                b,
                &[
                    Target::Edge(top_circle),
                    Target::Point(Point3::new(20.0, 15.0, 26.0)),
                ],
            )
            .unwrap();
            assert!(close(m.center_distance.unwrap(), 10.0, 1e-9));
        }
    }

    #[test]
    fn loop_of_a_box_top_and_of_a_hole() {
        let p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let b = &p.body;
        let e = edge_between(b, "Box1:Top", "Box1:Front");
        let (len, edges) = loop_length(b, e, Some("Box1:Top")).unwrap();
        assert!(close(len, 140.0, 1e-9), "{len}");
        assert_eq!(edges.len(), 4);
        let (len, _) = loop_length(b, e, Some("Box1:Front")).unwrap();
        assert!(close(len, 120.0, 1e-9), "{len}");
    }

    #[test]
    fn point_to_face_and_three_items_refused() {
        let p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let m = measure(
            &p.body,
            &[
                Target::Point(Point3::new(20.0, 15.0, 50.0)),
                Target::Face("Box1:Top".into()),
            ],
        )
        .unwrap();
        assert!(close(m.distance.unwrap().0, 30.0, 1e-6));
        let three = [
            Target::Face("Box1:Top".into()),
            Target::Face("Box1:Bottom".into()),
            Target::Face("Box1:Front".into()),
        ];
        assert!(measure(&p.body, &three).is_err());
        assert!(measure(&p.body, &[Target::Face("nope".into())]).is_err());
    }
}
