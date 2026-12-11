//! Motion links made from picks (spec 3.1b §3.4a): the Constrain dialog's Motion,
//! Transitional and Constraint Set tabs, GUI-free.
//!
//! A [`MotionLink`] couples the values of two relationships. Inventor's Motion constraint
//! is placed on geometry instead (two round faces, or a round face and a straight edge), so
//! [`make_motion`] finds the relationship that measures each side's turn or slide and, for a
//! turning side that has none, adds an axis Mate with the round face it turns in. The ratio
//! the user gives means what Inventor's does — the second selection's turn (or slide, mm per
//! turn) per turn of the first, the same way round when Forward — whatever the relationships'
//! own directions are: [`make_motion`] folds their signs into the stored ratio.
//!
//! [`follow`] is what keeps the links: after a solve each driven relationship takes its
//! driver's value through the ratio (the app's drags and Drive call it through the same
//! closures as here).

use serde::{Deserialize, Serialize};

use super::motion::{self, LinkKind, MotionLink};
use super::relation::{self, ASSEMBLY, Constraint, ConstraintKind, Geom, GeomRef, OriginItem};
use std::sync::Arc;

use super::PickMesh;
use crate::document::{AssemblyDocument, Occurrence};
use crate::kernel::{Point3, Real, Transform3, Vector3};

/// What the user picked and typed for a link made in the Constrain dialog (kept so that
/// Edit opens the tab as it was).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LinkSpec {
    /// First selection: the driver's round face, edge or axis (Transitional: the follower's
    /// face).
    pub a: GeomRef,
    /// Second selection: the driven round face, or a straight edge along the slide
    /// (Transitional: the first face of the cam's chain).
    pub b: GeomRef,
    /// Rotation: the second's turns per turn of the first; Rotation–Translation: mm per turn.
    pub ratio: Real,
    /// Reverse: the second turns (or slides) the other way.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
    /// Transitional: the cam's face chain by persistent name — the second selection's face
    /// and the faces joined to it tangentially, which the follower slides over (filled by
    /// [`make_transitional`]; empty for a link saved before it: the whole cam component).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chain: Vec<String>,
}

impl LinkSpec {
    /// The picks of a Motion link (no chain).
    pub fn new(a: GeomRef, b: GeomRef, ratio: Real, reverse: bool) -> Self {
        Self {
            a,
            b,
            ratio,
            reverse,
            chain: Vec::new(),
        }
    }
}

/// A Transitional cam's face chain in `part`: the face named `first` and every face reached
/// from it across edges where two faces meet tangentially (Inventor's transitional faces: a
/// cam's round, its flanks and the rounds between them), by persistent name, `first` first.
pub fn cam_chain(part: &crate::part::PartDocument, first: &str) -> Vec<String> {
    let body = &part.body;
    let mut out = vec![first.to_owned()];
    for (fid, f) in body.faces() {
        if f.name.as_deref() != Some(first) {
            continue;
        }
        for g in crate::part::select::tangent_faces(body, fid) {
            if let Some(n) = body.face(g).and_then(|x| x.name.clone())
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
    }
    out
}

/// A planar face of a component (`recognize::planar_faces`): what a sliding side is tied to.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanarFace {
    /// The first-level occurrence it lies on.
    pub occurrence: u32,
    /// The face.
    pub face: GeomRef,
    /// Its area, mm².
    pub area: Real,
}

/// Round faces a component turning about an axis could turn in (`recognize::coaxial_faces`):
/// (occurrence, face), the best first.
pub type Partner<'a> = dyn Fn(&AssemblyDocument, u32, &Axis) -> Vec<(u32, GeomRef)> + 'a;

/// A reference's geometry in its first-level occurrence's coordinates (the solver's
/// resolver).
pub type Local<'a> = dyn Fn(&GeomRef) -> Result<Geom, String> + 'a;

fn place(asm: &AssemblyDocument, r: &GeomRef) -> Option<Transform3> {
    match r.occurrence() {
        ASSEMBLY => Some(Transform3::identity()),
        o => Some(asm.find(o)?.transform),
    }
}

/// `r` in assembly coordinates.
pub fn world(asm: &AssemblyDocument, local: &Local, r: &GeomRef) -> Option<Geom> {
    Some(local(r).ok()?.moved(&place(asm, r)?))
}

/// `r` as a joint origin made in the part's own coordinates, then moved: its x turns with
/// the part (a frame made from the moved axis would lose the turn).
fn world_frame(
    asm: &AssemblyDocument,
    local: &Local,
    kind: ConstraintKind,
    r: &GeomRef,
) -> Option<Geom> {
    let g = relation::for_kind(kind, r, local(r).ok()?).as_frame();
    Some(g.moved(&place(asm, r)?))
}

/// Whether `c`'s value is a turn about an axis (a turning joint, a Mate of axes).
pub fn is_turn(c: &Constraint, local: &Local) -> bool {
    if c.kind.is_joint() {
        return matches!(c.kind, ConstraintKind::Rotational);
    }
    matches!((local(&c.a), local(&c.b)), (Ok(x), Ok(y)) if relation::is_axis_mate(
        c.kind,
        &relation::for_kind(c.kind, &c.a, x),
        &relation::for_kind(c.kind, &c.b, y),
    ))
}

/// Whether `c`'s value is an angle.
pub fn is_angle(c: &Constraint, local: &Local) -> bool {
    c.kind == ConstraintKind::Angle || is_turn(c, local)
}

/// The value `c` has as the components stand.
pub fn value(asm: &AssemblyDocument, local: &Local, c: &Constraint) -> Option<Real> {
    let axis_mate = !c.kind.is_joint() && is_turn(c, local);
    if c.kind.is_joint() || axis_mate {
        let (a, b) = (
            world_frame(asm, local, c.kind, &c.a)?,
            world_frame(asm, local, c.kind, &c.b)?,
        );
        return relation::measure(c, &a, &b);
    }
    let (a, b) = (world(asm, local, &c.a)?, world(asm, local, &c.b)?);
    relation::measure(
        c,
        &relation::for_kind(c.kind, &c.a, a),
        &relation::for_kind(c.kind, &c.b, b),
    )
}

/// After a solve: each link's driven relationship takes its driver's value (dragging the
/// driven side, `dragged`, turns the link round), the Transitional ones the value
/// `transitional` gives; `solve` solves and moves the components. Returns whether anything
/// moved. No Undo step: part of the change it follows.
pub fn follow(
    asm: &mut AssemblyDocument,
    local: &Local,
    solve: &mut dyn FnMut(&mut AssemblyDocument),
    transitional: &dyn Fn(&AssemblyDocument, &MotionLink) -> Option<Real>,
    dragged: Option<u32>,
) -> bool {
    let mut any = false;
    // Each relationship a link moves is held at its value only for the solve
    // that puts it there, then gets its own lock state back: left locked, a
    // driven pulley or gear had no turn of its own (DOF 0) and a drag could
    // not turn it (owner's belt drive, 2026-12-11).
    let mut prior: Vec<(u32, bool)> = Vec::new();
    for _ in 0..4 {
        if asm.motion.links.is_empty() {
            break;
        }
        let links = asm.motion.links.clone();
        let mut changes: Vec<(u32, Real, Option<u32>)> = Vec::new();
        let mut lasts: Vec<(u32, Real)> = Vec::new();
        for l in links.iter().filter(|l| !l.suppressed) {
            if l.kind == LinkKind::Transitional {
                if let Some(v) = transitional(asm, l) {
                    changes.push((l.driven, v, None));
                }
                continue;
            }
            let (Some(driver), Some(driven)) = (
                asm.constraint(l.driver).cloned(),
                asm.constraint(l.driven).cloned(),
            ) else {
                continue;
            };
            // Dragging the driven side: it leads, and the driver follows.
            let turned = dragged.is_some_and(|d| driven.uses(d) && !driver.uses(d));
            if turned {
                let Some(now) = value(asm, local, &driven) else {
                    continue;
                };
                if let Some(v) = l.driver_value(now) {
                    lasts.push((l.id, v));
                    changes.push((l.driver, v, Some(l.driven)));
                }
            } else {
                let Some(now) = value(asm, local, &driver) else {
                    continue;
                };
                let v = if is_angle(&driver, local) {
                    motion::unwrapped(l.last, now)
                } else {
                    now
                };
                lasts.push((l.id, v));
                changes.push((l.driven, l.driven_value(v), Some(l.driver)));
            }
        }
        for (id, v) in lasts {
            if let Some(l) = asm.motion.links.iter_mut().find(|l| l.id == id) {
                l.last = Some(v);
            }
        }
        let mut moved = false;
        for (target, v, free) in changes {
            for id in [Some(target), free].into_iter().flatten() {
                if !prior.iter().any(|p| p.0 == id)
                    && let Some(c) = asm.constraint(id)
                {
                    prior.push((id, c.locked));
                }
            }
            // The side that follows is held; the leading one is free.
            if let Some(c) = free.and_then(|f| asm.constraint_mut(f))
                && c.kind.is_joint()
            {
                c.locked = false;
            }
            // Already there (held at it, or standing at it): nothing to do.
            let there = asm.constraint(target).is_some_and(|c| {
                if c.locked {
                    (c.value - v).abs() <= 1e-9
                } else {
                    value(asm, local, c).is_some_and(|now| {
                        let d = now - v;
                        let d = if is_angle(c, local) {
                            (d + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                                - std::f64::consts::PI
                        } else {
                            d
                        };
                        d.abs() <= 1e-9
                    })
                }
            });
            if !there && let Some(c) = asm.constraint_mut(target) {
                c.locked = true;
                c.value = v;
                moved = true;
            }
        }
        if !moved {
            break;
        }
        any = true;
        solve(asm);
    }
    for (id, locked) in prior {
        if let Some(c) = asm.constraint_mut(id) {
            c.locked = locked;
        }
    }
    any
}

/// A Transitional link: the driven relationship's value that puts its component (the side
/// that is not grounded) on the cam. It travels along the relationship's direction, towards
/// the cam, until the meshes touch (`motion::travel_to_contact`). `mesh`: an occurrence's
/// display triangles.
pub fn transitional_value(
    a: &AssemblyDocument,
    local: &Local,
    mesh: &dyn Fn(&Occurrence) -> Option<Arc<PickMesh>>,
    faces: &FacesMesh,
    l: &MotionLink,
) -> Option<Real> {
    let c = a.constraint(l.driven)?;
    let cam = a.find(l.cam?)?;
    let is_free = |id: u32| a.find(id).is_some_and(|o| !o.grounded);
    let (follower, sign) = if c.b.occurrence() != ASSEMBLY && is_free(c.b.occurrence()) {
        (c.b.occurrence(), 1.0)
    } else if c.a.occurrence() != ASSEMBLY && is_free(c.a.occurrence()) {
        (c.a.occurrence(), -1.0)
    } else {
        return None;
    };
    let f = a.find(follower)?;
    // The relationship's value runs along the first selection's direction.
    let geom = local(&c.a).ok()?;
    let axis = (if c.kind.is_joint() {
        geom.as_frame()
    } else {
        geom
    })
    .moved(&place(a, &c.a)?)
    .direction()
    .try_normalize(1e-9)?;
    // Only the follower's picked face and the cam's chain touch (a link without picks, or
    // saved before the chain: the whole components).
    let spec = l.spec.as_ref();
    let (mf, mc) = match spec {
        Some(s) if !s.chain.is_empty() && s.b.occurrence() == cam.id => {
            // A face lost from the part (nothing of it found): the whole component.
            let found = |m: Arc<PickMesh>| m.bbox.is_some().then_some(m);
            let own = match (&s.a, s.a.occurrence() == follower) {
                (GeomRef::Face { name, .. }, true) => {
                    faces(&s.a, std::slice::from_ref(name)).and_then(found)
                }
                _ => None,
            };
            (
                own.or_else(|| mesh(f))?,
                faces(&s.b, &s.chain)
                    .and_then(found)
                    .or_else(|| mesh(cam))?,
            )
        }
        _ => (mesh(f)?, mesh(cam)?),
    };
    let middle = |m: &PickMesh, t: &Transform3| -> Option<Point3> {
        let (lo, hi) = m.bbox?;
        Some(t * Point3::from((lo.coords + hi.coords) / 2.0))
    };
    let towards = (middle(&mc, &cam.transform)? - middle(&mf, &f.transform)?).dot(&axis);
    let d = if towards >= 0.0 { axis } else { -axis };
    let travel = motion::travel_to_contact(&mf, &f.transform, &mc, &cam.transform, &d)?;
    let now = value(a, local, c)?;
    Some(now + sign * travel * d.dot(&axis))
}

/// The triangles of some faces (by persistent name) of the part a reference lies on, in its
/// first-level occurrence's coordinates (a part inside a subassembly moved by its place).
pub type FacesMesh<'a> = dyn Fn(&GeomRef, &[String]) -> Option<Arc<PickMesh>> + 'a;

/// A picked side's axis in assembly coordinates: a point, the direction and the radius of a
/// round face or edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// A point on it.
    pub p: Point3,
    /// Unit direction.
    pub d: Vector3,
    /// The round face's or edge's radius (none for an axis or a straight edge).
    pub r: Option<Real>,
}

/// The axis of `g` (assembly coordinates): a cylinder, a circle, an axis or a straight edge.
pub fn axis_of(g: &Geom) -> Option<Axis> {
    let (p, d, r) = match *g {
        Geom::Cylinder { p, d, r } => (p, d, Some(r)),
        Geom::Circle { c, n, r } => (c, n, Some(r)),
        Geom::Axis { p, d } => (p, d, None),
        _ => return None,
    };
    Some(Axis {
        p,
        d: d.try_normalize(1e-12)?,
        r,
    })
}

/// Inventor's default value from the picks: Rotation, the first radius over the second
/// (the second turns that many times per turn of the first, as gears that roll on each
/// other); Rotation–Translation, the first's circumference (a pinion moves its rack that
/// far per turn). 1 when a pick has no radius.
pub fn default_ratio(kind: LinkKind, a: Option<&Axis>, b: Option<&Axis>) -> Real {
    let ra = a.and_then(|x| x.r);
    match kind {
        LinkKind::RotationTranslation => ra.map_or(1.0, |r| std::f64::consts::TAU * r),
        _ => match (ra, b.and_then(|x| x.r)) {
            (Some(ra), Some(rb)) if rb > 1e-9 => ra / rb,
            _ => 1.0,
        },
    }
}

/// The relationship that measures occurrence `occ`'s turn about `axis`, with the sign that
/// turns its value into the turn about `axis.d` (right hand): a Rotational joint or a Mate
/// of axes on that line between `occ` and something else.
pub fn turn_relation(
    asm: &AssemblyDocument,
    local: &Local,
    occ: u32,
    axis: &Axis,
    tol: Real,
) -> Option<(u32, Real)> {
    asm.constraints
        .iter()
        .filter(|c| !c.suppressed)
        .find_map(|c| {
            let (on_a, on_b) = (c.a.occurrence() == occ, c.b.occurrence() == occ);
            if on_a == on_b || !is_turn(c, local) {
                return None;
            }
            let fa = world_frame(asm, local, c.kind, &c.a)?;
            let (p, z) = fa.line()?;
            let along = z.dot(&axis.d);
            let w = axis.p - p;
            if z.cross(&axis.d).norm() > 1e-6 || (w - z * z.dot(&w)).norm() > tol {
                return None;
            }
            // The value is the second side's turn about the first side's z.
            let s = along.signum() * if on_b { 1.0 } else { -1.0 };
            Some((c.id, s))
        })
}

/// The relationship that measures occurrence `occ`'s slide along `d`, with the sign that
/// turns its value into the slide along `d`: a Slider or Cylindrical joint along `d`, or a
/// Mate / Flush of planes square to it.
pub fn slide_relation(
    asm: &AssemblyDocument,
    local: &Local,
    occ: u32,
    d: &Vector3,
) -> Option<(u32, Real)> {
    asm.constraints
        .iter()
        .filter(|c| !c.suppressed)
        .find_map(|c| {
            let (on_a, on_b) = (c.a.occurrence() == occ, c.b.occurrence() == occ);
            if on_a == on_b {
                return None;
            }
            let z = match c.kind {
                ConstraintKind::Slider | ConstraintKind::Cylindrical => {
                    world_frame(asm, local, c.kind, &c.a)?.direction()
                }
                ConstraintKind::Mate | ConstraintKind::Flush => match world(asm, local, &c.a)? {
                    Geom::Plane { n, .. }
                        if matches!(world(asm, local, &c.b)?, Geom::Plane { .. }) =>
                    {
                        n
                    }
                    _ => return None,
                },
                _ => return None,
            };
            let along = z.dot(d);
            if along.abs() < 1.0 - 1e-6 {
                return None;
            }
            Some((c.id, along.signum() * if on_b { 1.0 } else { -1.0 }))
        })
}

/// Ties a sliding component `occ` so that a relationship measures its slide along `d`
/// (Rotation–Translation's rack): its largest planar face square to `d` gets a Flush (or a
/// Mate, when the normals face each other) with the nearest parallel plane of a grounded
/// component, else with the assembly's origin plane, at the offset it stands at. When no
/// relationship holds the component at all, its two largest side faces along `d` (not
/// parallel to each other) are tied the same way, so that only the slide is left. Nothing
/// moves. Returns what was added (for the status line).
pub fn hold_slide(
    asm: &mut AssemblyDocument,
    local: &Local,
    planes: &[PlanarFace],
    occ: u32,
    d: &Vector3,
) -> Result<Vec<String>, String> {
    let par = 1.0 - 1e-6;
    let plane = |asm: &AssemblyDocument, r: &GeomRef| match world(asm, local, r) {
        Some(Geom::Plane { p, n }) => n.try_normalize(1e-12).map(|n| (p, n)),
        _ => None,
    };
    // The component's own planar faces, the largest first.
    let mut own: Vec<(&PlanarFace, Point3, Vector3)> = planes
        .iter()
        .filter(|f| f.occurrence == occ)
        .filter_map(|f| plane(asm, &f.face).map(|(p, n)| (f, p, n)))
        .collect();
    own.sort_by(|x, y| y.0.area.total_cmp(&x.0.area));
    // What it can be tied to: grounded components' planes, then the assembly's origin.
    let origin = [
        OriginItem::XyPlane,
        OriginItem::XzPlane,
        OriginItem::YzPlane,
    ]
    .map(|item| GeomRef::Origin {
        occurrence: ASSEMBLY,
        sub: Vec::new(),
        item,
    });
    let held: Vec<GeomRef> = planes
        .iter()
        .filter(|f| f.occurrence != occ && asm.find(f.occurrence).is_some_and(|o| o.grounded))
        .map(|f| f.face.clone())
        .collect();
    let free = !asm.constraints.iter().any(|c| !c.suppressed && c.uses(occ));
    let mut added = Vec::new();
    let mut tie =
        |asm: &mut AssemblyDocument, face: &GeomRef, p: Point3, n: Vector3, what: &str| -> bool {
            let best = |list: &[GeomRef]| {
                list.iter()
                    .filter_map(|h| {
                        let (q, m) = plane(asm, h)?;
                        (m.dot(&n).abs() > par).then(|| (h.clone(), m, m.dot(&(p - q)).abs()))
                    })
                    .min_by(|x, y| x.2.total_cmp(&y.2))
            };
            let Some((h, m, _)) = best(&held).or_else(|| best(&origin)) else {
                return false;
            };
            let kind = if m.dot(&n) < 0.0 {
                ConstraintKind::Mate
            } else {
                ConstraintKind::Flush
            };
            let mut c = Constraint::new(kind, h.clone(), face.clone());
            let Some(v) = value(asm, local, &c) else {
                return false;
            };
            c.value = v;
            let id = asm.add_constraint(c);
            let name = asm
                .constraint(id)
                .map(|c| c.name.clone())
                .unwrap_or_default();
            let to = match h.occurrence() {
                ASSEMBLY => "the assembly's origin".to_owned(),
                o => occ_name(asm, o),
            };
            added.push(format!("{name}: {} {what} {to}", occ_name(asm, occ)));
            true
        };
    let ends: Vec<_> = own
        .iter()
        .filter(|(_, _, n)| n.dot(d).abs() > par)
        .collect();
    if !ends
        .iter()
        .any(|(f, p, n)| tie(asm, &f.face, *p, *n, "slides from"))
    {
        return Err(format!(
            "nothing measures {}'s slide along that edge: it has no planar face square to the edge with a parallel plane to measure from; add a Slider joint first",
            occ_name(asm, occ)
        ));
    }
    if free {
        let mut first: Option<Vector3> = None;
        for (f, p, n) in own.iter().filter(|(_, _, n)| n.dot(d).abs() < 1e-6) {
            if first.is_some_and(|m| m.dot(n).abs() > par) {
                continue;
            }
            if tie(asm, &f.face, *p, *n, "slides on") {
                if first.is_some() {
                    break;
                }
                first = Some(*n);
            }
        }
    }
    Ok(added)
}

/// What [`make_motion`] did, for the status line and the log.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Made {
    /// The link's id.
    pub link: u32,
    /// Relationships it added (names), what each holds.
    pub added: Vec<String>,
}

fn occ_name(asm: &AssemblyDocument, id: u32) -> String {
    asm.find(id)
        .map_or_else(|| format!("#{id}"), |o| o.name.clone())
}

/// Adds a Motion link (Rotation or Rotation–Translation) from the Constrain dialog's picks,
/// with every relationship it needs: a turning side that nothing holds about its axis gets
/// an axis Mate with the round face it turns in (`partner` lists those, grounded first); a
/// sliding side (the rack) whose slide nothing measures gets a Mate / Flush of its end face
/// with a parallel plane of a grounded component (else of the assembly's origin), and when
/// nothing at all holds it, two more of its side faces, so that it slides on its line
/// ([`hold_slide`]; `planes` lists the components' planar faces). The driven side keeps where
/// it stands. `edit`: the link to replace (its id stays). Fails, with the assembly as it
/// was, when a side cannot be measured.
#[allow(clippy::too_many_arguments)]
pub fn make_motion(
    asm: &mut AssemblyDocument,
    local: &Local,
    partner: &Partner,
    planes: &[PlanarFace],
    kind: LinkKind,
    spec: &LinkSpec,
    edit: Option<u32>,
    tol: Real,
) -> Result<Made, String> {
    let mut work = asm.clone();
    let made = make_in(&mut work, local, partner, planes, kind, spec, edit, tol)?;
    *asm = work;
    Ok(made)
}

#[allow(clippy::too_many_arguments)]
fn make_in(
    asm: &mut AssemblyDocument,
    local: &Local,
    partner: &Partner,
    planes: &[PlanarFace],
    kind: LinkKind,
    spec: &LinkSpec,
    edit: Option<u32>,
    tol: Real,
) -> Result<Made, String> {
    let (oa, ob) = (spec.a.occurrence(), spec.b.occurrence());
    if oa == ASSEMBLY || ob == ASSEMBLY {
        return Err("pick faces or edges of components".into());
    }
    if oa == ob {
        return Err("pick the second selection on another component".into());
    }
    let ga = world(asm, local, &spec.a).ok_or("the first selection cannot be read")?;
    let gb = world(asm, local, &spec.b).ok_or("the second selection cannot be read")?;
    let ax_a =
        axis_of(&ga).ok_or("the first selection must be round (a face, an edge) or an axis")?;
    let mut made = Made::default();
    // The turn (or slide) of a side, measured by a relationship; a turning side that has
    // none gets an axis Mate with what it turns in.
    let mut turn_of = |asm: &mut AssemblyDocument,
                       occ: u32,
                       pick: &GeomRef,
                       ax: &Axis|
     -> Result<(u32, Real), String> {
        if asm.find(occ).is_some_and(|o| o.grounded) {
            return Err(format!(
                "{} is grounded: it cannot turn",
                occ_name(asm, occ)
            ));
        }
        if let Some(t) = turn_relation(asm, local, occ, ax, tol) {
            return Ok(t);
        }
        let Some((holder, face)) = partner(asm, occ, ax).into_iter().next() else {
            return Err(format!(
                "nothing holds {} about that axis: add a Rotational joint or a Mate of axes first",
                occ_name(asm, occ)
            ));
        };
        let id = asm.add_constraint(Constraint::new(ConstraintKind::Mate, face, pick.clone()));
        let name = asm
            .constraint(id)
            .map(|c| c.name.clone())
            .unwrap_or_default();
        made.added.push(format!(
            "{name}: {} turns about its axis in {}",
            occ_name(asm, occ),
            occ_name(asm, holder)
        ));
        turn_relation(asm, local, occ, ax, tol)
            .ok_or_else(|| format!("{name} does not measure the turn"))
    };
    let (driver, sa) = turn_of(asm, oa, &spec.a, &ax_a)?;
    let sign = if spec.reverse { -1.0 } else { 1.0 };
    let (driven, ratio) = match kind {
        LinkKind::Rotation => {
            let mut ax_b = axis_of(&gb)
                .ok_or("the second selection must be round (a face, an edge) or an axis")?;
            // Forward: the same way round about axes pointing the same way.
            if ax_b.d.dot(&ax_a.d) < 0.0 {
                ax_b.d = -ax_b.d;
            }
            let (driven, sb) = turn_of(asm, ob, &spec.b, &ax_b)?;
            (driven, sa * sb * sign * spec.ratio)
        }
        LinkKind::RotationTranslation => {
            let d =
                match gb {
                    Geom::Axis { d, .. } => d,
                    _ => return Err(
                        "the second selection must be a straight edge or an axis along the slide"
                            .into(),
                    ),
                };
            let d = d
                .try_normalize(1e-12)
                .ok_or("the second selection has no direction")?;
            if asm.find(ob).is_some_and(|o| o.grounded) {
                return Err(format!(
                    "{} is grounded: it cannot slide",
                    occ_name(asm, ob)
                ));
            }
            let (driven, sb) = match slide_relation(asm, local, ob, &d) {
                Some(x) => x,
                None => {
                    made.added.extend(hold_slide(asm, local, planes, ob, &d)?);
                    slide_relation(asm, local, ob, &d)
                        .ok_or("the added relationships do not measure the slide")?
                }
            };
            (driven, sa * sb * sign * spec.ratio / std::f64::consts::TAU)
        }
        _ => return Err("not a Motion link".into()),
    };
    if driver == driven {
        return Err("both selections are measured by the same relationship".into());
    }
    let (cx, cy) = (
        asm.constraint(driver).cloned().ok_or("lost")?,
        asm.constraint(driven).cloned().ok_or("lost")?,
    );
    let vx = value(asm, local, &cx).unwrap_or(cx.value);
    let vy = value(asm, local, &cy).unwrap_or(cy.value);
    let id = edit.unwrap_or_else(|| asm.motion.next_id());
    let link = MotionLink {
        id,
        driver,
        driven,
        kind,
        ratio,
        offset: vy - ratio * vx,
        cam: None,
        suppressed: false,
        last: Some(vx),
        spec: Some(spec.clone()),
    };
    match asm.motion.links.iter_mut().find(|l| Some(l.id) == edit) {
        Some(old) => *old = link,
        None => asm.motion.links.push(link),
    }
    made.link = id;
    Ok(made)
}

/// Adds a Transitional link from the Constrain dialog's picks: the first selection's face
/// (on the follower) keeps touching the cam's face chain — the second selection's face and
/// the faces tangent to it, `chain` (usually [`cam_chain`] of the cam's part) — along the
/// relationship that measures the follower's slide towards it. The chain is stored by
/// persistent name in the link's spec.
pub fn make_transitional(
    asm: &mut AssemblyDocument,
    local: &Local,
    chain: &dyn Fn(&GeomRef) -> Vec<String>,
    spec: &LinkSpec,
    edit: Option<u32>,
) -> Result<Made, String> {
    let (follower, cam) = (spec.a.occurrence(), spec.b.occurrence());
    if follower == ASSEMBLY || cam == ASSEMBLY || follower == cam {
        return Err(
            "pick a face of the follower, then a face of the cam on another component".into(),
        );
    }
    if asm.find(follower).is_some_and(|o| o.grounded) {
        return Err(format!(
            "{} is grounded: it cannot follow",
            occ_name(asm, follower)
        ));
    }
    let GeomRef::Face { name: first, .. } = &spec.b else {
        return Err("pick the first face of the cam's chain".into());
    };
    let mut spec = spec.clone();
    spec.chain = chain(&spec.b);
    if spec.chain.is_empty() {
        spec.chain = vec![first.clone()];
    }
    // The follower's slide: a Slider / Cylindrical joint or a Mate / Flush of planes.
    let driven = asm
        .constraints
        .iter()
        .filter(|c| !c.suppressed && c.uses(follower) && !c.uses(cam))
        .find(|c| {
            matches!(c.kind, ConstraintKind::Slider | ConstraintKind::Cylindrical)
                || (matches!(c.kind, ConstraintKind::Mate | ConstraintKind::Flush)
                    && !is_turn(c, local)
                    && value(asm, local, c).is_some())
        })
        .map(|c| c.id)
        .ok_or_else(|| {
            format!(
                "nothing measures {}'s slide: add a Slider joint (or a Mate it slides along) first",
                occ_name(asm, follower)
            )
        })?;
    let id = edit.unwrap_or_else(|| asm.motion.next_id());
    let link = MotionLink {
        id,
        driver: 0,
        driven,
        kind: LinkKind::Transitional,
        ratio: 0.0,
        offset: 0.0,
        cam: Some(cam),
        suppressed: false,
        last: None,
        spec: Some(spec),
    };
    match asm.motion.links.iter_mut().find(|l| Some(l.id) == edit) {
        Some(old) => *old = link,
        None => asm.motion.links.push(link),
    }
    Ok(Made {
        link: id,
        added: Vec::new(),
    })
}

/// Constraint Set: two UCS of two components made one — their XY, XZ and YZ planes Flush
/// (Inventor makes three relationships between the corresponding planes; ours are Flush,
/// since our Mate faces the normals against each other, which three planes of a right-handed
/// frame cannot all do). `a`, `b`: the UCS' ids (`UCS1`) on their occurrences. Returns the
/// relationships' ids.
pub fn constraint_set(
    asm: &mut AssemblyDocument,
    a: (u32, &[u32], &str),
    b: (u32, &[u32], &str),
) -> Result<Vec<u32>, String> {
    if a.0 == b.0 {
        return Err("pick the second UCS on another component".into());
    }
    let r = |(occ, sub, ucs): (u32, &[u32], &str), plane: &str| GeomRef::Work {
        occurrence: occ,
        sub: sub.to_vec(),
        id: format!("{ucs}:{plane}"),
    };
    Ok(["XY", "XZ", "YZ"]
        .into_iter()
        .map(|p| asm.add_constraint(Constraint::new(ConstraintKind::Flush, r(a, p), r(b, p))))
        .collect())
}

/// The UCS a work reference belongs to (`UCS1:XY` → `UCS1`, `UCS1` → `UCS1`).
pub fn ucs_of(r: &GeomRef) -> Option<(u32, Vec<u32>, String)> {
    let GeomRef::Work {
        occurrence,
        sub,
        id,
    } = r
    else {
        return None;
    };
    let base = id.split(':').next().unwrap_or(id);
    base.starts_with("UCS")
        .then(|| (*occurrence, sub.clone(), base.to_owned()))
}
