//! Recognize Features, stage 2: rounds and chamfers of imported bodies
//! (`docs/spec/7.7b-feature-recognition.md` §3, stage 2).
//!
//! A **round** is a strip of a cylinder (less than a whole turn) or a torus
//! that is tangent to exactly two faces along its long edges (its rails);
//! rounds of the same radius that run into one another tangentially form a
//! chain. A **chamfer** is a four-sided planar strip between two planar
//! faces whose planes meet in a line parallel to the strip, set back from it
//! by little next to the faces' own size. Each chain becomes one item: its
//! faces go into the Delete Face (Heal), which takes them back to the sharp
//! edge, and a Fillet / Chamfer of that edge (two face names + the corner
//! point) makes them again.

use super::*;
use crate::part::blend::{BlendFeature, BlendKind, ChamferMethod, EdgeRef};

/// What a blend is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BlendShape {
    /// A constant-radius round.
    Fillet {
        /// Radius (mm).
        radius: Real,
    },
    /// A chamfer: `d1` on the first face of each edge, `d2` on the second.
    Chamfer {
        /// Setback on the first face (mm).
        d1: Real,
        /// Setback on the second face (mm).
        d2: Real,
    },
}

/// A chain of rounds or chamfers found on an imported body.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundBlend {
    /// The body (persistent name).
    pub body: String,
    /// The blend's faces (what Delete Face removes).
    pub faces: Vec<FaceRef>,
    /// The sharp edges it replaces, on the healed body.
    pub edges: Vec<EdgeRef>,
    /// Round or chamfer and its size.
    pub shape: BlendShape,
    /// Material taken away (an outer edge); else added (an inner corner).
    pub convex: bool,
    /// A chamfer of a whole circle: taken off by a ring (the kernel's
    /// Delete Face does not extend a cylinder over a cone).
    pub ring: Option<BlendRing>,
}

/// The ring a chamfer of a circular edge leaves: the triangle between the
/// sharp corner and the two rims in the plane through the axis, turned a
/// whole turn about it.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendRing {
    /// A point of the axis.
    pub o: Point3,
    /// The axis's direction (unit).
    pub k: Vector3,
    /// `(r, z)` of the corner and of the two rims.
    pub tri: [(Real, Real); 3],
}

impl FoundBlend {
    /// The row's text: `Fillet R3, 4 edges (outer)`.
    pub fn label(&self) -> String {
        let n = self.edges.len();
        let edges = if n == 1 {
            "1 edge".to_owned()
        } else {
            format!("{n} edges")
        };
        let side = if self.convex { "outer" } else { "inner" };
        match self.shape {
            BlendShape::Fillet { radius } => format!("Fillet R{}, {edges} ({side})", num(radius)),
            BlendShape::Chamfer { d1, d2 } if (d1 - d2).abs() < 1e-6 => {
                format!("Chamfer {}, {edges} ({side})", num(d1))
            }
            BlendShape::Chamfer { d1, d2 } => format!(
                "Chamfer {} × {} ({}°), {edges} ({side})",
                num(d1),
                num(d2),
                num(d2.atan2(d1).to_degrees())
            ),
        }
    }

    /// The feature that makes it again (`flip`: a two-distance chamfer's
    /// distances the other way round).
    pub(super) fn feature(&self, flip: bool) -> BlendFeature {
        match self.shape {
            BlendShape::Fillet { radius } => BlendFeature::fillet(self.edges.clone(), radius),
            BlendShape::Chamfer { d1, d2 } => {
                let mut f = BlendFeature::chamfer(self.edges.clone(), d1);
                if (d1 - d2).abs() > 1e-6 {
                    f.kind = BlendKind::Chamfer {
                        method: ChamferMethod::TwoDistances,
                        distance: d1,
                        distance2: d2,
                        angle: std::f64::consts::FRAC_PI_4,
                        flip,
                    };
                }
                f
            }
        }
    }

    /// Whether the distances can go either way round (two distances).
    pub(super) fn can_flip(&self) -> bool {
        matches!(self.shape, BlendShape::Chamfer { d1, d2 } if (d1 - d2).abs() > 1e-6)
    }
}

/// The curve a round's cross-sections are centred on.
#[derive(Clone, Copy, Debug)]
enum Spine {
    /// A cylinder's axis.
    Axis { o: Point3, k: Vector3 },
    /// A torus's centre circle.
    Ring { c: Point3, k: Vector3, major: Real },
}

impl Spine {
    /// The spine's point nearest `p` (the centre of `p`'s cross-section).
    fn centre(&self, p: &Point3) -> Point3 {
        match *self {
            Spine::Axis { o, k } => o + k * (p - o).dot(&k),
            Spine::Ring { c, k, major } => {
                let v = p - c;
                let u = v - k * v.dot(&k);
                match u.try_normalize(1e-12) {
                    Some(u) => c + u * major,
                    None => c,
                }
            }
        }
    }
}

#[derive(Clone, Debug)]
enum Cand {
    Round {
        radius: Real,
        spine: Spine,
        convex: bool,
    },
    Chamfer,
}

/// What one candidate face gives.
#[derive(Clone, Debug)]
struct Strip {
    cand: Cand,
    /// Neighbours along tangent edges that are rounds of the chain (rounds), or
    /// along its end edges (chamfers).
    links: Vec<FaceId>,
    /// The sharp edge's two faces, the corner point and the setbacks (chamfer).
    edge: Result<(FaceId, FaceId, Point3, Real, Real, bool), String>,
    /// A cone strip's ring.
    ring: Option<BlendRing>,
}

const TANGENT: Real = 0.9998; // cos 1.1°

fn mid_of_edge(body: &BRep, e: crate::kernel::EdgeId) -> Option<Point3> {
    let edge = body.edge(e)?;
    let c = body.curve(edge.curve)?;
    Some(c.point_at((edge.range.min + edge.range.max) / 2.0))
}

/// The outward normal of face `g` at a point `p` on it: the plane's, else the
/// normal of its display mesh's vertex nearest `p`.
fn normal_at(body: &BRep, g: FaceId, p: &Point3) -> Option<Vector3> {
    if let Some(pl) = body.face_plane(g)
        && !free_form(body, g)
    {
        return Some(pl.normal.into_inner());
    }
    let m = body.face(g)?.mesh.as_ref()?;
    let i = (0..m.positions.len()).min_by(|&a, &b| {
        (m.positions[a] - p)
            .norm_squared()
            .total_cmp(&(m.positions[b] - p).norm_squared())
    })?;
    m.normals.get(i).map(|n| n.normalize())
}

/// A face whose surface says plane but whose mesh leaves it: a free-form
/// face the kernel gave a placeholder plane.
pub(super) fn free_form(body: &BRep, f: FaceId) -> bool {
    let Some(Surface::Plane(pl)) = surface_of(body, f) else {
        return false;
    };
    let Some(m) = body.face(f).and_then(|x| x.mesh.as_ref()) else {
        return false;
    };
    let size = size_of(body).max(1.0);
    m.positions
        .iter()
        .any(|p| (p - pl.origin).dot(&pl.normal).abs() > 1e-5 * size)
}

impl Ctx<'_> {
    pub(super) fn other_face(&self, e: crate::kernel::EdgeId, f: FaceId) -> Option<FaceId> {
        self.edge_faces.get(&e)?.iter().copied().find(|&g| g != f)
    }

    /// A round's or chamfer's candidate shape, by its surface.
    fn blend_cand(&self, f: FaceId) -> Option<Cand> {
        let surf = surface_of(self.body, f)?;
        let (radius, spine) = match surf {
            Surface::Cylinder(c) => {
                let k = c.axis.into_inner();
                if self.full_turn(f, &c.origin, &k) {
                    return None;
                }
                (c.radius, Spine::Axis { o: c.origin, k })
            }
            Surface::Torus(t) => (
                t.minor,
                Spine::Ring {
                    c: t.center,
                    k: t.axis.into_inner(),
                    major: t.major,
                },
            ),
            Surface::Plane(_) if !free_form(self.body, f) => return Some(Cand::Chamfer),
            _ => return None,
        };
        let m = self.body.face(f)?.mesh.as_ref()?;
        let out: Real = m
            .positions
            .iter()
            .zip(&m.normals)
            .map(|(p, n)| (p - spine.centre(p)).dot(n))
            .sum();
        Some(Cand::Round {
            radius,
            spine,
            convex: out > 0.0,
        })
    }

    /// A round strip: its tangent neighbours split into rounds of the same
    /// size (links) and the two faces it rolls on, then the sharp corner.
    fn round_strip(&self, f: FaceId, radius: Real, spine: Spine, convex: bool) -> Strip {
        let mut links = Vec::new();
        let mut rails: Vec<(FaceId, crate::kernel::EdgeId)> = Vec::new();
        let mut bad: Option<String> = None;
        for e in face_edges(self.body, f) {
            let Some(g) = self.other_face(e, f) else {
                continue;
            };
            let Some(m) = mid_of_edge(self.body, e) else {
                continue;
            };
            let c = spine.centre(&m);
            let Some(mine) = (m - c).try_normalize(1e-12) else {
                continue;
            };
            let mine = if convex { mine } else { -mine };
            let Some(theirs) = normal_at(self.body, g, &m) else {
                continue;
            };
            if mine.dot(&theirs) < TANGENT {
                // An end of the strip; a round of the same size there (two
                // rounds meeting at a corner) belongs to the chain.
                if let Some(Cand::Round {
                    radius: r2,
                    convex: c2,
                    ..
                }) = self.blend_cand(g)
                    && (r2 - radius).abs() < self.tol
                    && c2 == convex
                    && !links.contains(&g)
                {
                    links.push(g);
                }
                continue;
            }
            match self.blend_cand(g) {
                Some(Cand::Round {
                    radius: r2,
                    convex: c2,
                    spine: s2,
                }) => {
                    if (r2 - radius).abs() < self.tol && c2 == convex {
                        if !links.contains(&g) {
                            links.push(g);
                        }
                    } else if rolls_along(&spine, radius, &s2, r2, self.tol) {
                        // A round running along a corner round made before it:
                        // that round is one of its faces.
                        if !rails.iter().any(|(h, _)| *h == g) {
                            rails.push((g, e));
                        }
                    } else if rolls_along(&s2, r2, &spine, radius, self.tol) {
                        // A later round runs along this one: an end.
                    } else {
                        bad.get_or_insert_with(|| {
                            "rounds of different sizes run into one another (the order of the features is not known)".into()
                        });
                    }
                }
                _ => {
                    if matches!(surface_of(self.body, g), Some(Surface::Sphere(_))) {
                        bad.get_or_insert_with(|| {
                            "its rounds end in a corner patch (a sphere where three rounds meet)"
                                .into()
                        });
                    } else if free_form(self.body, g) {
                        bad.get_or_insert_with(|| {
                            "it runs into a free-form blend (a corner patch, a variable round or a setback)"
                                .into()
                        });
                    }
                    if !rails.iter().any(|(h, _)| *h == g) {
                        rails.push((g, e));
                    }
                }
            }
        }
        let edge = match (bad, rails.as_slice()) {
            (Some(b), _) => Err(b),
            (None, [(f1, e1), (f2, e2)]) => self
                .round_corner(*e1, *e2, &spine)
                .map(|x| (*f1, *f2, x, radius, radius, false)),
            (None, []) | (None, [_]) => {
                Err("it is tangent to fewer than two faces (no sharp edge to go back to)".into())
            }
            (None, _) => {
                Err("it is tangent to more than two faces (a corner patch or a setback)".into())
            }
        };
        Strip {
            cand: Cand::Round {
                radius,
                spine,
                convex,
            },
            links,
            edge,
            ring: None,
        }
    }

    /// The sharp corner a round replaces, in the cross-section through the
    /// middle of rail `e1`: where the two faces' tangent planes meet.
    fn round_corner(
        &self,
        e1: crate::kernel::EdgeId,
        e2: crate::kernel::EdgeId,
        spine: &Spine,
    ) -> Result<Point3, String> {
        let p1 = mid_of_edge(self.body, e1).ok_or("a rail has no curve")?;
        let c = spine.centre(&p1);
        // The point of the other rail in the same cross-section.
        let e = self.body.edge(e2).ok_or("a rail has no curve")?;
        let curve = self.body.curve(e.curve).ok_or("a rail has no curve")?;
        let p2 = match (spine, curve) {
            (Spine::Axis { k, .. }, Curve::Line(l)) => {
                let d = l.direction.into_inner();
                if d.cross(k).norm() > 1e-6 {
                    return Err("its rails do not run along it".into());
                }
                l.origin + d * (c - l.origin).dot(&d)
            }
            (Spine::Ring { c: rc, k, .. }, Curve::Circle(ci)) => {
                let u = (c - rc).normalize();
                if ci.normal.cross(k).norm() > 1e-6 {
                    return Err("its rails do not run along it".into());
                }
                ci.center + u * ci.radius
            }
            _ => return Err("its rails do not run along it".into()),
        };
        let (a, b) = (p1 - c, p2 - c);
        let w = a.cross(&b);
        if w.norm() < 1e-9 * a.norm() * b.norm() {
            return Err("its two faces are parallel (a full round)".into());
        }
        let (n1, n2) = (a.normalize(), b.normalize());
        corner(&n1, &p1, &n2, &p2, &w.normalize(), &c)
    }

    /// A chamfer strip: a planar face with four straight edges, two of them
    /// parallel, between two planar faces whose planes meet beyond it.
    fn chamfer_strip(&self, f: FaceId) -> Option<Strip> {
        let face = self.body.face(f)?;
        if !face.inner.is_empty() || face.outer.coedges.len() != 4 {
            return None;
        }
        let pf = self.body.face_plane(f)?;
        let np = pf.normal.into_inner();
        let es: Vec<_> = face.outer.coedges.iter().map(|c| c.edge).collect();
        let line = |e: crate::kernel::EdgeId| match self.body.curve(self.body.edge(e)?.curve)? {
            Curve::Line(l) => Some(l.clone()),
            _ => None,
        };
        let lines: Vec<_> = es.iter().map(|&e| line(e)).collect::<Option<Vec<_>>>()?;
        for (i, j) in [(0, 2), (1, 3)] {
            let (la, lc) = (&lines[i], &lines[j]);
            let d = la.direction.into_inner();
            if d.cross(&lc.direction).norm() > 1e-6 {
                continue;
            }
            let (Some(ga), Some(gc)) = (self.other_face(es[i], f), self.other_face(es[j], f))
            else {
                continue;
            };
            let (Some(pa), Some(pc)) = (self.body.face_plane(ga), self.body.face_plane(gc)) else {
                continue;
            };
            if free_form(self.body, ga) || free_form(self.body, gc) {
                continue;
            }
            let (na, nc) = (pa.normal.into_inner(), pc.normal.into_inner());
            // Not tangent to the strip, not parallel to each other.
            if na.dot(&np) > 0.9986 || nc.dot(&np) > 0.9986 || na.cross(&nc).norm() < 1e-3 {
                continue;
            }
            let (ma, mc) = (
                mid_of_edge(self.body, es[i])?,
                mid_of_edge(self.body, es[j])?,
            );
            let mid = Point3::from((ma.coords + mc.coords) / 2.0);
            let Ok(x) = corner(&na, &ma, &nc, &mc, &d, &mid) else {
                continue;
            };
            // Setbacks: from the corner to each rail, square to it.
            let off = |p: &Point3| {
                let v = p - x;
                (v - d * v.dot(&d)).norm()
            };
            let (da, dc) = (off(&ma), off(&mc));
            if da < self.tol || dc < self.tol {
                continue;
            }
            // Small next to the faces it cuts into (a hexagon's side is no chamfer).
            let reach = |g: FaceId, n: &Vector3, from: &Point3| -> Real {
                let across = n.cross(&d);
                let Some(m) = self.body.face(g).and_then(|x| x.mesh.as_ref()) else {
                    return 0.0;
                };
                m.positions
                    .iter()
                    .map(|p| (p - from).dot(&across).abs())
                    .fold(0.0, Real::max)
            };
            if da > 0.5 * reach(ga, &na, &ma) || dc > 0.5 * reach(gc, &nc, &mc) {
                continue;
            }
            let convex = (x - mid).dot(&np) > 0.0;
            let links = [es[(i + 1) % 4], es[(j + 1) % 4]]
                .iter()
                .filter_map(|&e| self.other_face(e, f))
                .collect();
            return Some(Strip {
                cand: Cand::Chamfer,
                links,
                edge: Ok((ga, gc, x, da, dc, convex)),
                ring: None,
            });
        }
        None
    }
}

/// Whether a torus round (`ring`, minor radius `minor`) rolls round a
/// corner round of another size (`axis`, radius `r`): the torus's centre
/// circle about the cylinder's axis, as far from its wall as the torus's
/// own radius (the floor round of a pocket round its corner radius).
fn rolls_along(ring: &Spine, minor: Real, axis: &Spine, r: Real, tol: Real) -> bool {
    let (Spine::Ring { c, k, major }, Spine::Axis { o, k: ka }) = (ring, axis) else {
        return false;
    };
    let off = (c - o) - ka * (c - o).dot(ka);
    k.cross(ka).norm() < 1e-6 && off.norm() < tol && ((r - major).abs() - minor).abs() < tol
}

impl Ctx<'_> {
    /// A chamfer of a circular edge: a strip of a cone between two coaxial
    /// circles, with a plane square to their axis across one and a cylinder
    /// about it across the other (read from the display triangles: the
    /// kernel may give a cone without its surface).
    fn cone_strip(&self, f: FaceId) -> Option<Strip> {
        let body = self.body;
        let tol = (self.tol * 10.0).max(1e-4);
        let mut circles: Vec<(crate::kernel::EdgeId, Point3, Vector3, Real)> = Vec::new();
        let mut ends: Vec<crate::kernel::EdgeId> = Vec::new();
        for e in face_edges(body, f) {
            match body.curve(body.edge(e)?.curve)? {
                Curve::Circle(c) => circles.push((e, c.center, c.normal.into_inner(), c.radius)),
                Curve::Line(_) => ends.push(e),
                _ => return None,
            }
        }
        let (_, o, k, _) = *circles.first()?;
        let rz = |p: &Point3| {
            let v = p - o;
            let z = v.dot(&k);
            ((v - k * z).norm(), z)
        };
        // The two rims, each with the face across it.
        let mut rims: Vec<((Real, Real), FaceId, crate::kernel::EdgeId)> = Vec::new();
        for &(e, c, n, r) in &circles {
            let (off, z) = rz(&c);
            if n.cross(&k).norm() > 1e-6 || off > tol {
                return None;
            }
            let g = self.other_face(e, f)?;
            match rims
                .iter()
                .find(|x| (x.0.0 - r).abs() < tol && (x.0.1 - z).abs() < tol)
            {
                Some(x) if x.1 != g => return None,
                Some(_) => {}
                None => rims.push(((r, z), g, e)),
            }
        }
        let [a, b] = rims.as_slice() else {
            return None;
        };
        let ((ra, za), (rb, zb)) = (a.0, b.0);
        if (ra - rb).abs() < tol || (za - zb).abs() < tol {
            return None;
        }
        // Its section is straight between them.
        let m = body.face(f)?.mesh.as_ref()?;
        let len = ((ra - rb).powi(2) + (za - zb).powi(2)).sqrt();
        let straight = m.positions.iter().all(|p| {
            let (r, z) = rz(p);
            ((rb - ra) * (z - za) - (zb - za) * (r - ra)).abs() / len < tol
        });
        if !straight {
            return None;
        }
        // Across one rim a plane square to the axis, across the other a
        // cylinder about it; the corner is where they meet.
        let square = |g: FaceId| {
            self.flat(g)
                .is_some_and(|pl| pl.normal.cross(&k).norm() < 1e-6)
        };
        let round = |g: FaceId| match surface_of(body, g) {
            Some(Surface::Cylinder(c)) => {
                let (off, _) = rz(&c.origin);
                c.axis.cross(&k).norm() < 1e-6 && off < tol
            }
            _ => false,
        };
        let (plane, cyl) = if square(a.1) && round(b.1) {
            (a, b)
        } else if square(b.1) && round(a.1) {
            (b, a)
        } else {
            return None;
        };
        let (rc, zp) = (cyl.0.0, plane.0.1);
        let (dp, dc) = ((plane.0.0 - rc).abs(), (cyl.0.1 - zp).abs());
        // Small next to the faces it cuts into.
        let reach = |g: FaceId, along_r: bool| -> Real {
            let Some(m) = body.face(g).and_then(|x| x.mesh.as_ref()) else {
                return 0.0;
            };
            let v: Vec<Real> = m
                .positions
                .iter()
                .map(|p| {
                    let (r, z) = rz(p);
                    if along_r { r } else { z }
                })
                .collect();
            let (lo, hi) = min_max(&v);
            hi - lo
        };
        if dp < self.tol
            || dc < self.tol
            || dp > 0.5 * reach(plane.1, true).max(rc)
            || dc > 0.5 * reach(cyl.1, false)
        {
            return None;
        }
        // The corner on the sharp circle, at the middle of a rim edge.
        let q = mid_of_edge(body, cyl.2)?;
        let u = {
            let v = q - o;
            (v - k * v.dot(&k)).try_normalize(1e-12)?
        };
        let x = o + k * zp + u * rc;
        // Outer edge: the corner lies outside, along the faces' normals.
        let out: Real = m
            .positions
            .iter()
            .zip(&m.normals)
            .map(|(p, n)| {
                let v = p - o;
                let w = (v - k * v.dot(&k)).try_normalize(1e-12).unwrap_or(u);
                (o + k * zp + w * rc - p).dot(n)
            })
            .sum();
        let links = ends.iter().filter_map(|&e| self.other_face(e, f)).collect();
        Some(Strip {
            cand: Cand::Chamfer,
            links,
            edge: Ok((plane.1, cyl.1, x, dp, dc, out > 0.0)),
            ring: Some(BlendRing {
                o,
                k,
                tri: [(rc, zp), plane.0, cyl.0],
            }),
        })
    }
}

/// The point where the plane through `p1` square to `n1`, the one through
/// `p2` square to `n2` and the one through `c` square to `w` meet.
fn corner(
    n1: &Vector3,
    p1: &Point3,
    n2: &Vector3,
    p2: &Point3,
    w: &Vector3,
    c: &Point3,
) -> Result<Point3, String> {
    let m = nalgebra::Matrix3::from_rows(&[n1.transpose(), n2.transpose(), w.transpose()]);
    let r = Vector3::new(n1.dot(&p1.coords), n2.dot(&p2.coords), w.dot(&c.coords));
    m.lu()
        .solve(&r)
        .map(Point3::from)
        .ok_or_else(|| "its two faces are parallel (a full round)".to_owned())
}

/// Finds the rounds and chamfers of the imported faces (`imported`), apart
/// from the holes' faces (`taken`), into `found`.
pub(super) fn find_blends(
    ctx: &Ctx,
    imported: &dyn Fn(FaceId) -> bool,
    taken: &HashSet<FaceId>,
    found: &mut Found,
) {
    let body = ctx.body;
    let mut faces: Vec<FaceId> = ctx.solid_of.keys().copied().collect();
    faces.sort();
    let mut strips: HashMap<FaceId, Strip> = HashMap::new();
    for &f in &faces {
        if taken.contains(&f) || !imported(f) {
            continue;
        }
        let strip = match ctx.blend_cand(f) {
            Some(Cand::Round {
                radius,
                spine,
                convex,
            }) => Some(ctx.round_strip(f, radius, spine, convex)),
            Some(Cand::Chamfer) => ctx.chamfer_strip(f),
            None => ctx.cone_strip(f),
        };
        if let Some(s) = strip {
            strips.insert(f, s);
        }
    }
    // Free-form faces tangent to two faces: variable rounds, not recognised yet.
    for &f in &faces {
        if taken.contains(&f) || !imported(f) || !free_form(body, f) {
            continue;
        }
        let tangent: Vec<FaceId> = face_edges(body, f)
            .into_iter()
            .filter_map(|e| {
                let (g, m) = (ctx.other_face(e, f)?, mid_of_edge(body, e)?);
                let (a, b) = (normal_at(body, f, &m)?, normal_at(body, g, &m)?);
                (a.dot(&b) > TANGENT).then_some(g)
            })
            .collect();
        let rounds = tangent
            .iter()
            .filter(|&&g| matches!(ctx.blend_cand(g), Some(Cand::Round { .. })))
            .count();
        let reason = if rounds >= 2 {
            "a corner patch where rounds meet (not recognised yet)"
        } else {
            "a round of varying radius or a free-form blend (not recognised yet)"
        };
        if tangent.len() >= 2
            && let Some(r) = face_ref(body, f)
        {
            found.left.push(LeftAlone {
                at: Point3::from(r.hint),
                faces: vec![r],
                reason: reason.into(),
            });
        }
    }
    // Chains: strips of one kind and size joined through their links.
    let same = |a: &Strip, b: &Strip| match (&a.cand, &b.cand, &a.edge, &b.edge) {
        (
            Cand::Round {
                radius: r1,
                convex: c1,
                ..
            },
            Cand::Round {
                radius: r2,
                convex: c2,
                ..
            },
            _,
            _,
        ) => (r1 - r2).abs() < ctx.tol && c1 == c2,
        (Cand::Chamfer, Cand::Chamfer, Ok(x), Ok(y)) => {
            // Equal setbacks either way round, the same side.
            let (a1, a2, b1, b2) = (x.3, x.4, y.3, y.4);
            x.5 == y.5
                && (((a1 - b1).abs() < ctx.tol && (a2 - b2).abs() < ctx.tol)
                    || ((a1 - b2).abs() < ctx.tol && (a2 - b1).abs() < ctx.tol))
                && (a1 - a2).abs() < ctx.tol
        }
        _ => false,
    };
    let mut done: HashSet<FaceId> = HashSet::new();
    let mut keys: Vec<FaceId> = strips.keys().copied().collect();
    keys.sort();
    for f in keys {
        if done.contains(&f) {
            continue;
        }
        let mut chain = vec![f];
        done.insert(f);
        let mut i = 0;
        while i < chain.len() {
            let s = &strips[&chain[i]];
            for g in &s.links {
                if !done.contains(g)
                    && let Some(t) = strips.get(g)
                    && same(s, t)
                {
                    done.insert(*g);
                    chain.push(*g);
                }
            }
            i += 1;
        }
        let refs: Vec<FaceRef> = chain.iter().filter_map(|&g| face_ref(body, g)).collect();
        let at = refs
            .first()
            .map_or(Point3::origin(), |r| Point3::from(r.hint));
        let first = &strips[&chain[0]];
        if let Some(e) = chain.iter().find_map(|g| strips[g].edge.as_ref().err()) {
            found.left.push(LeftAlone {
                faces: refs,
                at,
                reason: e.clone(),
            });
            continue;
        }
        let mut edges: Vec<EdgeRef> = Vec::new();
        let mut convex = false;
        let mut sizes = (0.0, 0.0);
        let mut ok = true;
        for g in &chain {
            let Ok((f1, f2, x, d1, d2, cx)) = &strips[g].edge else {
                continue;
            };
            let (Some(a), Some(b)) = (face_ref(body, *f1), face_ref(body, *f2)) else {
                ok = false;
                break;
            };
            if !edges
                .iter()
                .any(|e| e.faces.contains(&a.face) && e.faces.contains(&b.face))
            {
                edges.push(EdgeRef {
                    faces: [a.face, b.face],
                    hint: [x.x, x.y, x.z],
                });
            }
            convex = *cx;
            sizes = (*d1, *d2);
        }
        if !ok || edges.is_empty() {
            continue;
        }
        let (shape, convex) = match first.cand {
            Cand::Round { radius, convex, .. } => (BlendShape::Fillet { radius }, convex),
            Cand::Chamfer => (
                BlendShape::Chamfer {
                    d1: sizes.0,
                    d2: sizes.1,
                },
                convex,
            ),
        };
        let solid = ctx.solid_of[&chain[0]];
        // A ring only when every strip is a piece of the same cone.
        let ring = strips[&chain[0]].ring.clone().filter(|r| {
            chain.iter().all(|g| {
                strips[g].ring.as_ref().is_some_and(|x| {
                    (x.o - r.o).cross(&r.k).norm() < ctx.tol
                        && x.k.cross(&r.k).norm() < 1e-6
                        && (0..3).all(|i| {
                            let z = (x.o - r.o).dot(&r.k) * x.k.dot(&r.k);
                            (x.tri[i].0 - r.tri[i].0).abs() < ctx.tol
                                && (x.tri[i].1 * x.k.dot(&r.k) + z - r.tri[i].1).abs() < ctx.tol
                        })
                })
            })
        });
        found.blends.push(FoundBlend {
            body: body
                .solid(solid)
                .and_then(|s| s.name.clone())
                .unwrap_or_default(),
            faces: refs,
            edges,
            shape,
            convex,
            ring,
        });
    }
}
