//! Recognize Relationships (`docs/spec/7.7c-assembly-recognition.md`): an
//! imported assembly comes in placed, without relationships. This finds where
//! its components touch or share an axis and proposes the relationships that
//! hold them there, GUI-free:
//!
//! - **Insert**: two coaxial round edges whose planar faces rest on each other
//!   (a pin's shoulder on a plate's hole rim, two plates' holes in line);
//! - **Mate of axes**: a round face inside a coaxial hole (a pin in a hole, a
//!   shaft in a bearing);
//! - **Mate**: planar faces resting on each other (normals opposed, touching
//!   over an area);
//! - **Flush**: planar faces in one plane, facing the same way, of components
//!   that touch.
//!
//! Every pair belongs to its component farther from the grounded ones. A
//! component keeps only relationships that take away degrees of freedom the
//! ones before left (the solver's own DOF analysis, its partners held), so
//! nothing is over-constrained (the components are related in order), and
//! only relationships the solve meets without moving anything further than the
//! tolerance. Faces are named by their persistent names (rule 2).

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};

use super::relation::{self, Constraint, ConstraintKind, Geom, GeomRef};
use super::solve;
use super::tree::{self, Linked};
use crate::document::{AssemblyDocument, DocRef, Project};
use crate::kernel::{
    BRep, Curve, Point3, Real, Sense, Surface, TessellationOptions, Transform3, Vector3,
};
use crate::part::EdgeRef;

/// Two directions are parallel when their cross product is below this.
const ANGLE: Real = 1e-3;
/// At most this many candidates are tried per pair of components.
const PER_PAIR: usize = 32;

/// What to look for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    /// Distances (mm) below this count as touching or on one axis.
    pub tolerance: Real,
    /// Propose Insert.
    pub insert: bool,
    /// Propose Mate of axes.
    pub axes: bool,
    /// Propose Mate of planes.
    pub planes: bool,
    /// Propose Flush.
    pub flush: bool,
    /// Propose Tangent (a round face lying on a plane, round faces side by side).
    pub tangent: bool,
    /// Propose joints instead: an Insert becomes a Rotational joint, a Mate of axes a
    /// Cylindrical one, a Mate of planes a Planar one; Flush is not proposed (no joint holds
    /// it), Tangent stays a relationship.
    pub joints: bool,
    /// Ground the first component when none is grounded.
    pub ground: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            tolerance: 0.01,
            insert: true,
            axes: true,
            planes: true,
            flush: true,
            tangent: true,
            joints: false,
            ground: true,
        }
    }
}

/// One proposed relationship.
#[derive(Clone, Debug, PartialEq)]
pub struct Proposal {
    /// The relationship (no id, no name yet; value 0).
    pub constraint: Constraint,
    /// Its two components (first-level occurrences): the held one, the moved one.
    pub pair: [u32; 2],
    /// What it holds, for the list (`Pin:1 in Plate:1, Ø8`).
    pub text: String,
}

/// What [`recognize`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recognition {
    /// Proposed relationships, pair by pair.
    pub proposals: Vec<Proposal>,
    /// The component to ground (none was grounded), if any.
    pub ground: Option<u32>,
    /// Pairs of components that touch.
    pub pairs: usize,
    /// Each related component and the degrees of freedom the proposals leave
    /// it, the components it is related to held.
    pub dof: Vec<(u32, usize)>,
    /// What could not be proposed.
    pub warnings: Vec<String>,
}

#[derive(Clone, Copy, Debug)]
enum Shape {
    Plane {
        p: Point3,
        n: Vector3,
    },
    Cylinder {
        p: Point3,
        d: Vector3,
        r: Real,
        hole: bool,
        /// Extent along `d` from `p`.
        lo: Real,
        hi: Real,
    },
}

impl Shape {
    fn moved(self, t: &Transform3) -> Shape {
        match self {
            Shape::Plane { p, n } => Shape::Plane { p: t * p, n: t * n },
            Shape::Cylinder {
                p,
                d,
                r,
                hole,
                lo,
                hi,
            } => Shape::Cylinder {
                p: t * p,
                d: t * d,
                r,
                hole,
                lo,
                hi,
            },
        }
    }
}

#[derive(Clone, Debug)]
struct PFace {
    name: String,
    /// A point of the face (part coordinates) to name the piece.
    hint: Point3,
    shape: Shape,
    tris: Vec<[Point3; 3]>,
    area: Real,
}

#[derive(Clone, Debug)]
struct Rim {
    edge: EdgeRef,
    c: Point3,
    /// Outward normal of its planar face.
    n: Vector3,
    r: Real,
    plane: String,
}

/// A part's planar and cylindrical faces and round rims (part coordinates).
#[derive(Clone, Debug, Default)]
struct PartGeom {
    faces: Vec<PFace>,
    rims: Vec<Rim>,
}

fn part_geom(body: &BRep) -> PartGeom {
    let opts = TessellationOptions::default();
    let mut out = PartGeom::default();
    for (fid, face) in body.faces() {
        let Some(name) = face.name.clone() else {
            continue;
        };
        let mesh = match &face.mesh {
            Some(m) => (**m).clone(),
            None => match body.face_mesh(fid, &opts) {
                Ok(m) => m,
                Err(_) => continue,
            },
        };
        let tris: Vec<[Point3; 3]> = mesh
            .triangles
            .iter()
            .map(|t| t.map(|i| mesh.positions[i as usize]))
            .collect();
        let area: Real = tris
            .iter()
            .map(|[a, b, c]| (b - a).cross(&(c - a)).norm() / 2.0)
            .sum();
        let Some(hint) = tris
            .iter()
            .max_by(|x, y| {
                let ax = (x[1] - x[0]).cross(&(x[2] - x[0])).norm();
                let ay = (y[1] - y[0]).cross(&(y[2] - y[0])).norm();
                ax.total_cmp(&ay)
            })
            .map(|[a, b, c]| Point3::from((a.coords + b.coords + c.coords) / 3.0))
        else {
            continue;
        };
        let sign = match face.sense {
            Sense::Same => 1.0,
            Sense::Reversed => -1.0,
        };
        let shape = match body.surface(face.facet_of.unwrap_or(face.surface)) {
            Some(Surface::Plane(pl)) if face.facet_of.is_none() => Shape::Plane {
                p: pl.origin,
                n: pl.normal.into_inner() * sign,
            },
            Some(Surface::Cylinder(c)) => {
                let d = c.axis.into_inner();
                let radial = |q: &Point3| {
                    let v = q - c.origin;
                    v - d * v.dot(&d)
                };
                let out_side: Real = mesh
                    .positions
                    .iter()
                    .zip(&mesh.normals)
                    .map(|(q, n)| n.dot(&radial(q)))
                    .sum();
                let along = mesh.positions.iter().map(|q| (q - c.origin).dot(&d));
                let lo = along.clone().fold(Real::INFINITY, Real::min);
                let hi = along.fold(Real::NEG_INFINITY, Real::max);
                Shape::Cylinder {
                    p: c.origin,
                    d,
                    r: c.radius,
                    hole: out_side < 0.0,
                    lo,
                    hi,
                }
            }
            _ => continue,
        };
        // Pieces of one name (a cylinder in halves) are one face.
        if let Some(f) = out.faces.iter_mut().find(|f| f.name == name) {
            match (&mut f.shape, shape) {
                (Shape::Cylinder { lo, hi, .. }, Shape::Cylinder { lo: l, hi: h, .. }) => {
                    *lo = lo.min(l);
                    *hi = hi.max(h);
                }
                (Shape::Plane { .. }, Shape::Plane { .. }) => {}
                _ => continue,
            }
            f.tris.extend(tris);
            f.area += area;
            continue;
        }
        out.faces.push(PFace {
            name,
            hint,
            shape,
            tris,
            area,
        });
    }
    for (eid, e) in body.edges() {
        let Some(Curve::Circle(c)) = body.curve(e.curve) else {
            continue;
        };
        let names: Vec<String> = body
            .edge_faces(eid)
            .iter()
            .filter_map(|f| body.face(*f)?.name.clone())
            .collect();
        let face = |n: &String| out.faces.iter().find(|f| &f.name == n);
        let plane = names.iter().filter_map(face).find_map(|f| match f.shape {
            Shape::Plane { n, .. } => Some((f.name.clone(), n)),
            Shape::Cylinder { .. } => None,
        });
        let round = names
            .iter()
            .filter_map(face)
            .any(|f| matches!(f.shape, Shape::Cylinder { r, .. } if (r - c.radius).abs() < 1e-6 * r.max(1.0)));
        let (Some((plane, n)), true) = (plane, round) else {
            continue;
        };
        let Some(edge) = crate::part::blend::edge_ref(body, eid) else {
            continue;
        };
        if out.rims.iter().any(|r| r.edge.faces == edge.faces) {
            continue;
        }
        out.rims.push(Rim {
            edge,
            c: c.center,
            n,
            r: c.radius,
            plane,
        });
    }
    out
}

/// A part placed: its geometry in the top assembly's coordinates.
struct Placed {
    /// First-level occurrence.
    top: u32,
    /// Occurrence ids below it (`GeomRef::sub`).
    sub: Vec<u32>,
    name: String,
    faces: Vec<(usize, Shape, Vec<[Point3; 3]>)>,
    rims: Vec<(usize, Point3, Vector3)>,
    geom: std::rc::Rc<PartGeom>,
    lo: Point3,
    hi: Point3,
}

fn placed(
    top: u32,
    sub: Vec<u32>,
    name: String,
    geom: std::rc::Rc<PartGeom>,
    t: &Transform3,
) -> Placed {
    let mut lo = Point3::new(Real::INFINITY, Real::INFINITY, Real::INFINITY);
    let mut hi = Point3::new(Real::NEG_INFINITY, Real::NEG_INFINITY, Real::NEG_INFINITY);
    let faces = geom
        .faces
        .iter()
        .enumerate()
        .map(|(k, f)| {
            let tris: Vec<[Point3; 3]> = f.tris.iter().map(|tr| tr.map(|q| t * q)).collect();
            for q in tris.iter().flatten() {
                lo = lo.inf(q);
                hi = hi.sup(q);
            }
            (k, f.shape.moved(t), tris)
        })
        .collect();
    let rims = geom
        .rims
        .iter()
        .enumerate()
        .map(|(k, r)| (k, t * r.c, t * r.n))
        .collect();
    Placed {
        top,
        sub,
        name,
        faces,
        rims,
        geom,
        lo,
        hi,
    }
}

fn boxes_meet(a: &Placed, b: &Placed, tol: Real) -> bool {
    (0..3).all(|k| a.lo[k] <= b.hi[k] + tol && b.lo[k] <= a.hi[k] + tol)
}

/// An orthonormal basis of the plane square to `n`.
fn basis(n: &Vector3) -> (Vector3, Vector3) {
    let u = if n.x.abs() < 0.9 {
        Vector3::x()
    } else {
        Vector3::y()
    };
    let u = (u - n * n.dot(&u)).normalize();
    (u, n.cross(&u))
}

type P2 = [Real; 2];

/// Whether two triangles of one plane overlap by more than `eps` (separating
/// axes over their edge normals).
fn tris_overlap(a: &[P2; 3], b: &[P2; 3], eps: Real) -> bool {
    for t in [a, b] {
        for k in 0..3 {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            let n = [q[1] - p[1], p[0] - q[0]];
            let len = (n[0] * n[0] + n[1] * n[1]).sqrt();
            if len < 1e-12 {
                continue;
            }
            let proj = |x: &P2| (x[0] * n[0] + x[1] * n[1]) / len;
            let (mut a0, mut a1) = (Real::INFINITY, Real::NEG_INFINITY);
            for x in a {
                a0 = a0.min(proj(x));
                a1 = a1.max(proj(x));
            }
            let (mut b0, mut b1) = (Real::INFINITY, Real::NEG_INFINITY);
            for x in b {
                b0 = b0.min(proj(x));
                b1 = b1.max(proj(x));
            }
            if a1.min(b1) - a0.max(b0) <= eps {
                return false;
            }
        }
    }
    true
}

/// Whether two coplanar faces (normal `n`) overlap over an area.
fn faces_overlap(a: &[[Point3; 3]], b: &[[Point3; 3]], n: &Vector3, eps: Real) -> bool {
    let (u, v) = basis(n);
    let flat = |t: &[Point3; 3]| t.map(|q| [q.coords.dot(&u), q.coords.dot(&v)]);
    let bound = |t: &[P2; 3]| {
        let mut lo = [Real::INFINITY; 2];
        let mut hi = [Real::NEG_INFINITY; 2];
        for q in t {
            for k in 0..2 {
                lo[k] = lo[k].min(q[k]);
                hi[k] = hi[k].max(q[k]);
            }
        }
        (lo, hi)
    };
    let fa: Vec<([P2; 3], (P2, P2))> = a.iter().map(flat).map(|t| (t, bound(&t))).collect();
    let fb: Vec<([P2; 3], (P2, P2))> = b.iter().map(flat).map(|t| (t, bound(&t))).collect();
    fa.iter().any(|(ta, (la, ha))| {
        fb.iter().any(|(tb, (lb, hb))| {
            (0..2).all(|k| la[k] < hb[k] - eps && lb[k] < ha[k] - eps) && tris_overlap(ta, tb, eps)
        })
    })
}

/// Whether some point of the segment `a`..`b` lies on the plane face `tris` (normal `n`).
fn segment_on_face(tris: &[[Point3; 3]], n: &Vector3, a: Point3, b: Point3, eps: Real) -> bool {
    let (u, v) = basis(n);
    let flat = |q: &Point3| [q.coords.dot(&u), q.coords.dot(&v)];
    let inside = |t: &[P2; 3], x: P2| {
        let side = |p: P2, q: P2| (q[0] - p[0]) * (x[1] - p[1]) - (q[1] - p[1]) * (x[0] - p[0]);
        let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
        let scale = ((t[1][0] - t[0][0]).abs() + (t[1][1] - t[0][1]).abs()).max(1e-9);
        let e = eps * scale;
        s.iter().all(|&k| k >= -e) || s.iter().all(|&k| k <= e)
    };
    let flat_tris: Vec<[P2; 3]> = tris.iter().map(|t| t.map(|q| flat(&q))).collect();
    (0..=16).any(|k| {
        let x = flat(&(a + (b - a) * (k as Real / 16.0)));
        flat_tris.iter().any(|t| inside(t, x))
    })
}

/// Tangent candidates between parts `a` (held) and `b` (moved): a round face of either lying
/// on a plane of the other along a line, and round faces side by side along a stretch.
fn tangents(a: &Placed, b: &Placed, tol: Real, out: &mut Vec<Candidate>) {
    // (round side, plane side, round is b)
    for (round, flat, round_is_b) in [(a, b, false), (b, a, true)] {
        for (kr, sr, _) in &round.faces {
            let Shape::Cylinder {
                p: q,
                d,
                r,
                hole: false,
                lo,
                hi,
            } = *sr
            else {
                continue;
            };
            for (kp, sp, tp) in &flat.faces {
                let Shape::Plane { p, n } = *sp else {
                    continue;
                };
                if n.dot(&d).abs() >= ANGLE || (n.dot(&(q - p)) - r).abs() >= tol {
                    continue;
                }
                // The contact line, from end to end of the round face.
                let foot = q - n * r;
                if !segment_on_face(tp, &n, foot + d * lo, foot + d * hi, tol) {
                    continue;
                }
                let (fa, fb) = if round_is_b {
                    (face_ref(a, *kp), face_ref(b, *kr))
                } else {
                    (face_ref(a, *kr), face_ref(b, *kp))
                };
                out.push(Candidate {
                    rank: (2, 0.0),
                    c: Constraint::new(ConstraintKind::Tangent, fa, fb),
                    text: format!(
                        "{} on {}, tangent, Ø{}",
                        round.name,
                        flat.name,
                        num(2.0 * r)
                    ),
                });
            }
        }
    }
    for (ka, sa, _) in &a.faces {
        let Shape::Cylinder {
            p: pa,
            d: da,
            r: ra,
            hole: false,
            lo: la,
            hi: ha,
        } = *sa
        else {
            continue;
        };
        for (kb, sb, _) in &b.faces {
            let Shape::Cylinder {
                p: pb,
                d: db,
                r: rb,
                hole: false,
                lo: lb,
                hi: hb,
            } = *sb
            else {
                continue;
            };
            if da.cross(&db).norm() >= ANGLE {
                continue;
            }
            let w = pb - pa;
            let off = (w - da * w.dot(&da)).norm();
            if (off - (ra + rb)).abs() >= tol {
                continue;
            }
            // Their stretches along the axis overlap by more than the tolerance.
            let s = da.dot(&db).signum();
            let base = w.dot(&da);
            let (x, y) = (base + s * lb, base + s * hb);
            if la.max(x.min(y)) > ha.min(x.max(y)) - tol {
                continue;
            }
            out.push(Candidate {
                rank: (2, 0.0),
                c: Constraint::new(ConstraintKind::Tangent, face_ref(a, *ka), face_ref(b, *kb)),
                text: format!("{} beside {}, tangent", b.name, a.name),
            });
        }
    }
}

/// A candidate with its order of preference (smaller first).
struct Candidate {
    rank: (u8, Real),
    c: Constraint,
    text: String,
}

fn face_ref(p: &Placed, k: usize) -> GeomRef {
    let f = &p.geom.faces[k];
    GeomRef::Face {
        occurrence: p.top,
        sub: p.sub.clone(),
        name: f.name.clone(),
        hint: [f.hint.x, f.hint.y, f.hint.z],
    }
}

fn rim_ref(p: &Placed, k: usize) -> GeomRef {
    GeomRef::Edge {
        occurrence: p.top,
        sub: p.sub.clone(),
        edge: p.geom.rims[k].edge.clone(),
    }
}

/// Round faces of components other than `except` (first-level occurrence ids) whose axis
/// lies on the line `(p, d)` (a point and a direction, assembly coordinates), within `tol`: the faces a part turning
/// about that line could be held by (a shaft's bore, a bearing's seat). Grounded components
/// come first, then the larger faces. Used by Motion to add what holds a gear about its axis.
pub fn coaxial_faces(
    project: &Project,
    linked: &Linked,
    top: DocRef,
    asm: &AssemblyDocument,
    except: u32,
    (p, d): (Point3, Vector3),
    tol: Real,
) -> Vec<(u32, GeomRef)> {
    let Some(d) = d.try_normalize(1e-12) else {
        return Vec::new();
    };
    let mut geoms: HashMap<DocRef, std::rc::Rc<PartGeom>> = HashMap::new();
    let mut found: Vec<(bool, Real, u32, GeomRef)> = Vec::new();
    for l in tree::leaves(project, linked, top, asm) {
        let Some(&top_id) = l.path.first() else {
            continue;
        };
        if top_id == except {
            continue;
        }
        let Some(part) = tree::part_of(project, linked, l.component) else {
            continue;
        };
        let g = geoms
            .entry(l.component)
            .or_insert_with(|| std::rc::Rc::new(part_geom(&part.body)))
            .clone();
        let grounded = asm.find(top_id).is_some_and(|o| o.grounded);
        let pl = placed(top_id, l.path[1..].to_vec(), String::new(), g, &l.world);
        for (k, shape, _) in &pl.faces {
            let Shape::Cylinder { p: q, d: e, r, .. } = shape else {
                continue;
            };
            if e.cross(&d).norm() < 1e-6 && on_axis(&p, q, &d, tol) {
                found.push((grounded, *r, top_id, face_ref(&pl, *k)));
            }
        }
    }
    found.sort_by(|x, y| y.0.cmp(&x.0).then(y.1.total_cmp(&x.1)));
    found.into_iter().map(|(_, _, o, g)| (o, g)).collect()
}

/// Every planar face of the assembly's parts at any depth, by first-level occurrence, with
/// its area: what Motion's Rotation–Translation ties a rack to (`motion_link::hold_slide`).
pub fn planar_faces(
    project: &Project,
    linked: &Linked,
    top: DocRef,
    asm: &AssemblyDocument,
) -> Vec<super::motion_link::PlanarFace> {
    let mut geoms: HashMap<DocRef, std::rc::Rc<PartGeom>> = HashMap::new();
    let mut out = Vec::new();
    for l in tree::leaves(project, linked, top, asm) {
        let Some(&top_id) = l.path.first() else {
            continue;
        };
        let Some(part) = tree::part_of(project, linked, l.component) else {
            continue;
        };
        let g = geoms
            .entry(l.component)
            .or_insert_with(|| std::rc::Rc::new(part_geom(&part.body)))
            .clone();
        let pl = placed(top_id, l.path[1..].to_vec(), String::new(), g, &l.world);
        for (k, shape, _) in &pl.faces {
            if matches!(shape, Shape::Plane { .. }) {
                out.push(super::motion_link::PlanarFace {
                    occurrence: top_id,
                    face: face_ref(&pl, *k),
                    area: pl.geom.faces[*k].area,
                });
            }
        }
    }
    out
}

fn on_axis(p: &Point3, q: &Point3, d: &Vector3, tol: Real) -> bool {
    let v = q - p;
    (v - d * v.dot(d)).norm() < tol
}

/// Candidates between parts `a` (held) and `b` (moved).
fn candidates(a: &Placed, b: &Placed, o: &Options) -> Vec<Candidate> {
    let tol = o.tolerance;
    let mut out = Vec::new();
    // Touching planes (opposed, overlapping) and flush planes.
    let mut touching: HashSet<(usize, usize)> = HashSet::new();
    let mut flush = Vec::new();
    for (ka, sa, ta) in &a.faces {
        let Shape::Plane { p: pa, n: na } = sa else {
            continue;
        };
        for (kb, sb, tb) in &b.faces {
            let Shape::Plane { p: pb, n: nb } = sb else {
                continue;
            };
            let dot = na.dot(nb);
            if ((pb - pa).dot(na)).abs() >= tol || dot.abs() < 1.0 - ANGLE {
                continue;
            }
            if dot < 0.0 {
                if faces_overlap(ta, tb, na, tol) {
                    touching.insert((*ka, *kb));
                }
            } else {
                flush.push((*ka, *kb));
            }
        }
    }
    let size = |k: usize, p: &Placed| p.geom.faces[k].area;
    // Inserts.
    let mut rims_used = HashSet::new();
    if o.insert {
        for (ra, ca, na) in &a.rims {
            for (rb, cb, nb) in &b.rims {
                let (x, y) = (&a.geom.rims[*ra], &b.geom.rims[*rb]);
                if (ca - cb).norm() >= tol || na.dot(nb) > -1.0 + ANGLE {
                    continue;
                }
                let pa = a.geom.faces.iter().position(|f| f.name == x.plane);
                let pb = b.geom.faces.iter().position(|f| f.name == y.plane);
                let (Some(pa), Some(pb)) = (pa, pb) else {
                    continue;
                };
                if !touching.contains(&(pa, pb))
                    || !rims_used.insert((
                        x.plane.clone(),
                        y.plane.clone(),
                        (x.r * 1e3).round() as i64,
                        (y.r * 1e3).round() as i64,
                    ))
                {
                    continue;
                }
                let kind = if o.joints {
                    ConstraintKind::Rotational
                } else {
                    ConstraintKind::Insert
                };
                let mut c = Constraint::new(kind, rim_ref(a, *ra), rim_ref(b, *rb));
                c.aligned = false;
                out.push(Candidate {
                    // Rims of equal size first (a shank in its hole, not the head's rim), then the larger.
                    rank: (0, (x.r - y.r).abs() - 1e-6 * x.r.max(y.r)),
                    c,
                    text: format!("{} on {}, Ø{}", b.name, a.name, num(2.0 * y.r)),
                });
            }
        }
    }
    // Round faces in coaxial holes.
    if o.axes {
        for (ka, sa, _) in &a.faces {
            let Shape::Cylinder {
                p: pa,
                d: da,
                r: ra,
                hole: ha,
                lo: la,
                hi: hia,
            } = *sa
            else {
                continue;
            };
            for (kb, sb, _) in &b.faces {
                let Shape::Cylinder {
                    p: pb,
                    d: db,
                    r: rb,
                    hole: hb,
                    lo: lb,
                    hi: hib,
                } = *sb
                else {
                    continue;
                };
                if ha == hb || da.cross(&db).norm() >= ANGLE || !on_axis(&pa, &pb, &da, tol) {
                    continue;
                }
                let (shaft, hole) = if ha { (rb, ra) } else { (ra, rb) };
                if shaft > hole + tol {
                    continue;
                }
                // Their stretches along the axis overlap.
                let s = da.dot(&db).signum();
                let (b0, b1) = {
                    let base = (pb - pa).dot(&da);
                    let (x, y) = (base + s * lb, base + s * hib);
                    (x.min(y), x.max(y))
                };
                if la.max(b0) > hia.min(b1) - tol {
                    continue;
                }
                let (inner, outer) = if ha {
                    (&b.name, &a.name)
                } else {
                    (&a.name, &b.name)
                };
                let c = if o.joints {
                    // A joint's origins face each other unless flipped: axes the same way are.
                    let mut c = Constraint::new(
                        ConstraintKind::Cylindrical,
                        face_ref(a, *ka),
                        face_ref(b, *kb),
                    );
                    c.aligned = da.dot(&db) > 0.0;
                    c
                } else {
                    Constraint::new(ConstraintKind::Mate, face_ref(a, *ka), face_ref(b, *kb))
                };
                out.push(Candidate {
                    rank: (1, -hole),
                    c,
                    text: format!("{inner} in {outer}, Ø{}", num(2.0 * hole)),
                });
            }
        }
    }
    if o.planes {
        let mut t: Vec<_> = touching.iter().copied().collect();
        t.sort_by(|x, y| {
            size(y.0, a)
                .min(size(y.1, b))
                .total_cmp(&size(x.0, a).min(size(x.1, b)))
                .then(x.cmp(y))
        });
        for (ka, kb) in t {
            out.push(Candidate {
                rank: (2, -size(ka, a).min(size(kb, b))),
                c: Constraint::new(
                    if o.joints {
                        ConstraintKind::Planar
                    } else {
                        ConstraintKind::Mate
                    },
                    face_ref(a, ka),
                    face_ref(b, kb),
                ),
                text: format!("{} on {}", b.name, a.name),
            });
        }
    }
    if o.tangent {
        tangents(a, b, tol, &mut out);
    }
    if o.flush && !o.joints {
        for (ka, kb) in flush {
            out.push(Candidate {
                rank: (3, -size(ka, a).min(size(kb, b))),
                c: Constraint::new(ConstraintKind::Flush, face_ref(a, ka), face_ref(b, kb)),
                text: format!("{} flush with {}", b.name, a.name),
            });
        }
    }
    out
}

/// A length for the list: no trailing zeros.
fn num(x: Real) -> String {
    let s = format!("{x:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The geometry of a reference in its first-level occurrence's coordinates
/// (what the solver reads), cached.
struct Local<'a> {
    project: &'a Project,
    linked: &'a Linked,
    asm: &'a AssemblyDocument,
    cache: RefCell<HashMap<String, Result<Geom, String>>>,
}

impl Local<'_> {
    fn get(&self, r: &GeomRef) -> Result<Geom, String> {
        let key = format!("{r:?}");
        if let Some(g) = self.cache.borrow().get(&key) {
            return g.clone();
        }
        let g = (|| {
            let n = tree::nested(self.project, self.linked, self.asm, r.occurrence(), r.sub())?;
            let part = tree::part_of(self.project, self.linked, n.component).ok_or("not a part")?;
            let g = relation::resolve_in(part, r)?;
            Ok(if r.sub().is_empty() {
                g
            } else {
                g.moved(&n.at)
            })
        })();
        self.cache.borrow_mut().insert(key, g.clone());
        g
    }
}

/// How far `t` moves the corners of the box `lo`..`hi` that stood at `old`.
fn moved_by(old: &Transform3, t: &Transform3, lo: &Point3, hi: &Point3) -> Real {
    let delta = t * old.inverse();
    let mut worst: Real = 0.0;
    for k in 0..8 {
        let q = Point3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        );
        worst = worst.max((delta * q - q).norm());
    }
    worst
}

/// Proposes the relationships of `asm` (document `top` of `project`; `linked`:
/// the projects of linked files) between its first-level components.
pub fn recognize(
    project: &Project,
    linked: &Linked,
    top: DocRef,
    asm: &AssemblyDocument,
    o: &Options,
) -> Recognition {
    recognize_among(project, linked, top, asm, o, &[])
}

/// [`recognize`] for the first-level components `only` and their contacts with
/// the rest (all components when `only` is empty).
pub fn recognize_among(
    project: &Project,
    linked: &Linked,
    top: DocRef,
    asm: &AssemblyDocument,
    o: &Options,
    only: &[u32],
) -> Recognition {
    let mut out = Recognition::default();
    // Parts placed, each part's geometry once.
    let mut geoms: HashMap<DocRef, std::rc::Rc<PartGeom>> = HashMap::new();
    let mut parts = Vec::new();
    for l in tree::leaves(project, linked, top, asm) {
        let Some(&top_id) = l.path.first() else {
            continue;
        };
        let Some(part) = tree::part_of(project, linked, l.component) else {
            continue;
        };
        let g = geoms
            .entry(l.component)
            .or_insert_with(|| std::rc::Rc::new(part_geom(&part.body)))
            .clone();
        let name = asm
            .find(top_id)
            .map_or_else(String::new, |o| o.name.clone());
        let name = if l.path.len() > 1 {
            format!("{name}/{}", l.occurrence.name)
        } else {
            name
        };
        parts.push(placed(top_id, l.path[1..].to_vec(), name, g, &l.world));
    }
    // Who is held: the grounded components, else the first one.
    let mut grounded: HashSet<u32> = asm
        .occurrences
        .iter()
        .filter(|x| x.grounded && x.shown())
        .map(|x| x.id)
        .collect();
    if grounded.is_empty()
        && o.ground
        && let Some(first) = asm.occurrences.iter().find(|x| x.shown() && !x.suppressed)
    {
        grounded.insert(first.id);
        out.ground = Some(first.id);
    }
    // Pairs of first-level components whose parts touch.
    let tol = o.tolerance;
    let mut touching: HashMap<(u32, u32), Vec<(usize, usize)>> = HashMap::new();
    for i in 0..parts.len() {
        for j in i + 1..parts.len() {
            let (a, b) = (&parts[i], &parts[j]);
            if a.top != b.top && boxes_meet(a, b, tol) {
                let key = (a.top.min(b.top), a.top.max(b.top));
                touching
                    .entry(key)
                    .or_default()
                    .push(if a.top < b.top { (i, j) } else { (j, i) });
            }
        }
    }
    // Breadth first from the held components: the side nearer to them is held.
    let mut depth: HashMap<u32, usize> = grounded.iter().map(|&g| (g, 0)).collect();
    let mut queue: VecDeque<u32> = grounded.iter().copied().collect();
    let mut keys: Vec<(u32, u32)> = touching.keys().copied().collect();
    keys.sort_unstable();
    while let Some(x) = queue.pop_front() {
        for &(p, q) in &keys {
            let y = if p == x {
                q
            } else if q == x {
                p
            } else {
                continue;
            };
            if !depth.contains_key(&y) {
                depth.insert(y, depth[&x] + 1);
                queue.push_back(y);
            }
        }
    }
    // Only the selected components: their pairs (the order above still counts every contact).
    if !only.is_empty() {
        touching.retain(|(p, q), _| only.contains(p) || only.contains(q));
        keys.retain(|k| touching.contains_key(k));
    }
    let order = |id: u32| {
        (
            depth.get(&id).copied().unwrap_or(usize::MAX),
            asm.occurrences
                .iter()
                .position(|x| x.id == id)
                .unwrap_or(usize::MAX),
        )
    };
    // Each pair belongs to its later component (the one farther from the held ones), so every
    // component's relationships go to components placed before it: the set is minimal for the
    // whole assembly, not only per pair (the solve's Jacobian is block-triangular).
    // moved → [(held, pair key)]
    type Partners = Vec<(u32, (u32, u32))>;
    let mut by_moved: HashMap<u32, Partners> = HashMap::new();
    for &(p, q) in &keys {
        if grounded.contains(&p) && grounded.contains(&q) {
            continue;
        }
        let (held, moved) =
            if grounded.contains(&q) || (!grounded.contains(&p) && order(q) < order(p)) {
                (q, p)
            } else {
                (p, q)
            };
        by_moved.entry(moved).or_default().push((held, (p, q)));
    }
    let mut movers: Vec<u32> = by_moved.keys().copied().collect();
    movers.sort_by_key(|&m| order(m));
    let local = Local {
        project,
        linked,
        asm,
        cache: RefCell::new(HashMap::new()),
    };
    let resolve = |r: &GeomRef| local.get(r);
    for moved in movers {
        let mut cands = Vec::new();
        for (held, key) in &by_moved[&moved] {
            let mut found = Vec::new();
            for &(i, j) in &touching[key] {
                let (a, b) = if parts[i].top == *held {
                    (i, j)
                } else {
                    (j, i)
                };
                found.extend(
                    candidates(&parts[a], &parts[b], o)
                        .into_iter()
                        .map(|c| (*held, c)),
                );
            }
            if !found.is_empty() {
                out.pairs += 1;
            }
            cands.extend(found);
        }
        if cands.is_empty() {
            continue;
        }
        cands.sort_by(|x, y| {
            x.1.rank
                .0
                .cmp(&y.1.rank.0)
                .then(x.1.rank.1.total_cmp(&y.1.rank.1))
        });
        // The moved component's box (all its parts).
        let (mut lo, mut hi) = (
            Point3::new(Real::INFINITY, Real::INFINITY, Real::INFINITY),
            Point3::new(Real::NEG_INFINITY, Real::NEG_INFINITY, Real::NEG_INFINITY),
        );
        for x in parts.iter().filter(|x| x.top == moved) {
            lo = lo.inf(&x.lo);
            hi = hi.sup(&x.hi);
        }
        let Some(ob) = asm.find(moved) else {
            continue;
        };
        // The moved component free, its partners held.
        let mut group = AssemblyDocument::default();
        let mut ob = ob.clone();
        ob.grounded = false;
        let old = ob.transform;
        group.occurrences.push(ob);
        for (held, _) in &by_moved[&moved] {
            if let Some(x) = asm.find(*held) {
                let mut x = x.clone();
                x.grounded = true;
                group.occurrences.push(x);
            }
        }
        // Relationships the assembly already has between them count first:
        // a proposal must take away what they leave free.
        let mut dof = 6;
        for c in &asm.constraints {
            let ends = [c.a.occurrence(), c.b.occurrence()];
            if !c.suppressed
                && ends.contains(&moved)
                && ends
                    .iter()
                    .all(|e| *e == moved || by_moved[&moved].iter().any(|(h, _)| h == e))
            {
                let mut c = c.clone();
                c.id = group.constraints.len() as u32 + 1;
                group.constraints.push(c);
            }
        }
        if !group.constraints.is_empty() {
            let s = solve::solve(&group, &resolve, None);
            if s.converged && s.sick.is_empty() {
                dof = s.dof.get(&moved).copied().unwrap_or(6);
            }
        }
        for (held, cand) in cands.into_iter().take(PER_PAIR) {
            if dof == 0 {
                break;
            }
            let mut c = cand.c.clone();
            c.id = group.constraints.len() as u32 + 1;
            group.constraints.push(c);
            let s = solve::solve(&group, &resolve, None);
            let now = s.dof.get(&moved).copied().unwrap_or(6);
            let far = s
                .transforms
                .iter()
                .find(|(id, _)| *id == moved)
                .map_or(0.0, |(_, t)| moved_by(&old, t, &lo, &hi));
            if s.sick.is_empty() && s.converged && far <= 2.0 * tol && now < dof {
                dof = now;
                out.proposals.push(Proposal {
                    constraint: cand.c,
                    pair: [held, moved],
                    text: cand.text,
                });
            } else {
                group.constraints.pop();
            }
        }
        out.dof.push((moved, dof));
    }
    // Everything together must keep every component where it stands.
    let mut all = asm.clone();
    if let Some(g) = out.ground
        && let Some(x) = all.find_mut(g)
    {
        x.grounded = true;
    }
    for p in &out.proposals {
        all.add_constraint(p.constraint.clone());
    }
    if let Err(e) = keeps_places_with(&all, &resolve, tol) {
        out.warnings.push(e);
    }
    out
}

/// Adds the proposals whose `accepted` flag is set (all when it is shorter)
/// and grounds [`Recognition::ground`]; returns the new relationships' ids.
pub fn apply(asm: &mut AssemblyDocument, r: &Recognition, accepted: &[bool]) -> Vec<u32> {
    if let Some(g) = r.ground
        && let Some(x) = asm.find_mut(g)
    {
        x.grounded = true;
    }
    r.proposals
        .iter()
        .enumerate()
        .filter(|(k, _)| accepted.get(*k).copied().unwrap_or(true))
        .map(|(_, p)| asm.add_constraint(p.constraint.clone()))
        .collect()
}

fn keeps_places_with(
    asm: &AssemblyDocument,
    local: &dyn Fn(&GeomRef) -> Result<Geom, String>,
    tol: Real,
) -> Result<(), String> {
    let s = solve::solve(asm, local, None);
    if let Some((id, e)) = s.sick.first() {
        return Err(format!("relationship {id}: {e}"));
    }
    if !s.converged {
        return Err(format!(
            "the relationships do not hold together ({:.2e})",
            s.residual
        ));
    }
    for (id, t) in &s.transforms {
        let Some(o) = asm.find(*id) else {
            continue;
        };
        let d = (t.translation.vector - o.transform.translation.vector).norm();
        let turn = (t.rotation.inverse() * o.transform.rotation).angle();
        if d > 2.0 * tol || turn > ANGLE {
            return Err(format!(
                "{} would move by {d:.4} mm, {turn:.2e} rad",
                o.name
            ));
        }
    }
    Ok(())
}

/// Whether solving `asm` (with its relationships) leaves every component where
/// it stands, within `tol` (mm): the check after adding proposals.
pub fn keeps_places(
    project: &Project,
    linked: &Linked,
    asm: &AssemblyDocument,
    tol: Real,
) -> Result<(), String> {
    let local = Local {
        project,
        linked,
        asm,
        cache: RefCell::new(HashMap::new()),
    };
    keeps_places_with(asm, &|r| local.get(r), tol)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangles_side_by_side_do_not_overlap() {
        let a = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let b = [[1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        assert!(!tris_overlap(&a, &b, 1e-6));
        let c = [[0.2, 0.2], [2.0, 0.2], [0.2, 2.0]];
        assert!(tris_overlap(&a, &c, 1e-6));
    }
}
