//! Curves a 3D sketch takes from the model (`docs/spec/1.10-3d-sketch.md`):
//! **Intersection Curve** (two faces, or a face and a plane), **Project to
//! Surface** (points along a direction or to the closest point of faces),
//! **Silhouette Curve** (where a body's faces turn away from a direction)
//! and **Equation Curve** (x(t), y(t), z(t)). Each works on the display
//! triangles (within their 0.01 mm) and returns polylines, which the sketch
//! keeps as fixed interpolation splines (`Sketch3d::include`); the definitions
//! that recompute them are `part::sketch3d_derived`. GUI-free.

use std::collections::HashMap;

use crate::kernel::{BRep, FaceId, Plane, Point3, Real, Vector3};

/// A triangle in space.
pub type Tri = [Point3; 3];

/// Every display triangle of `faces` of `body` (faces without a mesh have
/// none).
pub fn face_triangles(body: &BRep, faces: &[FaceId]) -> Vec<Tri> {
    let mut out = Vec::new();
    for &f in faces {
        let Some(m) = body.face(f).and_then(|x| x.mesh.as_ref()) else {
            continue;
        };
        for t in &m.triangles {
            out.push(t.map(|i| m.positions[i as usize]));
        }
    }
    out
}

/// How close to a plane a point counts as on it (mm).
const ON: Real = 1e-7;

/// Where the plane through `o` with normal `n` meets triangle `t`: a
/// segment, also when it only touches along an edge (two corners on the
/// plane: faces meeting at a model edge); `None` for a triangle in the plane.
fn cut_triangle(t: &Tri, o: Point3, n: Vector3) -> Option<[Point3; 2]> {
    let s = t.map(|p| {
        let d = (p - o).dot(&n);
        if d.abs() < ON { 0.0 } else { d }
    });
    if s.iter().all(|x| *x > 0.0) || s.iter().all(|x| *x < 0.0) || s.iter().all(|x| *x == 0.0) {
        return None;
    }
    let mut pts: Vec<Point3> = Vec::with_capacity(3);
    for i in 0..3 {
        let j = (i + 1) % 3;
        if s[i] == 0.0 {
            pts.push(t[i]);
        } else if s[j] != 0.0 && (s[i] > 0.0) != (s[j] > 0.0) {
            let u = s[i] / (s[i] - s[j]);
            pts.push(t[i] + (t[j] - t[i]) * u);
        }
    }
    pts.dedup_by(|a, b| (*a - *b).norm() < ON);
    if pts.len() > 2 && (pts[0] - pts[pts.len() - 1]).norm() < ON {
        pts.pop();
    }
    (pts.len() == 2).then(|| [pts[0], pts[1]])
}

/// Where `plane` crosses the triangles: one segment per triangle it cuts.
pub fn plane_section(tris: &[Tri], plane: &Plane) -> Vec<[Point3; 2]> {
    let n = plane.normal.into_inner();
    tris.iter()
        .filter_map(|t| cut_triangle(t, plane.origin, n))
        .collect()
}

/// The segment where triangles `a` and `b` cross, if they do.
fn tri_tri(a: &Tri, b: &Tri) -> Option<[Point3; 2]> {
    let plane_of = |t: &Tri| -> Option<(Point3, Vector3)> {
        let n = (t[1] - t[0]).cross(&(t[2] - t[0])).try_normalize(1e-14)?;
        Some((t[0], n))
    };
    let (pa, na) = plane_of(a)?;
    let (pb, nb) = plane_of(b)?;
    // Each triangle cut by the other's plane: a segment on the line both
    // planes share; the overlap of the two segments along it.
    let sa = cut_triangle(a, pb, nb)?;
    let sb = cut_triangle(b, pa, na)?;
    let dir = na.cross(&nb).try_normalize(1e-12)?;
    let along = |p: &Point3| (p - sa[0]).dot(&dir);
    let (a0, a1) = (along(&sa[0]), along(&sa[1]));
    let (b0, b1) = (along(&sb[0]), along(&sb[1]));
    let lo = a0.min(a1).max(b0.min(b1));
    let hi = a0.max(a1).min(b0.max(b1));
    if hi - lo <= 1e-9 {
        return None;
    }
    let at = |t: Real| {
        // On segment a at parameter t along `dir`.
        let u = if (a1 - a0).abs() < 1e-14 {
            0.0
        } else {
            (t - a0) / (a1 - a0)
        };
        sa[0] + (sa[1] - sa[0]) * u
    };
    Some([at(lo), at(hi)])
}

fn bbox(t: &Tri) -> (Point3, Point3) {
    let mut lo = t[0];
    let mut hi = t[0];
    for p in &t[1..] {
        for i in 0..3 {
            lo[i] = lo[i].min(p[i]);
            hi[i] = hi[i].max(p[i]);
        }
    }
    (lo, hi)
}

/// Where two triangle sets cross (boxes first: only pairs whose boxes meet
/// are intersected).
pub fn mesh_intersection(a: &[Tri], b: &[Tri]) -> Vec<[Point3; 2]> {
    let boxes_b: Vec<(Point3, Point3)> = b.iter().map(bbox).collect();
    let mut out = Vec::new();
    for ta in a {
        let (lo, hi) = bbox(ta);
        for (tb, (l2, h2)) in b.iter().zip(&boxes_b) {
            if (0..3).any(|i| hi[i] < l2[i] - 1e-9 || h2[i] < lo[i] - 1e-9) {
                continue;
            }
            if let Some(s) = tri_tri(ta, tb) {
                out.push(s);
            }
        }
    }
    out
}

/// Segments joined end to end into polylines (ends within `tol`).
pub fn chain_segments(segs: &[[Point3; 2]], tol: Real) -> Vec<Vec<Point3>> {
    let q = |p: &Point3| {
        let k = |x: Real| (x / tol).round() as i64;
        (k(p.x), k(p.y), k(p.z))
    };
    // Each end's neighbours.
    let mut at: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        if (s[0] - s[1]).norm() <= tol {
            continue;
        }
        at.entry(q(&s[0])).or_default().push(i);
        at.entry(q(&s[1])).or_default().push(i);
    }
    // Short ones and repeats (two faces touching along an edge give it once
    // per pair of triangles) are left out.
    let mut used = vec![false; segs.len()];
    let mut seen = std::collections::HashSet::new();
    for (i, s) in segs.iter().enumerate() {
        let (a, b) = (q(&s[0]), q(&s[1]));
        if (s[0] - s[1]).norm() <= tol || !seen.insert(if a <= b { (a, b) } else { (b, a) }) {
            used[i] = true;
        }
    }
    let mut out = Vec::new();
    for start in 0..segs.len() {
        if used[start] {
            continue;
        }
        used[start] = true;
        let mut line = vec![segs[start][0], segs[start][1]];
        // Grow forwards, then backwards.
        for back in [false, true] {
            loop {
                let end = if back { line[0] } else { line[line.len() - 1] };
                let next = at
                    .get(&q(&end))
                    .and_then(|v| v.iter().copied().find(|&j| !used[j]));
                let Some(j) = next else { break };
                used[j] = true;
                let s = segs[j];
                let far = if (s[0] - end).norm() <= (s[1] - end).norm() {
                    s[1]
                } else {
                    s[0]
                };
                if back {
                    line.insert(0, far);
                } else {
                    line.push(far);
                }
            }
        }
        out.push(line);
    }
    out
}

/// At most `n` + 1 points evenly along `line` (by length), ends kept.
pub fn resample(line: &[Point3], n: usize) -> Vec<Point3> {
    if line.len() < 2 || n == 0 {
        return line.to_vec();
    }
    let mut acc = vec![0.0];
    for w in line.windows(2) {
        let l = acc[acc.len() - 1] + (w[1] - w[0]).norm();
        acc.push(l);
    }
    let total = acc[acc.len() - 1];
    if total <= 1e-12 {
        return vec![line[0]];
    }
    let mut out = Vec::with_capacity(n + 1);
    let mut k = 0;
    for i in 0..=n {
        let s = total * i as Real / n as Real;
        while k + 1 < acc.len() - 1 && acc[k + 1] < s {
            k += 1;
        }
        let seg = (acc[k + 1] - acc[k]).max(1e-300);
        let u = ((s - acc[k]) / seg).clamp(0.0, 1.0);
        out.push(line[k] + (line[k + 1] - line[k]) * u);
    }
    out
}

/// Whether `line` is straight (every point within `tol` of the chord).
pub fn is_straight(line: &[Point3], tol: Real) -> bool {
    let (a, b) = (line[0], line[line.len() - 1]);
    let Some(d) = (b - a).try_normalize(1e-12) else {
        return false;
    };
    line.iter().all(|p| {
        let v = p - a;
        (v - d * v.dot(&d)).norm() <= tol
    })
}

/// The nearest hit of the ray `o` + t·`d` (both senses when `both`) on the
/// triangles: the point.
pub fn ray_hit(tris: &[Tri], o: Point3, d: Vector3, both: bool) -> Option<Point3> {
    let mut best: Option<Real> = None;
    for t in tris {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let h = d.cross(&e2);
        let det = e1.dot(&h);
        if det.abs() < 1e-14 {
            continue;
        }
        let s = o - t[0];
        let u = s.dot(&h) / det;
        let qv = s.cross(&e1);
        let v = d.dot(&qv) / det;
        let tt = e2.dot(&qv) / det;
        if u < -1e-9 || v < -1e-9 || u + v > 1.0 + 1e-9 || (!both && tt < 0.0) {
            continue;
        }
        if best.is_none_or(|b| tt.abs() < b.abs()) {
            best = Some(tt);
        }
    }
    best.map(|t| o + d * t)
}

/// The point of the triangles nearest `p`.
pub fn closest_on(tris: &[Tri], p: Point3) -> Option<Point3> {
    tris.iter()
        .map(|t| crate::kernel::exact::closest_on_triangle(&p, &t[0], &t[1], &t[2]))
        .min_by(|a, b| (a - p).norm_squared().total_cmp(&(b - p).norm_squared()))
}

/// How Project to Surface carries a point onto the faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Projection {
    /// Along a direction (either sense, the nearer hit).
    Along(Vector3),
    /// To the faces' nearest point.
    Closest,
}

/// The polylines `curves` projected onto `tris`: points that miss the faces
/// break a polyline (a piece needs two points).
pub fn project_onto(curves: &[Vec<Point3>], tris: &[Tri], how: Projection) -> Vec<Vec<Point3>> {
    let mut out = Vec::new();
    for c in curves {
        let mut cur: Vec<Point3> = Vec::new();
        for &p in c {
            let q = match how {
                Projection::Along(d) => d
                    .try_normalize(1e-12)
                    .and_then(|d| ray_hit(tris, p, d, true)),
                Projection::Closest => closest_on(tris, p),
            };
            match q {
                Some(q) => cur.push(q),
                None => {
                    if cur.len() >= 2 {
                        out.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                }
            }
        }
        if cur.len() >= 2 {
            out.push(cur);
        }
    }
    out
}

/// The silhouette of the triangles `faces` (one list per face of a body) seen
/// along `dir`: the edges between a triangle facing `dir` and one facing away,
/// inside a face or between faces meeting smoothly (within 30°); sharp model
/// edges are edges already. A plane seen edge-on gives none.
pub fn silhouette(faces: &[Vec<(Tri, Vector3)>], dir: Vector3) -> Vec<[Point3; 2]> {
    silhouette_tagged(faces, dir)
        .into_iter()
        .map(|(s, _)| s)
        .collect()
}

/// [`silhouette`] with the faces (indices into `faces`) of the two triangles
/// along each edge.
pub fn silhouette_tagged(
    faces: &[Vec<(Tri, Vector3)>],
    dir: Vector3,
) -> Vec<([Point3; 2], [usize; 2])> {
    let Some(d) = dir.try_normalize(1e-12) else {
        return Vec::new();
    };
    let key = |p: &Point3| {
        let k = |x: Real| (x * 1e5).round() as i64;
        (k(p.x), k(p.y), k(p.z))
    };
    type K = (i64, i64, i64);
    /// The normals of the triangles along an edge, the edge and the face.
    type Sides = Vec<(Vector3, [Point3; 2], usize)>;
    let mut edges: HashMap<(K, K), Sides> = HashMap::new();
    for (fi, f) in faces.iter().enumerate() {
        for (t, n) in f {
            for i in 0..3 {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let (ka, kb) = (key(&a), key(&b));
                let k = if ka <= kb { (ka, kb) } else { (kb, ka) };
                edges.entry(k).or_default().push((*n, [a, b], fi));
            }
        }
    }
    let smooth = 30f64.to_radians().cos();
    edges
        .into_values()
        .filter_map(|v| {
            let [(n1, s, f1), (n2, _, f2)] = v.as_slice() else {
                return None;
            };
            let (a, b) = (n1.dot(&d), n2.dot(&d));
            // A real turn away: a plane seen edge-on has normals off square to
            // `d` by rounding only (as the drawings' outlines, `hlr`).
            let turns = (a > 0.0) != (b > 0.0) && a.abs() > 1e-9 && b.abs() > 1e-9;
            (turns && n1.dot(n2) >= smooth).then_some((*s, [*f1, *f2]))
        })
        .collect()
}

// ---- exact refinement -------------------------------------------------------

/// The exact surface a point found on display triangles is carried onto.
pub trait Snap {
    /// The point of the surface `near` lies on nearest `p` (searched from
    /// `near`), with the surface's unit normal there; `None` when `near` lies
    /// on none of its surfaces.
    fn foot(&self, p: Point3, near: Point3) -> Option<(Point3, Vector3)>;
}

/// The nearest point of an analytic surface to `p` and the normal there, in
/// closed form (planes, cylinders, cones, spheres, tori; `None` for others).
pub fn analytic_foot(s: &crate::kernel::Surface, p: Point3) -> Option<(Point3, Vector3)> {
    use crate::kernel::Surface as S;
    let radial = |o: &Point3, a: &Vector3| {
        let d = p - o;
        let h = d.dot(a);
        (d - a * h).try_normalize(1e-12).map(|u| (u, h))
    };
    Some(match s {
        S::Plane(pl) => {
            let n = pl.normal.into_inner();
            (p - n * (p - pl.origin).dot(&n), n)
        }
        S::Cylinder(c) => {
            let a = c.axis.into_inner();
            let (u, h) = radial(&c.origin, &a)?;
            (c.origin + a * h + u * c.radius, u)
        }
        S::Cone(c) => {
            // The generator line in p's half-plane.
            let a = c.axis.into_inner();
            let (u, _) = radial(&c.origin, &a)?;
            let l0 = c.origin + u * c.radius;
            let g = (a + u * c.half_angle.tan()).normalize();
            let (sn, cs) = c.half_angle.sin_cos();
            (l0 + g * (p - l0).dot(&g), u * cs - a * sn)
        }
        S::Sphere(sp) => {
            let u = (p - sp.center).try_normalize(1e-12)?;
            (sp.center + u * sp.radius, u)
        }
        S::Torus(t) => {
            let (u, _) = radial(&t.center, &t.axis.into_inner())?;
            let ring = t.center + u * t.major;
            let w = (p - ring).try_normalize(1e-12)?;
            (ring + w * t.minor, w)
        }
        S::Extrusion(_) => return None,
    })
}

/// A plane as a [`Snap`].
impl Snap for Plane {
    fn foot(&self, p: Point3, _near: Point3) -> Option<(Point3, Vector3)> {
        let n = self.normal.into_inner();
        Some((p - n * (p - self.origin).dot(&n), n))
    }
}

/// Where the ray `o` + t·`d` meets the surface near `q` (a point found on the
/// display triangles), by Newton's method on the distance along the normal;
/// `None` when it does not converge, grazes the surface or ends farther than
/// `reach` from `q`.
pub fn ray_onto(snap: &dyn Snap, o: Point3, d: Vector3, q: Point3, reach: Real) -> Option<Point3> {
    let d = d.try_normalize(1e-12)?;
    // Start on the ray, at q's place along it.
    let mut x = o + d * (q - o).dot(&d);
    for _ in 0..30 {
        let (f, n) = snap.foot(x, q)?;
        let den = d.dot(&n);
        if den.abs() < 1e-3 {
            return None;
        }
        let t = (f - x).dot(&n) / den;
        x += d * t;
        if t.abs() < 1e-12 * (1.0 + x.coords.norm()) {
            break;
        }
    }
    let (f, _) = snap.foot(x, q)?;
    ((f - x).norm() < 1e-7 && (x - q).norm() <= reach).then_some(x)
}

/// The nearest point of `tris`' faces to `p` on the exact surface: the
/// surface's foot when it lies on the faces (near their triangles), else the
/// display point carried onto the surface (the face's boundary is nearest).
pub fn closest_onto(snap: &dyn Snap, tris: &[Tri], p: Point3, q: Point3, reach: Real) -> Point3 {
    if let Some((f, _)) = snap.foot(p, q)
        && closest_on(tris, f).is_some_and(|m| (m - f).norm() <= reach)
    {
        return f;
    }
    match snap.foot(q, q) {
        Some((f, _)) if (f - q).norm() <= reach => f,
        _ => q,
    }
}

/// The point of both surfaces nearest `x` (alternating Newton steps onto the
/// line where their tangent planes meet); `None` where they touch (parallel
/// normals) or it does not converge within `reach` of `x`.
pub fn meet_onto(
    a: &dyn Snap,
    b: &dyn Snap,
    x: Point3,
    near: Point3,
    reach: Real,
) -> Option<Point3> {
    let mut y = x;
    for _ in 0..40 {
        let (fa, na) = a.foot(y, near)?;
        let (fb, nb) = b.foot(y, near)?;
        let (ra, rb) = ((fa - y).dot(&na), (fb - y).dot(&nb));
        let c = na.dot(&nb);
        let det = 1.0 - c * c;
        if det < 1e-8 {
            return None;
        }
        // y + α·na + β·nb on both tangent planes, nearest y.
        let al = (ra - c * rb) / det;
        let be = (rb - c * ra) / det;
        let step = na * al + nb * be;
        y += step;
        if step.norm() < 1e-12 * (1.0 + y.coords.norm()) {
            break;
        }
    }
    let ok = |s: &dyn Snap| s.foot(y, near).is_some_and(|(f, _)| (f - y).norm() < 1e-7);
    (ok(a) && ok(b) && (y - x).norm() <= reach).then_some(y)
}

/// A cubic Bézier span at `t`.
pub fn bezier_at(s: &[Point3], t: Real) -> Point3 {
    let u = 1.0 - t;
    let w = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
    Point3::from(
        s.iter()
            .zip(w)
            .fold(Vector3::zeros(), |acc, (p, w)| acc + p.coords * w),
    )
}

/// Distance from `p` to a span (sampled finely, then the nearest piece).
fn span_distance(span: &[Point3], p: Point3) -> Real {
    let n = 32;
    let pts: Vec<Point3> = (0..=n)
        .map(|k| bezier_at(span, k as Real / n as Real))
        .collect();
    pts.windows(2)
        .map(|w| {
            let (a, b) = (w[0], w[1]);
            let ab = b - a;
            let t = ((p - a).dot(&ab) / ab.norm_squared().max(1e-300)).clamp(0.0, 1.0);
            (a + ab * t - p).norm()
        })
        .fold(Real::INFINITY, Real::min)
}

/// How finely the curves are refined.
#[derive(Clone, Copy, Debug)]
pub struct Refine {
    /// The largest distance the sketch's spline may keep from the exact curve
    /// and surface (mm).
    pub tol: Real,
    /// How far an exact point may lie from the display one (mm).
    pub reach: Real,
    /// The most points of one curve.
    pub cap: usize,
}

impl Refine {
    /// The defaults for a part of `size` (its box's diagonal): 1e-5 × size,
    /// within 1e-5 … 1e-3 mm.
    pub fn for_size(size: Real) -> Self {
        Refine {
            tol: (1e-5 * size).clamp(1e-5, 1e-3),
            reach: (2e-3 * size).max(0.05),
            cap: 1000,
        }
    }
}

/// Points along a curve added until the interpolation spline through them
/// stays within `r.tol` of the curve and of the surface: `at(s)` gives the
/// curve's exact point at parameter `s` (`None` where it has none), `off(x)`
/// how far a point lies from the surface(s). `pts` holds (parameter, point)
/// pairs in order, the ends included.
fn refine_run(
    mut pts: Vec<(Real, Point3)>,
    at: &dyn Fn(Real) -> Option<Point3>,
    off: &dyn Fn(Point3, Point3) -> Real,
    r: Refine,
) -> Vec<Point3> {
    for _ in 0..16 {
        if pts.len() >= r.cap {
            break;
        }
        let ps: Vec<Point3> = pts.iter().map(|x| x.1).collect();
        let spans = crate::part::sketch3d::interpolation_spans(&ps);
        let mut add: Vec<(usize, Real, Point3)> = Vec::new();
        for (i, sp) in spans.iter().enumerate() {
            let (s0, s1) = (pts[i].0, pts[i + 1].0);
            let sm = 0.5 * (s0 + s1);
            let Some(m) = at(sm) else { continue };
            let mut err = span_distance(sp, m);
            for t in [0.25, 0.5, 0.75] {
                err = err.max(off(bezier_at(sp, t), pts[i].1));
            }
            if err > r.tol && (m - pts[i].1).norm() > 1e-9 && (m - pts[i + 1].1).norm() > 1e-9 {
                add.push((i, sm, m));
            }
        }
        if add.is_empty() {
            break;
        }
        for (i, sm, m) in add.into_iter().rev() {
            if pts.len() >= r.cap {
                break;
            }
            pts.insert(i + 1, (sm, m));
        }
    }
    pts.into_iter().map(|x| x.1).collect()
}

/// [`project_onto`] onto the exact surface `snap`, the source curves given as
/// `src(s)`, `s` in 0..1: `n` + 1 points along each to start, then more
/// until the spline through them follows the projected curve within
/// `r.tol`; where a curve leaves the faces, its piece ends at the faces' edge
/// (found by halving). Each projected point is the display triangles' one
/// carried onto the exact surface (see [`ray_onto`], [`closest_onto`]).
pub fn project_exact(
    src: &[&dyn Fn(Real) -> Point3],
    tris: &[Tri],
    how: Projection,
    snap: &dyn Snap,
    n: usize,
    r: Refine,
) -> Vec<Vec<Point3>> {
    let one = |p: Point3| -> Option<Point3> {
        match how {
            Projection::Along(d) => {
                let d = d.try_normalize(1e-12)?;
                let q = ray_hit(tris, p, d, true)?;
                Some(ray_onto(snap, p, d, q, r.reach).unwrap_or(q))
            }
            Projection::Closest => {
                let q = closest_on(tris, p)?;
                Some(closest_onto(snap, tris, p, q, r.reach))
            }
        }
    };
    let off = |x: Point3, near: Point3| match snap.foot(x, near) {
        Some((f, _)) => (f - x).norm(),
        None => Real::INFINITY,
    };
    let n = n.clamp(2, r.cap);
    let mut out = Vec::new();
    for c in src {
        let at = |s: Real| one(c(s));
        let samples: Vec<(Real, Option<Point3>)> = (0..=n)
            .map(|i| {
                let s = i as Real / n as Real;
                (s, at(s))
            })
            .collect();
        // The edge of the faces between a hit `a` and a miss `b`.
        let edge = |a: Real, b: Real| -> Option<(Real, Point3)> {
            let (mut a, mut b) = (a, b);
            let mut got = None;
            for _ in 0..30 {
                let m = 0.5 * (a + b);
                match at(m) {
                    Some(q) => {
                        got = Some((m, q));
                        a = m;
                    }
                    None => b = m,
                }
            }
            got
        };
        let mut run: Vec<(Real, Point3)> = Vec::new();
        let finish = |run: &mut Vec<(Real, Point3)>, out: &mut Vec<Vec<Point3>>| {
            if run.len() >= 2 {
                out.push(refine_run(std::mem::take(run), &at, &off, r));
            }
            run.clear();
        };
        for i in 0..samples.len() {
            match samples[i] {
                (s, Some(q)) => {
                    if run.is_empty()
                        && i > 0
                        && let Some(e) = edge(s, samples[i - 1].0)
                        && (e.1 - q).norm() > 1e-9
                    {
                        run.push(e);
                    }
                    run.push((s, q));
                }
                (s, None) => {
                    if let Some(&(s0, q0)) = run.last()
                        && let Some(e) = edge(s0, s)
                        && (e.1 - q0).norm() > 1e-9
                    {
                        run.push(e);
                    }
                    finish(&mut run, &mut out);
                }
            }
        }
        finish(&mut run, &mut out);
    }
    out
}

/// A polyline of points on both surfaces (from their display triangles)
/// carried onto the exact curve where they meet, then refined until the
/// spline through its points stays within `r.tol` of both: each new point is
/// the span's middle carried onto the curve. Points that cannot be carried
/// keep their place.
pub fn meet_exact(line: &[Point3], a: &dyn Snap, b: &dyn Snap, r: Refine) -> Vec<Point3> {
    let carry = |x: Point3, near: Point3, _: Vector3| meet_onto(a, b, x, near, r.reach);
    let off = |x: Point3, near: Point3, _: Vector3| {
        let d = |s: &dyn Snap| match s.foot(x, near) {
            Some((f, _)) => (f - x).norm(),
            None => Real::INFINITY,
        };
        d(a).max(d(b))
    };
    refine_carried(line, &carry, &off, r)
}

/// How far a point of the display triangles' outline may lie from the exact
/// one: up to half a facet's turn times the radius (~0.3 mm on a Ø20 turned
/// in 96 sectors), so 25 × the reach of a foot point (0.05 × the part's size).
pub fn silhouette_reach(r: Refine) -> Real {
    25.0 * r.reach
}

/// The point of the silhouette seen along `d` near `x` (a point of the
/// display triangles' outline, `t` the outline's direction there): the foot
/// of `x` on the surface, then Newton steps on n·d = 0 along the surface
/// square to the outline (n × t, so the point does not slide along it), the
/// slope taken a small step away. `None` where it does not converge within
/// `reach` of `x` (a plane seen edge-on: n·d is 0 or never changes).
pub fn silhouette_onto(
    snap: &dyn Snap,
    d: Vector3,
    t: Vector3,
    x: Point3,
    near: Point3,
    reach: Real,
) -> Option<Point3> {
    let d = d.try_normalize(1e-12)?;
    let (mut p, mut n) = snap.foot(x, near)?;
    let h = 1e-6 * reach;
    for _ in 0..40 {
        let g = n.dot(&d);
        if g.abs() < 1e-14 {
            break;
        }
        // Square to the outline in the tangent plane; along d's tangential
        // part where the outline's direction is unknown or along the normal.
        let w = n
            .cross(&t)
            .try_normalize(1e-6)
            .or_else(|| (d - n * g).try_normalize(1e-12))?;
        // Searched from the point reached (on the surface): the silhouette
        // may cross into a neighbouring face (a revolve's sectors, a
        // spline's knots), where `near`'s face would hold the foot at its
        // edge.
        let (p1, n1) = snap.foot(p + w * h, p)?;
        let moved = (p1 - p).dot(&w);
        let slope = (n1.dot(&d) - g) / moved;
        if !slope.is_finite() || slope.abs() < 1e-9 / reach {
            return None;
        }
        let s = (-g / slope).clamp(-0.25 * reach, 0.25 * reach);
        let (q, m) = snap.foot(p + w * s, p)?;
        let step = (q - p).norm();
        (p, n) = (q, m);
        if step < 1e-13 * (1.0 + p.coords.norm()) {
            break;
        }
    }
    (n.dot(&d).abs() < 1e-9 && (p - x).norm() <= reach).then_some(p)
}

/// [`silhouette_onto`] for a chain of the display triangles' silhouette:
/// each point carried onto the exact silhouette, then points added until the
/// spline through them stays within `r.tol` of it.
pub fn silhouette_exact(line: &[Point3], snap: &dyn Snap, d: Vector3, r: Refine) -> Vec<Point3> {
    let reach = silhouette_reach(r);
    let carry = |x: Point3, near: Point3, t: Vector3| silhouette_onto(snap, d, t, x, near, reach);
    // How far a point of the spline lies from the silhouette (its carried
    // point; from the surface where it cannot be carried).
    let off = |x: Point3, near: Point3, t: Vector3| match carry(x, near, t) {
        Some(y) => (y - x).norm(),
        None => match snap.foot(x, near) {
            Some((f, _)) => (f - x).norm(),
            None => Real::INFINITY,
        },
    };
    // Refined to half the tolerance: only the spans' middles are measured,
    // and the display outline a curved face starts from changes from build to
    // build (a torus came out 2 % over the full tolerance once).
    let half = Refine {
        tol: 0.5 * r.tol,
        ..r
    };
    refine_carried(line, &carry, &off, half)
}

/// A polyline carried point by point onto an exact curve by
/// `carry(x, near, t)` (`near` a point already on it, or `x` itself; `t`
/// the polyline's direction there), then refined until the spline through
/// its points keeps within `r.tol` of it: each new point is a span's middle
/// carried onto the curve; `off` measures a spline point's distance at a
/// quarter and three quarters. Points that cannot be carried keep their
/// place.
pub fn refine_carried(
    line: &[Point3],
    carry: &dyn Fn(Point3, Point3, Vector3) -> Option<Point3>,
    off: &dyn Fn(Point3, Point3, Vector3) -> Real,
    r: Refine,
) -> Vec<Point3> {
    let n = line.len();
    let tangent = |i: usize| -> Vector3 {
        if n < 2 {
            return Vector3::zeros();
        }
        line[(i + 1).min(n - 1)] - line[i.saturating_sub(1)]
    };
    let mut pts: Vec<(Real, Point3)> = line
        .iter()
        .enumerate()
        .map(|(i, &x)| (i as Real, carry(x, x, tangent(i)).unwrap_or(x)))
        .collect();
    pts.dedup_by(|x, y| (x.1 - y.1).norm() < 1e-9);
    if pts.len() < 2 {
        return pts.into_iter().map(|x| x.1).collect();
    }
    let mut cur = pts;
    for _ in 0..16 {
        if cur.len() >= r.cap {
            break;
        }
        let ps: Vec<Point3> = cur.iter().map(|x| x.1).collect();
        let spans = crate::part::sketch3d::interpolation_spans(&ps);
        let mut add = Vec::new();
        for (i, sp) in spans.iter().enumerate() {
            let t = ps[i + 1] - ps[i];
            let m = bezier_at(sp, 0.5);
            let Some(y) = carry(m, ps[i], t) else {
                continue;
            };
            let mut err = (y - m).norm();
            for u in [0.25, 0.75] {
                err = err.max(off(bezier_at(sp, u), ps[i], t));
            }
            if err > r.tol && (y - ps[i]).norm() > 1e-9 && (y - ps[i + 1]).norm() > 1e-9 {
                add.push((i, 0.5 * (cur[i].0 + cur[i + 1].0), y));
            }
        }
        if add.is_empty() {
            break;
        }
        for (i, s, y) in add.into_iter().rev() {
            if cur.len() >= r.cap {
                break;
            }
            cur.insert(i + 1, (s, y));
        }
    }
    cur.into_iter().map(|x| x.1).collect()
}

/// The largest distance of the interpolation spline through `pts` (sampled
/// `per_span` times a span) from the surface(s) `off` measures.
pub fn spline_off(pts: &[Point3], per_span: usize, off: &dyn Fn(Point3, Point3) -> Real) -> Real {
    let spans = crate::part::sketch3d::interpolation_spans(pts);
    let mut worst: Real = 0.0;
    for (i, sp) in spans.iter().enumerate() {
        for k in 0..=per_span {
            let x = bezier_at(sp, k as Real / per_span as Real);
            worst = worst.max(off(x, pts[i]));
        }
    }
    worst
}

/// Which coordinates an equation curve's three expressions give.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EquationKind {
    /// x(t), y(t), z(t).
    #[default]
    Cartesian,
    /// r(t), θ(t), z(t).
    Cylindrical,
    /// r(t), θ(t), φ(t) (φ from the Z axis).
    Spherical,
}

/// Points of the equation curve: `exprs` (lengths in mm, angles in degrees
/// when bare) for `t` from `t0` to `t1` in `n` steps; `vars` gives the
/// part's parameters.
pub fn equation_points(
    kind: EquationKind,
    exprs: [&str; 3],
    (t0, t1): (Real, Real),
    n: usize,
    vars: &crate::part::expr::Vars<'_>,
) -> Result<Vec<Point3>, String> {
    use crate::part::expr::{Unit, Value, eval};
    use crate::part::units::NONE;
    if !(t0.is_finite() && t1.is_finite() && t1 > t0) {
        return Err("Equation Curve: t max must be greater than t min".into());
    }
    let n = n.clamp(2, 400);
    let units = match kind {
        EquationKind::Cartesian => [Unit::Mm, Unit::Mm, Unit::Mm],
        EquationKind::Cylindrical => [Unit::Mm, Unit::Deg, Unit::Mm],
        EquationKind::Spherical => [Unit::Mm, Unit::Deg, Unit::Deg],
    };
    let mut out = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = t0 + (t1 - t0) * i as Real / n as Real;
        let lookup = |name: &str| {
            if name == "t" {
                Some(Value::Num(t, NONE))
            } else {
                vars(name)
            }
        };
        let mut v = [0.0; 3];
        for k in 0..3 {
            v[k] = eval(exprs[k], units[k], &lookup)
                .map_err(|e| format!("Equation Curve: {}: {e}", ["first", "second", "third"][k]))?
                .0;
        }
        out.push(match kind {
            EquationKind::Cartesian => Point3::new(v[0], v[1], v[2]),
            EquationKind::Cylindrical => Point3::new(v[0] * v[1].cos(), v[0] * v[1].sin(), v[2]),
            EquationKind::Spherical => Point3::new(
                v[0] * v[2].sin() * v[1].cos(),
                v[0] * v[2].sin() * v[1].sin(),
                v[0] * v[2].cos(),
            ),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(z: Real, s: Real) -> Vec<Tri> {
        let p = |x: Real, y: Real| Point3::new(x, y, z);
        vec![
            [p(0.0, 0.0), p(s, 0.0), p(s, s)],
            [p(0.0, 0.0), p(s, s), p(0.0, s)],
        ]
    }

    #[test]
    fn a_plane_cuts_a_square_in_one_line() {
        let t = square(0.0, 10.0);
        let pl = Plane::new(Point3::new(4.0, 0.0, 0.0), Vector3::x(), Vector3::y()).unwrap();
        let segs = plane_section(&t, &pl);
        let lines = chain_segments(&segs, 1e-6);
        assert_eq!(lines.len(), 1);
        assert!(is_straight(&lines[0], 1e-9));
        let len: Real = lines[0].windows(2).map(|w| (w[1] - w[0]).norm()).sum();
        assert!((len - 10.0).abs() < 1e-9, "{len}");
    }

    #[test]
    fn two_crossing_squares_meet_in_a_segment() {
        let a = square(0.0, 10.0);
        // A vertical square through x = 5.
        let p = |y: Real, z: Real| Point3::new(5.0, y, z);
        let b = vec![
            [p(-2.0, -3.0), p(12.0, -3.0), p(12.0, 3.0)],
            [p(-2.0, -3.0), p(12.0, 3.0), p(-2.0, 3.0)],
        ];
        let lines = chain_segments(&mesh_intersection(&a, &b), 1e-6);
        assert_eq!(lines.len(), 1);
        let len: Real = lines[0].windows(2).map(|w| (w[1] - w[0]).norm()).sum();
        assert!((len - 10.0).abs() < 1e-6, "{len}");
    }

    #[test]
    fn faces_meeting_at_an_edge_give_the_edge() {
        let a = square(0.0, 10.0);
        // A wall standing on the square's edge x = 10.
        let p = |y: Real, z: Real| Point3::new(10.0, y, z);
        let b = vec![
            [p(0.0, 0.0), p(10.0, 0.0), p(10.0, 5.0)],
            [p(0.0, 0.0), p(10.0, 5.0), p(0.0, 5.0)],
        ];
        let lines = chain_segments(&mesh_intersection(&a, &b), 1e-6);
        assert_eq!(lines.len(), 1, "{lines:?}");
        let len: Real = lines[0].windows(2).map(|w| (w[1] - w[0]).norm()).sum();
        assert!((len - 10.0).abs() < 1e-6, "{len}");
    }

    #[test]
    fn projection_along_and_to_the_closest_point() {
        let t = square(5.0, 10.0);
        let c = vec![vec![
            Point3::new(1.0, 1.0, 0.0),
            Point3::new(9.0, 1.0, 0.0),
            Point3::new(20.0, 1.0, 0.0),
        ]];
        let along = project_onto(&c, &t, Projection::Along(Vector3::z()));
        assert_eq!(along.len(), 1);
        assert_eq!(along[0].len(), 2);
        assert!((along[0][0].z - 5.0).abs() < 1e-9);
        let near = project_onto(&c, &t, Projection::Closest);
        assert_eq!(near[0].len(), 3);
        assert!((near[0][2] - Point3::new(10.0, 1.0, 5.0)).norm() < 1e-9);
    }

    #[test]
    fn a_cylinder_has_two_silhouette_lines() {
        // A faceted cylinder r 5 along z, 10 long, seen along y.
        let n = 48;
        let mut face = Vec::new();
        for i in 0..n {
            let a0 = std::f64::consts::TAU * i as Real / n as Real;
            let a1 = std::f64::consts::TAU * (i + 1) as Real / n as Real;
            let p = |a: Real, z: Real| Point3::new(5.0 * a.cos(), 5.0 * a.sin(), z);
            let nm = Vector3::new(((a0 + a1) / 2.0).cos(), ((a0 + a1) / 2.0).sin(), 0.0);
            face.push(([p(a0, 0.0), p(a1, 0.0), p(a1, 10.0)], nm));
            face.push(([p(a0, 0.0), p(a1, 10.0), p(a0, 10.0)], nm));
        }
        let lines = chain_segments(&silhouette(&[face], Vector3::y()), 1e-6);
        assert_eq!(lines.len(), 2, "{lines:?}");
        for l in &lines {
            assert!(is_straight(l, 1e-9));
            assert!((l[0].x.abs() - 5.0).abs() < 1e-9, "{l:?}");
        }
    }

    #[test]
    fn equation_curve_of_a_helix() {
        let pts = equation_points(
            EquationKind::Cylindrical,
            ["10", "t * 360", "t * 5"],
            (0.0, 2.0),
            48,
            &|_| None,
        )
        .unwrap();
        assert_eq!(pts.len(), 49);
        assert!(
            (pts[48] - Point3::new(10.0, 0.0, 10.0)).norm() < 1e-9,
            "{:?}",
            pts[48]
        );
        assert!(
            (pts[12] - Point3::new(-10.0, 0.0, 2.5)).norm() < 1e-9,
            "{:?}",
            pts[12]
        );
        assert!(
            equation_points(
                EquationKind::Cartesian,
                ["t", "q", "0"],
                (0.0, 1.0),
                4,
                &|_| None
            )
            .is_err()
        );
        assert!(
            equation_points(
                EquationKind::Cartesian,
                ["t", "0", "0"],
                (1.0, 0.0),
                4,
                &|_| None
            )
            .is_err()
        );
    }

    #[test]
    fn resample_keeps_the_ends() {
        let l = vec![
            Point3::origin(),
            Point3::new(1.0, 0.0, 0.0),
            Point3::new(1.0, 3.0, 0.0),
        ];
        let r = resample(&l, 8);
        assert_eq!(r.len(), 9);
        assert!((r[8] - l[2]).norm() < 1e-12);
        assert!((r[2] - Point3::new(1.0, 0.0, 0.0)).norm() < 1e-12);
    }
}
