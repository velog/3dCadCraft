//! Recognize Features, stage 3: pockets, slots, steps and bosses of
//! imported bodies (`docs/spec/7.7b-feature-recognition.md`, stage 3).
//!
//! A **pocket** is a planar floor whose outer loop meets walls rising from
//! it (planes or cylinders parallel to the floor's normal) up to one plane
//! facing the same way: the entry. Edges of the floor on faces that go down
//! from it are open sides (a slot or step running out of the body). Inner
//! loops of the floor are islands, kept when they stand up to the entry. A
//! **through pocket** is an inner loop of a planar face whose walls run
//! down to a plane facing the other way. A **boss** is a planar top whose
//! walls go down to one plane facing the same way: its base.
//!
//! Each becomes a sketch of the exact outline (lines and arcs, shared
//! points, horizontal / vertical / tangent where the geometry says so) and
//! an Extrude: Cut from the entry plane to the depth (Through All for a
//! through pocket), Join from the base for a boss. The base body loses it
//! first by an Extrude of the same outline the other way: a pocket is filled
//! (Join), a boss cut off. Delete Face with Heal closes a hole but not a
//! pocket (the kernel's heal of a rectangular pocket gave a wrong body with
//! no error), hence the fill.

use super::*;
use crate::part::{
    Extent, ExtentDirection, ExtrudeFeature, Operation, ProfileRef, SketchOptions, SketchPlacement,
};

/// What kind of shape it is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShapeKind {
    /// A depression with a floor (closed, or open to the side: slot, step).
    Pocket,
    /// A depression through the body.
    Through,
    /// A shape standing up from a base.
    Boss,
}

/// A piece of an outline (world coordinates).
#[derive(Clone, Debug, PartialEq)]
pub enum Seg {
    /// A straight piece; `open`: it lies on a face of the body going away
    /// from the floor (the outline runs out of the body there): the face's
    /// outward normal.
    Line {
        /// Start.
        a: Point3,
        /// End.
        b: Point3,
        /// Outward normal of the open side.
        open: Option<Vector3>,
    },
    /// An arc of a circle about `c`, through `m`.
    Arc {
        /// Centre.
        c: Point3,
        /// Start.
        a: Point3,
        /// End.
        b: Point3,
        /// A point half way.
        m: Point3,
    },
    /// A whole circle.
    Circle {
        /// Centre.
        c: Point3,
        /// Radius.
        r: Real,
    },
}

/// A pocket, slot, step or boss found on an imported body.
#[derive(Clone, Debug, PartialEq)]
pub struct FoundShape {
    /// The body's persistent name.
    pub body: String,
    /// Pocket, through pocket or boss.
    pub kind: ShapeKind,
    /// Its faces (walls, floor or top).
    pub faces: Vec<FaceRef>,
    /// The face its sketch lies on (the entry plane; a boss: its base).
    pub sketch_face: String,
    /// The face the Extrude's end replaces (a pocket's floor, a boss's top),
    /// whose name later features must take from the Extrude.
    pub end_face: Option<String>,
    /// Outlines: the outer one, then islands.
    pub loops: Vec<Vec<Seg>>,
    /// A point inside the region to extrude (on the floor / top).
    pub seed: Point3,
    /// Depth (pocket), height (boss) or thickness (through), mm.
    pub depth: Real,
    /// The outline runs out of the body.
    pub open: bool,
    /// Size of the outline's box (for the label), mm.
    pub extent: (Real, Real),
}

impl FoundShape {
    /// The row's text.
    pub fn label(&self) -> String {
        let (a, b) = self.extent;
        let size = format!("{} × {}", num(a), num(b));
        let islands = match self.loops.len() - 1 {
            0 => String::new(),
            1 => ", 1 island".into(),
            n => format!(", {n} islands"),
        };
        match self.kind {
            ShapeKind::Pocket if self.open => {
                format!("Open pocket {size}, {} deep{islands}", num(self.depth))
            }
            ShapeKind::Pocket => format!("Pocket {size}, {} deep{islands}", num(self.depth)),
            ShapeKind::Through => format!("Through pocket {size}"),
            ShapeKind::Boss => format!("Boss {size}, {} high", num(self.depth)),
        }
    }
}

/// Height range of face `g` above the plane through `o` along `n`.
fn heights(body: &BRep, g: FaceId, o: &Point3, n: &Vector3) -> Option<(Real, Real)> {
    let m = body.face(g)?.mesh.as_ref()?;
    let h: Vec<Real> = m.positions.iter().map(|p| (p - o).dot(n)).collect();
    (!h.is_empty()).then(|| min_max(&h))
}

impl Ctx<'_> {
    /// A face parallel to `n`: a plane containing it or a cylinder along it.
    pub(super) fn along(&self, g: FaceId, n: &Vector3) -> bool {
        match surface_of(self.body, g) {
            Some(Surface::Plane(_)) => {
                !blends::free_form(self.body, g)
                    && self
                        .body
                        .face_plane(g)
                        .is_some_and(|pl| pl.normal.dot(n).abs() < 1e-6)
            }
            Some(Surface::Cylinder(c)) => c.axis.cross(n).norm() < 1e-6,
            _ => false,
        }
    }

    /// The outward plane of face `g` when it is planar (not free-form).
    pub(super) fn flat(&self, g: FaceId) -> Option<crate::kernel::Plane> {
        if !matches!(surface_of(self.body, g), Some(Surface::Plane(_)))
            || blends::free_form(self.body, g)
        {
            return None;
        }
        self.body.face_plane(g)
    }

    /// The walls reached from `start` over faces parallel to `n` whose
    /// heights above `o` lie in `[lo, hi]`.
    fn walls(&self, start: &[FaceId], o: &Point3, n: &Vector3, lo: Real, hi: Real) -> Vec<FaceId> {
        let t = self.tol * 10.0;
        let fits = |g: FaceId| {
            self.along(g, n)
                && heights(self.body, g, o, n).is_some_and(|(a, b)| a > lo - t && b < hi + t)
        };
        let mut w: Vec<FaceId> = start.iter().copied().filter(|&g| fits(g)).collect();
        let mut i = 0;
        while i < w.len() {
            for g in self.neighbours(w[i]) {
                if !w.contains(&g) && fits(g) {
                    w.push(g);
                }
            }
            i += 1;
        }
        w
    }

    /// The faces next to `walls` that are not walls nor in `except`.
    fn ends(&self, walls: &[FaceId], except: &[FaceId]) -> Vec<FaceId> {
        let mut v = Vec::new();
        for &w in walls {
            for g in self.neighbours(w) {
                if !walls.contains(&g) && !except.contains(&g) && !v.contains(&g) {
                    v.push(g);
                }
            }
        }
        v
    }

    /// The faces across loop `l` of face `f`.
    fn across(&self, f: FaceId, l: &crate::kernel::Loop) -> Vec<FaceId> {
        let mut v = Vec::new();
        for c in &l.coedges {
            if let Some(g) = self.other_face(c.edge, f)
                && !v.contains(&g)
            {
                v.push(g);
            }
        }
        v
    }

    /// Loop `l` of face `f` as pieces; a straight edge on one of `open`
    /// faces is an open side.
    pub(super) fn segments(
        &self,
        f: FaceId,
        l: &crate::kernel::Loop,
        open: &[FaceId],
    ) -> Result<Vec<Seg>, String> {
        let body = self.body;
        let mut v = Vec::new();
        for c in &l.coedges {
            let e = body.edge(c.edge).ok_or("an edge is missing")?;
            let (s, t) = match c.sense {
                crate::kernel::Sense::Same => (e.start, e.end),
                _ => (e.end, e.start),
            };
            let pa = body.vertex(s).ok_or("a vertex is missing")?.point;
            let pb = body.vertex(t).ok_or("a vertex is missing")?.point;
            match body.curve(e.curve).ok_or("a curve is missing")? {
                Curve::Line(_) => {
                    let side = self.other_face(c.edge, f).filter(|g| open.contains(g));
                    let open = match side {
                        Some(g) => Some(
                            self.flat(g)
                                .ok_or("it runs out over a curved face (not recognised yet)")?
                                .normal
                                .into_inner(),
                        ),
                        None => None,
                    };
                    v.push(Seg::Line { a: pa, b: pb, open });
                }
                Curve::Circle(k) => {
                    if self
                        .other_face(c.edge, f)
                        .is_some_and(|g| open.contains(&g))
                    {
                        return Err("it runs out over a curved face (not recognised yet)".into());
                    }
                    if s == t {
                        v.push(Seg::Circle {
                            c: k.center,
                            r: k.radius,
                        });
                    } else {
                        let m = k.point_at((e.range.min + e.range.max) / 2.0);
                        v.push(Seg::Arc {
                            c: k.center,
                            a: pa,
                            b: pb,
                            m,
                        });
                    }
                }
                _ => return Err("a spline edge in its outline (not recognised yet)".into()),
            }
        }
        Ok(v)
    }
}

/// The outline's box in the plane square to `n` (along its first line), longer side first.
fn extent(loops: &[Vec<Seg>], n: &Vector3) -> (Real, Real) {
    let u = loops
        .first()
        .and_then(|l| {
            l.iter().find_map(|s| match s {
                Seg::Line { a, b, .. } => Some((b - a).normalize()),
                _ => None,
            })
        })
        .unwrap_or_else(|| super::perpendicular(n));
    let v = n.cross(&u);
    let mut pts = Vec::new();
    for s in loops.first().into_iter().flatten() {
        match s {
            Seg::Line { a, b, .. } => pts.extend([*a, *b]),
            Seg::Arc { a, b, m, .. } => pts.extend([*a, *b, *m]),
            Seg::Circle { c, r } => {
                pts.extend([c + u * *r, c - u * *r, c + v * *r, c - v * *r]);
            }
        }
    }
    let us: Vec<Real> = pts.iter().map(|p| p.coords.dot(&u)).collect();
    let vs: Vec<Real> = pts.iter().map(|p| p.coords.dot(&v)).collect();
    let ((a, b), (c, d)) = (min_max(&us), min_max(&vs));
    // The longer side first.
    let (x, y) = (b - a, d - c);
    (x.max(y), x.min(y))
}

/// Finds pockets, through pockets and bosses on faces not in `taken`.
pub(super) fn find_shapes(
    ctx: &Ctx,
    imported: &dyn Fn(FaceId) -> bool,
    taken: &HashSet<FaceId>,
    found: &mut Found,
) {
    let body = ctx.body;
    let t = ctx.tol * 10.0;
    let mut faces: Vec<FaceId> = ctx.solid_of.keys().copied().collect();
    faces.sort();
    // Larger faces first: a slot's floor before its end wall, which would make
    // it a pocket cut in from the side.
    let area = |g: FaceId| -> Real {
        body.face(g).and_then(|x| x.mesh.as_ref()).map_or(0.0, |m| {
            m.triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| m.positions[i as usize]);
                    (b - a).cross(&(c - a)).norm()
                })
                .sum()
        })
    };
    let areas: HashMap<FaceId, Real> = faces.iter().map(|&g| (g, area(g))).collect();
    faces.sort_by(|a, b| areas[b].total_cmp(&areas[a]));
    let mut used: HashSet<FaceId> = HashSet::new();
    let push = |found: &mut Found,
                used: &mut HashSet<FaceId>,
                comp: Vec<FaceId>,
                res: Result<FoundShape, String>| {
        // An empty reason: not such a shape after all (nothing to say).
        if comp.iter().any(|g| used.contains(g) || taken.contains(g))
            || res.as_ref().is_err_and(String::is_empty)
        {
            return;
        }
        let refs: Vec<FaceRef> = comp.iter().filter_map(|&g| face_ref(body, g)).collect();
        match res {
            Ok(s) if comp.iter().all(|&g| imported(g)) => {
                used.extend(comp);
                found.shapes.push(s);
            }
            Ok(_) => found.left.push(LeftAlone {
                at: refs
                    .first()
                    .map_or(Point3::origin(), |r| Point3::from(r.hint)),
                faces: refs,
                reason: "it is not all of the import (a later feature made part of it)".into(),
            }),
            Err(reason) => {
                used.extend(comp);
                found.left.push(LeftAlone {
                    at: refs
                        .first()
                        .map_or(Point3::origin(), |r| Point3::from(r.hint)),
                    faces: refs,
                    reason,
                });
            }
        }
    };
    let name_of = |g: FaceId| body.face(g).and_then(|x| x.name.clone());
    let body_name = |g: FaceId| {
        ctx.solid_of
            .get(&g)
            .and_then(|&s| body.solid(s))
            .and_then(|s| s.name.clone())
            .unwrap_or_default()
    };
    // Pockets first (they hold their islands), then through pockets, then bosses.
    for pass in 0..3 {
        for &f in &faces {
            if taken.contains(&f) || used.contains(&f) || !imported(f) {
                continue;
            }
            let Some(pl) = ctx.flat(f) else { continue };
            let Some(face) = body.face(f) else { continue };
            let n = pl.normal.into_inner();
            let o = pl.origin;
            let outer = ctx.across(f, &face.outer);
            let class = |g: FaceId| -> Option<bool> {
                // Some(true): a wall rising from f, Some(false): a face going down.
                if !ctx.along(g, &n) {
                    return None;
                }
                let (lo, hi) = heights(body, g, &o, &n)?;
                if lo > -t && hi > t {
                    Some(true)
                } else if lo < -t {
                    // Down from f (a side the outline runs out over, or a wall going down).
                    Some(false)
                } else {
                    None
                }
            };
            let kinds: Vec<Option<bool>> = outer.iter().map(|&g| class(g)).collect();
            let rising: Vec<FaceId> = outer
                .iter()
                .zip(&kinds)
                .filter(|(_, k)| **k == Some(true))
                .map(|(g, _)| *g)
                .collect();
            // ---- a pocket on floor f
            if pass == 0 && !rising.is_empty() && kinds.iter().all(Option::is_some) {
                let walls = ctx.walls(&rising, &o, &n, 0.0, Real::INFINITY);
                let open: Vec<FaceId> = outer
                    .iter()
                    .zip(&kinds)
                    .filter(|(_, k)| **k == Some(false))
                    .map(|(g, _)| *g)
                    .collect();
                let mut except = vec![f];
                except.extend(open.iter().copied());
                let tops = ctx.ends(&walls, &except);
                let mut comp = walls.clone();
                comp.push(f);
                let res = (|| -> Result<FoundShape, String> {
                    let mut h = None;
                    for &g in &tops {
                        let q = ctx
                            .flat(g)
                            .filter(|q| q.normal.dot(&n) > 1.0 - 1e-9)
                            .ok_or(String::new())?;
                        let hg = (q.origin - o).dot(&n);
                        match h {
                            None => h = Some((hg, g)),
                            Some((h0, _)) if (hg - h0).abs() > t => {
                                return Err(String::new());
                            }
                            _ => {}
                        }
                    }
                    let (depth, entry) = h.ok_or(String::new())?;
                    let mut loops = vec![ctx.segments(f, &face.outer, &open)?];
                    // Islands standing up to the entry; holes in the floor stay theirs.
                    let mut islands = Vec::new();
                    for l in &face.inner {
                        let inner = ctx.across(f, l);
                        if inner.iter().all(|g| taken.contains(g)) {
                            continue;
                        }
                        if !inner.iter().all(|&g| class(g) == Some(true)) {
                            return Err(
                                "something is cut into its floor (not recognised yet)".into()
                            );
                        }
                        let iw = ctx.walls(&inner, &o, &n, 0.0, depth);
                        let it = ctx.ends(&iw, &[f]);
                        let full = it.iter().all(|&g| {
                            ctx.flat(g).is_some_and(|q| {
                                q.normal.dot(&n) > 1.0 - 1e-9
                                    && ((q.origin - o).dot(&n) - depth).abs() < t
                            })
                        });
                        if !full {
                            return Err(
                                "an island in it is lower than its edge (not recognised yet)"
                                    .into(),
                            );
                        }
                        islands.extend(iw);
                        islands.extend(it);
                        loops.push(ctx.segments(f, l, &[])?);
                    }
                    comp_extend(&mut comp, &islands);
                    Ok(FoundShape {
                        body: body_name(f),
                        kind: ShapeKind::Pocket,
                        faces: Vec::new(),
                        sketch_face: name_of(entry).ok_or("its entry face has no name")?,
                        end_face: name_of(f),
                        extent: extent(&loops, &n),
                        loops,
                        seed: face_ref(body, f).map_or(o, |r| Point3::from(r.hint)),
                        depth,
                        open: !open.is_empty(),
                    })
                })();
                let res = res.map(|mut s| {
                    s.faces = comp.iter().filter_map(|&g| face_ref(body, g)).collect();
                    s
                });
                push(found, &mut used, comp, res);
                continue;
            }
            // ---- through pockets in f's inner loops
            for l in face.inner.iter().filter(|_| pass == 1) {
                let inner = ctx.across(f, l);
                if inner.iter().any(|g| taken.contains(g) || used.contains(g))
                    || !inner.iter().all(|&g| class(g) == Some(false))
                {
                    continue;
                }
                let walls = ctx.walls(&inner, &o, &n, Real::NEG_INFINITY, 0.0);
                let exits = ctx.ends(&walls, &[f]);
                let mut depth = None;
                let mut ok = !exits.is_empty();
                for &g in &exits {
                    match ctx.flat(g).filter(|q| q.normal.dot(&n) < -1.0 + 1e-9) {
                        Some(q) => {
                            let d = -(q.origin - o).dot(&n);
                            if depth.is_some_and(|d0: Real| (d - d0).abs() > t) {
                                ok = false;
                            }
                            depth.get_or_insert(d);
                        }
                        None => ok = false,
                    }
                }
                let (Some(depth), true) = (depth, ok) else {
                    continue;
                };
                let res = (|| -> Result<FoundShape, String> {
                    let loops = vec![ctx.segments(f, l, &[])?];
                    let seed = loop_inside(&loops[0]).ok_or("its outline is too small")?;
                    Ok(FoundShape {
                        body: body_name(f),
                        kind: ShapeKind::Through,
                        faces: walls.iter().filter_map(|&g| face_ref(body, g)).collect(),
                        sketch_face: name_of(f).ok_or("its entry face has no name")?,
                        end_face: None,
                        extent: extent(&loops, &n),
                        loops,
                        seed,
                        depth,
                        open: false,
                    })
                })();
                push(found, &mut used, walls, res);
            }
            // ---- a boss with top f
            if pass == 2 && !outer.is_empty() && kinds.iter().all(|k| *k == Some(false)) {
                let walls = ctx.walls(&outer, &o, &n, Real::NEG_INFINITY, 0.0);
                let bases = ctx.ends(&walls, &[f]);
                let mut h = None;
                let mut ok = !bases.is_empty();
                for &g in &bases {
                    match ctx.flat(g).filter(|q| q.normal.dot(&n) > 1.0 - 1e-9) {
                        Some(q) => {
                            let d = -(q.origin - o).dot(&n);
                            if h.is_some_and(|(d0, _): (Real, FaceId)| (d - d0).abs() > t) {
                                ok = false;
                            }
                            h.get_or_insert((d, g));
                        }
                        None => ok = false,
                    }
                }
                let (Some((height, base)), true) = (h, ok) else {
                    continue;
                };
                let mut comp = walls.clone();
                comp.push(f);
                let res = (|| -> Result<FoundShape, String> {
                    // Holes in the top stay theirs; anything else in it is not ours yet.
                    for l in &face.inner {
                        if !ctx.across(f, l).iter().all(|g| taken.contains(g)) {
                            return Err("something is cut into its top (not recognised yet)".into());
                        }
                    }
                    let loops = vec![ctx.segments(f, &face.outer, &[])?];
                    Ok(FoundShape {
                        body: body_name(f),
                        kind: ShapeKind::Boss,
                        faces: comp.iter().filter_map(|&g| face_ref(body, g)).collect(),
                        sketch_face: name_of(base).ok_or("its base face has no name")?,
                        end_face: name_of(f),
                        extent: extent(&loops, &n),
                        loops,
                        seed: face_ref(body, f).map_or(o, |r| Point3::from(r.hint)),
                        depth: height,
                        open: false,
                    })
                })();
                push(found, &mut used, comp, res);
            }
        }
    }
}

fn comp_extend(comp: &mut Vec<FaceId>, more: &[FaceId]) {
    for &g in more {
        if !comp.contains(&g) {
            comp.push(g);
        }
    }
}

/// A point inside a closed outline: the middle of its points nudged in
/// from its first straight piece.
fn loop_inside(l: &[Seg]) -> Option<Point3> {
    match l.first()? {
        Seg::Circle { c, .. } => Some(*c),
        _ => {
            let pts: Vec<Point3> = l
                .iter()
                .filter_map(|s| match s {
                    Seg::Line { a, .. } | Seg::Arc { a, .. } => Some(*a),
                    Seg::Circle { .. } => None,
                })
                .collect();
            let n = pts.len() as Real;
            (n > 0.0).then(|| Point3::from(pts.iter().map(|p| p.coords).sum::<Vector3>() / n))
        }
    }
}

// --------------------------------------------------------------- build ---

/// How an outline is drawn: as found, or with its open sides pushed out by
/// `margin` (the tool then leaves the body there instead of running flush
/// with its face).
fn draw(
    p: &mut PartDocument,
    face: &str,
    loops: &[Vec<Seg>],
    margin: Option<Real>,
    tol: Real,
) -> Result<usize, String> {
    draw_on(p, SketchPlacement::on_face(face), loops, margin, tol)
}

/// [`draw`] on any placement; the part origin is projected and the sketch
/// dimensioned from it ([`dimension`]).
pub(super) fn draw_on(
    p: &mut PartDocument,
    placement: SketchPlacement,
    loops: &[Vec<Seg>],
    margin: Option<Real>,
    tol: Real,
) -> Result<usize, String> {
    let opts = SketchOptions {
        auto_project_origin: true,
        auto_reference_edges: false,
        ..SketchOptions::default()
    };
    let i = p.create_sketch(placement, &opts).map_err(err)?;
    let origin = p.sketches[i].projections.first().map(|x| x.point);
    let sk = &mut p.sketches[i].sketch;
    let plane = sk.plane.clone();
    let at = |q: &Point3| {
        let v = plane.project(q);
        crate::sketch::Point2::new(v.x, v.y)
    };
    let mut ids: Vec<(crate::sketch::Point2, crate::sketch::PointId)> = Vec::new();
    let mut point = |sk: &mut crate::sketch::Sketch, q: crate::sketch::Point2| {
        if let Some((_, id)) = ids.iter().find(|(x, _)| (x - q).norm() < tol) {
            return *id;
        }
        let id = sk.add_point(q);
        ids.push((q, id));
        id
    };
    for l in loops {
        let mut ents: Vec<(crate::sketch::EntityId, bool)> = Vec::new();
        for s in l {
            match s {
                Seg::Line { a, b, open } => {
                    let (pa, pb) = (at(a), at(b));
                    match (open, margin) {
                        (Some(w), Some(m)) => {
                            let d = plane.project(&(Point3::origin() + w * m));
                            let z = plane.project(&Point3::origin());
                            let d = d - z;
                            let (qa, qb) = (pa + d, pb + d);
                            let ids4 = [point(sk, pa), point(sk, qa), point(sk, qb), point(sk, pb)];
                            for k in 0..3 {
                                let e = sk.add_line_between(ids4[k], ids4[k + 1]).map_err(err)?;
                                ents.push((e, true));
                            }
                        }
                        _ => {
                            let (ia, ib) = (point(sk, pa), point(sk, pb));
                            let e = sk.add_line_between(ia, ib).map_err(err)?;
                            ents.push((e, true));
                        }
                    }
                }
                Seg::Arc { c, a, b, m } => {
                    let (pc, pa, pb, pm) = (at(c), at(a), at(b), at(m));
                    let ang = |q: crate::sketch::Point2| (q.y - pc.y).atan2(q.x - pc.x);
                    let tau = std::f64::consts::TAU;
                    let ccw = |from: Real, to: Real| (to - from).rem_euclid(tau);
                    // Counter-clockwise from a reaches m before b, or the other way round.
                    let forward = ccw(ang(pa), ang(pm)) < ccw(ang(pa), ang(pb));
                    let ic = point(sk, pc);
                    let (ia, ib) = (point(sk, pa), point(sk, pb));
                    let e = if forward {
                        sk.add_arc(ic, ia, ib)
                    } else {
                        sk.add_arc(ic, ib, ia)
                    }
                    .map_err(err)?;
                    ents.push((e, false));
                }
                Seg::Circle { c, r } => {
                    let ic = point(sk, at(c));
                    sk.add_circle_at(ic, *r).map_err(err)?;
                }
            }
        }
        // Horizontal / vertical lines, tangent joints.
        for (k, &(e, line)) in ents.iter().enumerate() {
            if line
                && let Some(crate::sketch::Entity::Line { start, end }) = sk.entity(e).cloned()
                && let (Some(a), Some(b)) = (sk.point(start), sk.point(end))
            {
                let d = b.position - a.position;
                let c = if d.y.abs() < 1e-9 * d.norm().max(1.0) {
                    Some(crate::sketch::Constraint::Horizontal { line: e })
                } else if d.x.abs() < 1e-9 * d.norm().max(1.0) {
                    Some(crate::sketch::Constraint::Vertical { line: e })
                } else {
                    None
                };
                if let Some(c) = c {
                    let _ = sk.add_constraint(c);
                }
            }
            let (next, nline) = ents[(k + 1) % ents.len()];
            if ents.len() > 1 && line != nline && tangent_joint(sk, e, next) {
                let _ = sk.add_tangent(e, next);
            }
        }
    }
    dimension(sk, origin, tol);
    Ok(i)
}

/// Dimensions sketch `i` of `p` ([`dimension`]) from the part origin,
/// projected into it first when it is not there.
pub(super) fn dimension_sketch(p: &mut PartDocument, i: usize, tol: Real) {
    let Some(ps) = p.sketches.get_mut(i) else {
        return;
    };
    let origin = ps
        .projections
        .iter()
        .find(|x| x.source == crate::part::placement::PointRef::PartOrigin)
        .map(|x| x.point);
    let origin = origin.unwrap_or_else(|| {
        let at = ps.sketch.plane.project(&Point3::origin());
        let point = ps.sketch.add_fixed_point(at);
        ps.projections.push(crate::part::Projection {
            point,
            source: crate::part::placement::PointRef::PartOrigin,
        });
        point
    });
    dimension(&mut ps.sketch, Some(origin), tol);
}

/// Dimensions a drawn outline as far as it is free: diameters and radii,
/// lengths of lines (horizontal / vertical ones as such), angles between
/// slanted neighbours, then the points' places from `origin` (a horizontal
/// / vertical distance, or lined up with it). Each goes in only when it is
/// independent of what is there ([`crate::sketch::Sketch::add_if_independent`]),
/// so nothing is redundant; the values are the geometry's own.
pub(super) fn dimension(
    sk: &mut crate::sketch::Sketch,
    origin: Option<crate::sketch::PointId>,
    tol: Real,
) {
    use crate::sketch::{Constraint as C, Entity};
    let pos = |sk: &crate::sketch::Sketch, id| sk.point(id).map(|x| x.position);
    let mut cands: Vec<C> = Vec::new();
    let ents: Vec<(crate::sketch::EntityId, Entity)> =
        sk.entities().map(|(id, e)| (id, e.clone())).collect();
    for (id, e) in &ents {
        match *e {
            Entity::Circle { radius, .. } => cands.push(C::Diameter {
                circle: *id,
                value: 2.0 * radius,
            }),
            Entity::Arc { center, start, .. } => {
                if let (Some(c), Some(a)) = (pos(sk, center), pos(sk, start)) {
                    cands.push(C::Radius {
                        circle: *id,
                        value: (a - c).norm(),
                    });
                }
            }
            _ => {}
        }
    }
    let mut slanted = Vec::new();
    for (id, e) in &ents {
        let Entity::Line { start, end } = *e else {
            continue;
        };
        let (Some(a), Some(b)) = (pos(sk, start), pos(sk, end)) else {
            continue;
        };
        let d = b - a;
        if d.norm() < tol {
            continue;
        }
        if d.y.abs() < 1e-9 * d.norm() {
            let (l, r) = if d.x > 0.0 {
                (start, end)
            } else {
                (end, start)
            };
            cands.push(C::HorizontalDistance {
                a: l,
                b: r,
                value: d.x.abs(),
            });
        } else if d.x.abs() < 1e-9 * d.norm() {
            let (l, r) = if d.y > 0.0 {
                (start, end)
            } else {
                (end, start)
            };
            cands.push(C::VerticalDistance {
                a: l,
                b: r,
                value: d.y.abs(),
            });
        } else {
            cands.push(C::Distance {
                a: start,
                b: end,
                value: d.norm(),
            });
            slanted.push((*id, start, end));
        }
    }
    // A slanted line's angle to a neighbour (any line sharing a point).
    for &(id, s0, e0) in &slanted {
        let other = ents.iter().find_map(|(o, e)| match *e {
            Entity::Line { start, end }
                if *o != id && [start, end].iter().any(|q| *q == s0 || *q == e0) =>
            {
                Some(*o)
            }
            _ => None,
        });
        if let Some(o) = other {
            let mut c = C::Angle {
                a: o,
                b: id,
                value: 0.0,
                supplement: false,
            };
            if let Some(v) = c.measure(sk) {
                if let Some(x) = c.value_mut() {
                    *x = v;
                }
                cands.push(c);
            }
        }
    }
    // Places from the origin, the points nearest it first.
    if let Some(o) = origin.and_then(|o| pos(sk, o).map(|q| (o, q))) {
        let mut pts: Vec<(crate::sketch::PointId, crate::sketch::Point2)> = sk
            .points()
            .filter(|(id, x)| *id != o.0 && !x.fixed)
            .map(|(id, x)| (id, x.position))
            .collect();
        pts.sort_by(|a, b| (a.1 - o.1).norm().total_cmp(&(b.1 - o.1).norm()));
        for (id, q) in pts {
            let d = q - o.1;
            cands.push(if d.x.abs() < tol {
                C::VerticalPoints { a: o.0, b: id }
            } else if d.x > 0.0 {
                C::HorizontalDistance {
                    a: o.0,
                    b: id,
                    value: d.x,
                }
            } else {
                C::HorizontalDistance {
                    a: id,
                    b: o.0,
                    value: -d.x,
                }
            });
            cands.push(if d.y.abs() < tol {
                C::HorizontalPoints { a: o.0, b: id }
            } else if d.y > 0.0 {
                C::VerticalDistance {
                    a: o.0,
                    b: id,
                    value: d.y,
                }
            } else {
                C::VerticalDistance {
                    a: id,
                    b: o.0,
                    value: -d.y,
                }
            });
        }
    }
    for c in &mut cands {
        let angle = matches!(c, C::Angle { .. });
        if let Some(v) = c.value_mut() {
            *v = if angle {
                rounded(v.to_degrees()).to_radians()
            } else {
                rounded(*v)
            };
        }
    }
    // One rank pass over every candidate (two solves per candidate took
    // minutes on a turned shaft's section of 750 curves).
    let (chosen, _) = sk.independent_constraints(&cands);
    for i in chosen {
        let _ = sk.add_constraint(cands[i].clone());
    }
}

/// Decimals of a recognised dimension (mm, degrees).
const PRECISION: i32 = 4;

/// How far a value read off the geometry may be from the rounded one (mm,
/// degrees): the kernel's own vertices sit about 1e-6 off.
const SNAP: Real = 2e-5;

/// `v` with the fewest decimals (up to [`PRECISION`]) that it lies within
/// [`SNAP`] of, else `v` itself: 59.99999 becomes 60, 2.8284271 stays.
pub(super) fn rounded(v: Real) -> Real {
    (0..=PRECISION)
        .map(|d| {
            let f = 10f64.powi(d);
            (v * f).round() / f
        })
        .find(|r| (r - v).abs() < SNAP)
        .unwrap_or(v)
}

/// Whether a line and an arc meet tangentially at a shared point.
fn tangent_joint(
    sk: &crate::sketch::Sketch,
    a: crate::sketch::EntityId,
    b: crate::sketch::EntityId,
) -> bool {
    use crate::sketch::Entity;
    let pos = |id| sk.point(id).map(|x| x.position);
    let (line, arc) = match (sk.entity(a), sk.entity(b)) {
        (Some(l @ Entity::Line { .. }), Some(c @ Entity::Arc { .. }))
        | (Some(c @ Entity::Arc { .. }), Some(l @ Entity::Line { .. })) => (l.clone(), c.clone()),
        _ => return false,
    };
    let (
        Entity::Line { start, end },
        Entity::Arc {
            center,
            start: s,
            end: t,
        },
    ) = (line, arc)
    else {
        return false;
    };
    let shared = [start, end].into_iter().find(|p| *p == s || *p == t);
    let (Some(q), Some(c), Some(p0), Some(p1)) =
        (shared.and_then(pos), pos(center), pos(start), pos(end))
    else {
        return false;
    };
    let d = (p1 - p0).normalize();
    let r = (q - c).normalize();
    d.dot(&r).abs() < 1e-6
}

/// The region of sketch `i` holding `seed` (else the largest).
pub(super) fn region_at(p: &PartDocument, i: usize, seed: &Point3) -> Option<ProfileRef> {
    let sk = &p.sketches[i].sketch;
    let q = sk.plane.project(seed);
    let q = crate::sketch::Point2::new(q.x, q.y);
    let regions = sk.regions();
    let r = regions
        .iter()
        .find(|r| r.contains(q))
        .or_else(|| regions.iter().max_by(|a, b| a.area().total_cmp(&b.area())))?;
    Some(ProfileRef::of(r, r.interior_point()))
}

fn extrude(
    p: &mut PartDocument,
    s: &FoundShape,
    face: &str,
    margin: Option<Real>,
    (op, direction, extent, depth): (Operation, ExtentDirection, Extent, Real),
    loops: &[Vec<Seg>],
    tol: Real,
) -> Result<String, String> {
    let i = draw(p, face, loops, margin, tol)?;
    let prof = region_at(p, i, &s.seed).ok_or("its outline makes no region")?;
    let mut e = ExtrudeFeature::new(vec![prof], depth);
    e.operation = op;
    e.direction = direction;
    e.extent = extent;
    e.solids = vec![s.body.clone()];
    let id = p.add_extrude(i, e).map_err(err)?;
    if let Some(h) = p.feature_health.get(&id) {
        return Err(format!("the extrusion does not rebuild: {h}"));
    }
    Ok(id)
}

/// Takes shape `s` off the base body: a pocket filled, a boss cut off.
pub(super) fn remove(
    p: &mut PartDocument,
    s: &FoundShape,
    face: &str,
    tol: Real,
) -> Result<String, String> {
    let outer = &s.loops[..1];
    match s.kind {
        ShapeKind::Pocket => extrude(
            p,
            s,
            face,
            None,
            (
                Operation::Join,
                ExtentDirection::Flipped,
                Extent::Distance,
                s.depth,
            ),
            outer,
            tol,
        ),
        ShapeKind::Through => extrude(
            p,
            s,
            face,
            None,
            (
                Operation::Join,
                ExtentDirection::Flipped,
                Extent::Distance,
                s.depth,
            ),
            outer,
            tol,
        ),
        // Past its top: the tool's cap is not flush with it.
        ShapeKind::Boss => extrude(
            p,
            s,
            face,
            None,
            (
                Operation::Cut,
                ExtentDirection::Default,
                Extent::Distance,
                s.depth * 1.5,
            ),
            outer,
            tol,
        ),
    }
}

/// Makes shape `s` again (its sketch on `face`, the entry / base after the
/// renames of earlier shapes); `margin` pushes open sides out.
pub(super) fn make(
    p: &mut PartDocument,
    s: &FoundShape,
    face: &str,
    margin: Real,
    tol: Real,
) -> Result<String, String> {
    match s.kind {
        ShapeKind::Pocket => extrude(
            p,
            s,
            face,
            s.open.then_some(margin),
            (
                Operation::Cut,
                ExtentDirection::Flipped,
                Extent::Distance,
                s.depth,
            ),
            &s.loops,
            tol,
        ),
        ShapeKind::Through => extrude(
            p,
            s,
            face,
            None,
            (
                Operation::Cut,
                ExtentDirection::Flipped,
                Extent::ThroughAll,
                s.depth,
            ),
            &s.loops,
            tol,
        ),
        ShapeKind::Boss => extrude(
            p,
            s,
            face,
            None,
            (
                Operation::Join,
                ExtentDirection::Default,
                Extent::Distance,
                s.depth,
            ),
            &s.loops,
            tol,
        ),
    }
}
