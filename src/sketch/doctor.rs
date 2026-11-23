//! **Sketch Doctor** (spec 1.9a): finds what keeps a sketch from giving closed profiles, or makes
//! it fragile, and repairs it.
//!
//! [`Sketch::diagnose`] lists [`Problem`]s: open ends, gaps between ends (and ends that stop short
//! of a curve), open loops, curves that dangle out of a closed region or overshoot a crossing,
//! duplicate and overlapping curves, tiny curves, self-intersecting loops and splines, points that
//! lie on one another without a Coincident constraint, redundant and conflicting constraints. Each
//! problem names its curves, points and constraints, a place to show, and the treatments that
//! repair it; the first treatment of a [`Problem::safe`] problem is unambiguous ("Fix All Safe").
//!
//! [`Sketch::treat`] applies one [`Treatment`] and solves; when the solve fails or the sketch gains
//! a redundant equation, the sketch is left exactly as it was (rule 5).
//!
//! Construction curves never form profiles and are not examined for openness; curves listed in
//! [`DoctorOptions::ignore`] (projected / reference geometry) still bound regions but their ends
//! are not reported.

use std::collections::HashMap;

use super::{
    Constraint, ConstraintId, Entity, EntityId, Point2, PointId, ProfileCurve, SketchError,
    SolveStatus, Style,
};
use super::{Sketch, modify::Geom};
use crate::kernel::Real;

/// Which tests run and how far apart "near" is (Inventor's Diagnose Sketch choices).
#[derive(Clone, Debug, PartialEq)]
pub struct DoctorOptions {
    /// Ends closer than this (mm) count as a gap to close; farther ones as open ends.
    pub gap: Real,
    /// Curves shorter than this (mm) are tiny.
    pub tiny: Real,
    /// Curves whose ends are not reported (projected / reference geometry).
    pub ignore: Vec<EntityId>,
    /// Open ends, gaps, open loops, dangling curves and overshoots.
    pub open: bool,
    /// Duplicate and overlapping curves.
    pub overlap: bool,
    /// Points on one another without a Coincident constraint.
    pub coincident: bool,
    /// Self-intersecting loops and splines.
    pub self_intersect: bool,
    /// Tiny curves.
    pub tiny_curves: bool,
    /// Redundant and conflicting constraints (solves the sketch once per constraint).
    pub constraints: bool,
}

impl Default for DoctorOptions {
    fn default() -> Self {
        DoctorOptions {
            gap: 0.1,
            tiny: 0.01,
            ignore: Vec::new(),
            open: true,
            overlap: true,
            coincident: true,
            self_intersect: true,
            tiny_curves: true,
            constraints: true,
        }
    }
}

/// What is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemKind {
    /// Two open ends a little apart (the gap is [`Problem::size`]).
    Gap,
    /// An open end that stops short of (or a hair past) another curve.
    EndNearCurve,
    /// A chain of curves whose two ends are open: no closed loop.
    OpenLoop,
    /// A curve sticking out of a closed region, ending in an open end.
    Dangling,
    /// A curve running past a crossing into an open end.
    Overshoot,
    /// A single curve with open ends, connected to nothing.
    OpenEnd,
    /// Two curves on the same path.
    Duplicate,
    /// Two curves partly on the same path.
    Overlap,
    /// A curve shorter than the tiny limit.
    Tiny,
    /// A closed loop whose curves cross each other, or a spline crossing itself.
    SelfIntersection,
    /// Two points at one place without a Coincident constraint.
    LooseCoincidence,
    /// Constraints that repeat what others already say.
    Redundant,
    /// Constraints that cannot hold together (the sketch does not solve).
    Conflict,
}

impl ProblemKind {
    /// Every kind, in the order the list shows them.
    pub const ALL: [ProblemKind; 13] = [
        ProblemKind::Conflict,
        // Duplicates first: a doubled curve hides the open ends next to it.
        ProblemKind::Duplicate,
        ProblemKind::Gap,
        ProblemKind::EndNearCurve,
        ProblemKind::OpenLoop,
        ProblemKind::Dangling,
        ProblemKind::Overshoot,
        ProblemKind::OpenEnd,
        ProblemKind::Overlap,
        ProblemKind::Tiny,
        ProblemKind::SelfIntersection,
        ProblemKind::LooseCoincidence,
        ProblemKind::Redundant,
    ];

    /// The problem's name in the list.
    pub fn title(self) -> &'static str {
        match self {
            ProblemKind::Gap => "Gap between ends",
            ProblemKind::EndNearCurve => "End short of a curve",
            ProblemKind::OpenLoop => "Open loop",
            ProblemKind::Dangling => "Dangling curve",
            ProblemKind::Overshoot => "Overshooting end",
            ProblemKind::OpenEnd => "Curve not in a closed loop",
            ProblemKind::Duplicate => "Duplicate curves",
            ProblemKind::Overlap => "Overlapping curves",
            ProblemKind::Tiny => "Tiny curve",
            ProblemKind::SelfIntersection => "Self-intersecting loop",
            ProblemKind::LooseCoincidence => "Missing coincident constraint",
            ProblemKind::Redundant => "Redundant constraints",
            ProblemKind::Conflict => "Conflicting constraints",
        }
    }

    /// Whether it stops a closed profile (an error) rather than only being untidy (a warning).
    pub fn is_error(self) -> bool {
        matches!(
            self,
            ProblemKind::Gap
                | ProblemKind::EndNearCurve
                | ProblemKind::OpenLoop
                | ProblemKind::Duplicate
                | ProblemKind::Overlap
                | ProblemKind::SelfIntersection
                | ProblemKind::Conflict
        )
    }
}

/// One repair.
#[derive(Clone, Debug, PartialEq)]
pub enum Treatment {
    /// A Coincident constraint between two ends: the solver brings them together.
    Join(PointId, PointId),
    /// A new line between two ends (the gap stays as it is, bridged).
    Connect(PointId, PointId),
    /// The end put on the curve (point-on-curve constraint).
    OnCurve {
        /// The end.
        point: PointId,
        /// The curve.
        curve: EntityId,
    },
    /// The curve's end nearest `at` extended to the next curve.
    Extend {
        /// The line or arc.
        curve: EntityId,
        /// Its end to extend.
        at: Point2,
    },
    /// Pieces cut away: each curve trimmed at the point (a whole curve, when nothing crosses it).
    Trim(Vec<(EntityId, Point2)>),
    /// Curves deleted (points no other curve uses go with them).
    Delete(Vec<EntityId>),
    /// A tiny line or arc deleted and its ends joined.
    Collapse(EntityId),
    /// A constraint deleted.
    Remove(ConstraintId),
}

impl Treatment {
    /// The treatment's button text.
    pub fn label(&self) -> &'static str {
        match self {
            Treatment::Join(..) => "Close Gap",
            Treatment::Connect(..) => "Close Loop with a Line",
            Treatment::OnCurve { .. } => "Put End on Curve",
            Treatment::Extend { .. } => "Extend to Curve",
            Treatment::Trim(..) => "Trim",
            Treatment::Delete(..) => "Delete Curve",
            Treatment::Collapse(..) => "Delete and Join Ends",
            Treatment::Remove(..) => "Delete Constraint",
        }
    }
}

/// A problem found by [`Sketch::diagnose`].
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    /// What is wrong.
    pub kind: ProblemKind,
    /// The curves involved.
    pub entities: Vec<EntityId>,
    /// The points involved.
    pub points: Vec<PointId>,
    /// The constraints involved.
    pub constraints: Vec<ConstraintId>,
    /// Where to look (sketch coordinates).
    pub at: Point2,
    /// A size worth showing: the gap, the curve's length (mm), or a count.
    pub size: Option<Real>,
    /// Repairs, the recommended one first.
    pub treatments: Vec<Treatment>,
    /// The first treatment is unambiguous and safe to apply without asking.
    pub safe: bool,
}

impl Problem {
    /// One line for the list: the kind and what it concerns.
    pub fn text(&self) -> String {
        let n = self.entities.len();
        let detail = match self.kind {
            ProblemKind::Gap => format!("{:.4} mm apart", self.size.unwrap_or(0.0)),
            ProblemKind::EndNearCurve => {
                format!("{:.4} mm from the curve", self.size.unwrap_or(0.0))
            }
            ProblemKind::OpenLoop => {
                format!("{n} curves, ends {:.3} mm apart", self.size.unwrap_or(0.0))
            }
            ProblemKind::Dangling | ProblemKind::Overshoot => {
                format!("{:.3} mm long", self.size.unwrap_or(0.0))
            }
            ProblemKind::Tiny => format!("{:.5} mm long", self.size.unwrap_or(0.0)),
            ProblemKind::Redundant | ProblemKind::Conflict => {
                format!("{} constraints", self.constraints.len())
            }
            ProblemKind::LooseCoincidence => format!("{} points", self.points.len()),
            _ => format!("{n} curves"),
        };
        format!("{}: {detail}", self.kind.title())
    }

    /// The treatment "Fix All Safe" would apply.
    pub fn safe_treatment(&self) -> Option<&Treatment> {
        self.treatments.first().filter(|_| self.safe)
    }
}

/// Union-find over indices.
struct Groups(Vec<usize>);

impl Groups {
    fn new(n: usize) -> Self {
        Groups((0..n).collect())
    }
    fn find(&mut self, i: usize) -> usize {
        let mut r = i;
        while self.0[r] != r {
            r = self.0[r];
        }
        let mut j = i;
        while self.0[j] != r {
            let next = self.0[j];
            self.0[j] = r;
            j = next;
        }
        r
    }
    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0[a.max(b)] = a.min(b);
        }
    }
}

/// Pairs of points closer than `r` (a grid of cells `r` wide, so large sketches stay linear).
fn near_pairs(pts: &[Point2], r: Real) -> Vec<(usize, usize, Real)> {
    let r = r.max(1e-12);
    let cell = |p: &Point2| ((p.x / r).floor() as i64, (p.y / r).floor() as i64);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    for (i, p) in pts.iter().enumerate() {
        grid.entry(cell(p)).or_default().push(i);
    }
    let mut out = Vec::new();
    for (i, p) in pts.iter().enumerate() {
        let (cx, cy) = cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for &j in grid.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                    if j > i {
                        let d = (pts[j] - p).norm();
                        if d <= r {
                            out.push((i, j, d));
                        }
                    }
                }
            }
        }
    }
    out
}

/// Distance from `p` to a polyline, and the nearest point.
fn polyline_distance(pts: &[Point2], p: Point2) -> (Real, Point2) {
    let mut best = (Real::MAX, p);
    for w in pts.windows(2) {
        let d = w[1] - w[0];
        let t = ((p - w[0]).dot(&d) / d.norm_squared().max(1e-300)).clamp(0.0, 1.0);
        let q = w[0] + d * t;
        let dist = (p - q).norm();
        if dist < best.0 {
            best = (dist, q);
        }
    }
    best
}

/// Do segments `a0 a1` and `b0 b1` cross (properly, not at their ends)?
fn segments_cross(a0: Point2, a1: Point2, b0: Point2, b1: Point2) -> Option<Point2> {
    let r = a1 - a0;
    let s = b1 - b0;
    let den = r.perp(&s);
    if den.abs() < 1e-300 {
        return None;
    }
    let t = (b0 - a0).perp(&s) / den;
    let u = (b0 - a0).perp(&r) / den;
    let e = 1e-9;
    (t > e && t < 1.0 - e && u > e && u < 1.0 - e).then(|| a0 + r * t)
}

/// One end of a profile curve: the point and the curve.
#[derive(Clone, Copy)]
struct EndUse {
    point: PointId,
    entity: EntityId,
    at: Point2,
}

impl Sketch {
    /// The sketch's size, for tolerances: its largest coordinate, at least 1 mm.
    fn doctor_scale(&self) -> Real {
        self.points()
            .map(|(_, p)| p.position.coords.amax())
            .fold(1.0, Real::max)
    }

    /// Lists the sketch's problems (spec 1.9a §3), errors first. Nothing changes.
    pub fn diagnose(&self, o: &DoctorOptions) -> Vec<Problem> {
        let mut out = Vec::new();
        if o.constraints {
            self.diagnose_constraints(&mut out);
        }
        if o.open {
            self.diagnose_open(o, &mut out);
        }
        if o.overlap {
            self.diagnose_overlaps(&mut out);
        }
        if o.tiny_curves {
            self.diagnose_tiny(o, &mut out);
        }
        if o.self_intersect {
            self.diagnose_self_intersections(&mut out);
        }
        if o.coincident {
            self.diagnose_coincidences(&mut out);
        }
        out.sort_by_key(|p| {
            ProblemKind::ALL
                .iter()
                .position(|k| *k == p.kind)
                .unwrap_or(usize::MAX)
        });
        out
    }

    /// Curves that make profiles (not construction).
    fn profile_curves(&self) -> Vec<EntityId> {
        self.entities()
            .filter(|(id, _)| self.style(*id) != Style::Construction)
            .map(|(id, _)| id)
            .collect()
    }

    /// The ends of the profile curves (a closed spline's shared point counts twice).
    fn end_uses(&self) -> Vec<EndUse> {
        let mut out = Vec::new();
        for e in self.profile_curves() {
            for p in self.entity(e).map(Entity::endpoints).unwrap_or_default() {
                if let Some(q) = self.point(p) {
                    out.push(EndUse {
                        point: p,
                        entity: e,
                        at: q.position,
                    });
                }
            }
        }
        out
    }

    /// Groups of end uses that meet: the same point, a Coincident constraint, or the same place.
    fn end_groups(&self, uses: &[EndUse], join: Real) -> Groups {
        let mut g = Groups::new(uses.len());
        let mut by_point: HashMap<PointId, usize> = HashMap::new();
        for (i, u) in uses.iter().enumerate() {
            if let Some(&j) = by_point.get(&u.point) {
                g.join(i, j);
            } else {
                by_point.insert(u.point, i);
            }
        }
        for (_, c) in self.constraints() {
            if let Constraint::Coincident { a, b } = *c
                && let (Some(&i), Some(&j)) = (by_point.get(&a), by_point.get(&b))
            {
                g.join(i, j);
            }
        }
        let pts: Vec<Point2> = uses.iter().map(|u| u.at).collect();
        for (i, j, _) in near_pairs(&pts, join) {
            g.join(i, j);
        }
        g
    }

    /// Distance from `p` to curve `e` and the nearest point on it.
    fn distance_to(&self, e: EntityId, p: Point2) -> Option<(Real, Point2)> {
        match Geom::of(self, e) {
            Ok(Geom::Seg(a, b)) => {
                let d = b - a;
                let t = ((p - a).dot(&d) / d.norm_squared().max(1e-300)).clamp(0.0, 1.0);
                let q = a + d * t;
                Some(((p - q).norm(), q))
            }
            Ok(g @ Geom::Circle { c, r }) | Ok(g @ Geom::Arc { c, r, .. }) => {
                let dir = p - c;
                let on = if dir.norm() < 1e-300 {
                    c + super::Vector2::new(r, 0.0)
                } else {
                    c + dir.normalize() * r
                };
                if g.contains(on) {
                    return Some(((p - on).norm(), on));
                }
                let pts = self.curve_of(e)?;
                let (s, t) = (pts.start(), pts.end());
                Some(if (p - s).norm() <= (p - t).norm() {
                    ((p - s).norm(), s)
                } else {
                    ((p - t).norm(), t)
                })
            }
            Err(_) => {
                let c = self.curve_of(e)?;
                Some(polyline_distance(&c.sample(1e-4 * self.doctor_scale()), p))
            }
        }
    }

    /// Open ends, gaps, open loops, dangling curves and overshoots.
    fn diagnose_open(&self, o: &DoctorOptions, out: &mut Vec<Problem>) {
        let scale = self.doctor_scale();
        let join = 1e-6 * scale;
        let uses = self.end_uses();
        let mut groups = self.end_groups(&uses, join);
        let mut count: HashMap<usize, usize> = HashMap::new();
        for i in 0..uses.len() {
            *count.entry(groups.find(i)).or_default() += 1;
        }
        let curves = self.profile_curves();
        // An end alone in its group, not on another curve, not on a reference curve.
        let mut open: Vec<usize> = Vec::new();
        for (i, u) in uses.iter().enumerate() {
            if count[&groups.find(i)] != 1 || o.ignore.contains(&u.entity) {
                continue;
            }
            let on_other = curves.iter().any(|&e| {
                e != u.entity && self.distance_to(e, u.at).is_some_and(|(d, _)| d <= join)
            });
            if !on_other {
                open.push(i);
            }
        }
        let mut handled = vec![false; uses.len()];
        // Gaps between two open ends of different curves, nearest first.
        let pts: Vec<Point2> = open.iter().map(|&i| uses[i].at).collect();
        let mut pairs = near_pairs(&pts, o.gap);
        pairs.sort_by(|a, b| a.2.total_cmp(&b.2));
        for (a, b, d) in pairs {
            let (ia, ib) = (open[a], open[b]);
            if handled[ia] || handled[ib] || uses[ia].entity == uses[ib].entity {
                continue;
            }
            handled[ia] = true;
            handled[ib] = true;
            let (pa, pb) = (uses[ia].point, uses[ib].point);
            out.push(Problem {
                kind: ProblemKind::Gap,
                entities: vec![uses[ia].entity, uses[ib].entity],
                points: vec![pa, pb],
                constraints: Vec::new(),
                at: Point2::from((uses[ia].at.coords + uses[ib].at.coords) / 2.0),
                size: Some(d),
                treatments: vec![Treatment::Join(pa, pb), Treatment::Connect(pa, pb)],
                safe: true,
            });
        }
        // Ends short of a curve.
        for &i in &open {
            if handled[i] {
                continue;
            }
            let u = uses[i];
            let near = curves
                .iter()
                .filter(|&&e| e != u.entity)
                .filter_map(|&e| self.distance_to(e, u.at).map(|(d, _)| (e, d)))
                .filter(|(_, d)| *d <= o.gap)
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((curve, d)) = near else {
                continue;
            };
            handled[i] = true;
            let mut treatments = vec![Treatment::OnCurve {
                point: u.point,
                curve,
            }];
            if matches!(
                self.entity(u.entity),
                Some(Entity::Line { .. } | Entity::Arc { .. })
            ) {
                treatments.push(Treatment::Extend {
                    curve: u.entity,
                    at: u.at,
                });
            }
            out.push(Problem {
                kind: ProblemKind::EndNearCurve,
                entities: vec![u.entity, curve],
                points: vec![u.point],
                constraints: Vec::new(),
                at: u.at,
                size: Some(d),
                treatments,
                safe: true,
            });
        }
        let rest: Vec<usize> = open.into_iter().filter(|&i| !handled[i]).collect();
        if !rest.is_empty() {
            self.classify_open_ends(&uses, &rest, join, out);
        }
    }

    /// The open ends left over, read on the graph of the pieces (curves cut at crossings):
    /// a chain to another open end is an open loop, one to a junction dangles.
    fn classify_open_ends(
        &self,
        uses: &[EndUse],
        rest: &[usize],
        join: Real,
        out: &mut Vec<Problem>,
    ) {
        let pieces: Vec<(EntityId, ProfileCurve)> = self.profile_pieces();
        let mut verts: Vec<Point2> = Vec::new();
        let mut vertex = |p: Point2| -> usize {
            if let Some(i) = verts.iter().position(|q| (q - p).norm() <= join) {
                return i;
            }
            verts.push(p);
            verts.len() - 1
        };
        let ends: Vec<(usize, usize)> = pieces
            .iter()
            .map(|(_, c)| (vertex(c.start()), vertex(c.end())))
            .collect();
        let mut at: Vec<Vec<usize>> = vec![Vec::new(); verts.len()];
        for (k, (a, b)) in ends.iter().enumerate() {
            at[*a].push(k);
            if b != a {
                at[*b].push(k);
            }
        }
        let vertex_of = |p: Point2| verts.iter().position(|q| (q - p).norm() <= join);
        let pieces_of = |e: EntityId| pieces.iter().filter(|(s, _)| *s == e).count();
        let mut done_vertices: Vec<usize> = Vec::new();
        for &i in rest {
            let u = uses[i];
            let Some(v0) = vertex_of(u.at) else {
                continue;
            };
            if done_vertices.contains(&v0) {
                continue;
            }
            // Walk along pieces through vertices where exactly two meet.
            let mut walk: Vec<usize> = Vec::new();
            let mut v = v0;
            let mut came: Option<usize> = None;
            let end_vertex = loop {
                let next = at[v].iter().copied().find(|&k| Some(k) != came);
                let Some(k) = next else {
                    break v;
                };
                if walk.contains(&k) {
                    break v;
                }
                walk.push(k);
                let (a, b) = ends[k];
                let w = if a == v { b } else { a };
                came = Some(k);
                v = w;
                if at[v].len() != 2 {
                    break v;
                }
            };
            done_vertices.push(v0);
            let mut entities: Vec<EntityId> = Vec::new();
            for &k in &walk {
                if !entities.contains(&pieces[k].0) {
                    entities.push(pieces[k].0);
                }
            }
            let length: Real = walk
                .iter()
                .map(|&k| {
                    let s = pieces[k].1.sample(1e-3);
                    s.windows(2).map(|w| (w[1] - w[0]).norm()).sum::<Real>()
                })
                .sum();
            let deg = at.get(end_vertex).map_or(0, Vec::len);
            if deg == 1 && end_vertex != v0 {
                done_vertices.push(end_vertex);
                let other = uses
                    .iter()
                    .find(|w| (w.at - verts[end_vertex]).norm() <= join && w.point != u.point)
                    .map(|w| w.point);
                let single_line = entities.len() == 1
                    && matches!(self.entity(entities[0]), Some(Entity::Line { .. }));
                if single_line || other.is_none() {
                    out.push(Problem {
                        kind: ProblemKind::OpenEnd,
                        entities: entities.clone(),
                        points: vec![u.point],
                        constraints: Vec::new(),
                        at: u.at,
                        size: Some(length),
                        treatments: vec![Treatment::Delete(entities)],
                        safe: false,
                    });
                } else if let Some(q) = other {
                    let gap = self.point(q).map_or(0.0, |p| (p.position - u.at).norm());
                    out.push(Problem {
                        kind: ProblemKind::OpenLoop,
                        entities: entities.clone(),
                        points: vec![u.point, q],
                        constraints: Vec::new(),
                        at: u.at,
                        size: Some(gap),
                        treatments: vec![
                            Treatment::Connect(u.point, q),
                            Treatment::Delete(entities),
                        ],
                        safe: false,
                    });
                }
            } else if !walk.is_empty() {
                // A junction (or a loop back): the walked pieces dangle.
                let overshoot = entities.iter().any(|&e| pieces_of(e) > 1);
                let trims: Vec<(EntityId, Point2)> = walk
                    .iter()
                    .map(|&k| (pieces[k].0, pieces[k].1.point(0.5)))
                    .collect();
                out.push(Problem {
                    kind: if overshoot {
                        ProblemKind::Overshoot
                    } else {
                        ProblemKind::Dangling
                    },
                    entities,
                    points: vec![u.point],
                    constraints: Vec::new(),
                    at: u.at,
                    size: Some(length),
                    treatments: vec![Treatment::Trim(trims)],
                    safe: false,
                });
            }
        }
    }

    /// Duplicate and overlapping curves (lines on one line, arcs on one circle).
    fn diagnose_overlaps(&self, out: &mut Vec<Problem>) {
        let tol = 1e-6 * self.doctor_scale();
        let curves = self.profile_curves();
        let geoms: Vec<Option<ProfileCurve>> = curves.iter().map(|&e| self.curve_of(e)).collect();
        let weight = |e: EntityId| {
            self.constraints()
                .filter(|(_, c)| c.references_entity(e))
                .count()
        };
        let bbox = |c: &ProfileCurve| {
            let s = c.sample(1e-2);
            let mut lo = s[0];
            let mut hi = s[0];
            for p in &s {
                lo = lo.inf(p);
                hi = hi.sup(p);
            }
            (lo, hi)
        };
        let boxes: Vec<Option<(Point2, Point2)>> =
            geoms.iter().map(|g| g.as_ref().map(bbox)).collect();
        for i in 0..curves.len() {
            for j in i + 1..curves.len() {
                let (Some(a), Some(b)) = (&geoms[i], &geoms[j]) else {
                    continue;
                };
                let (Some((la, ha)), Some((lb, hb))) = (boxes[i], boxes[j]) else {
                    continue;
                };
                if la.x > hb.x + tol || lb.x > ha.x + tol || la.y > hb.y + tol || lb.y > ha.y + tol
                {
                    continue;
                }
                let (ea, eb) = (curves[i], curves[j]);
                let same = |p: Point2, q: Point2| (p - q).norm() <= tol * 10.0;
                let ends = (same(a.start(), b.start()) && same(a.end(), b.end()))
                    || (same(a.start(), b.end()) && same(a.end(), b.start()));
                let duplicate = ends
                    && same(a.point(0.5), b.point(0.5))
                    && (same(a.point(0.25), b.point(0.25)) || same(a.point(0.25), b.point(0.75)));
                if duplicate {
                    // Keep the curve with more constraints (a reference one before all).
                    let (keep, drop) = if weight(eb) > weight(ea) {
                        (eb, ea)
                    } else {
                        (ea, eb)
                    };
                    out.push(Problem {
                        kind: ProblemKind::Duplicate,
                        entities: vec![drop, keep],
                        points: Vec::new(),
                        constraints: Vec::new(),
                        at: a.point(0.5),
                        size: None,
                        treatments: vec![Treatment::Delete(vec![drop])],
                        safe: true,
                    });
                    continue;
                }
                if let Some(at) = self.overlap_of(ea, eb, tol * 10.0) {
                    let len = |c: &ProfileCurve| {
                        c.sample(1e-3)
                            .windows(2)
                            .map(|w| (w[1] - w[0]).norm())
                            .sum::<Real>()
                    };
                    let shorter = if len(a) <= len(b) { ea } else { eb };
                    out.push(Problem {
                        kind: ProblemKind::Overlap,
                        entities: vec![shorter, if shorter == ea { eb } else { ea }],
                        points: Vec::new(),
                        constraints: Vec::new(),
                        at,
                        size: None,
                        treatments: vec![Treatment::Delete(vec![shorter])],
                        safe: false,
                    });
                }
            }
        }
    }

    /// Where two lines (or two circular curves) lie partly on one another.
    fn overlap_of(&self, a: EntityId, b: EntityId, tol: Real) -> Option<Point2> {
        let (ga, gb) = (Geom::of(self, a).ok()?, Geom::of(self, b).ok()?);
        match (ga, gb) {
            (Geom::Seg(p0, p1), Geom::Seg(q0, q1)) => {
                let d = p1 - p0;
                let len = d.norm();
                if len < tol {
                    return None;
                }
                let off = |q: Point2| (d.perp(&(q - p0)) / len).abs();
                if off(q0) > tol || off(q1) > tol {
                    return None;
                }
                let t = |q: Point2| (q - p0).dot(&d) / (len * len);
                let (s0, s1) = (t(q0).min(t(q1)), t(q0).max(t(q1)));
                let (lo, hi) = (s0.max(0.0), s1.min(1.0));
                ((hi - lo) * len > tol).then(|| p0 + d * ((lo + hi) / 2.0))
            }
            (
                Geom::Arc { c, r, .. } | Geom::Circle { c, r },
                Geom::Arc { c: c2, r: r2, .. } | Geom::Circle { c: c2, r: r2 },
            ) => {
                if (c - c2).norm() > tol || (r - r2).abs() > tol {
                    return None;
                }
                // Points of b strictly inside it, lying on a.
                (1..16)
                    .map(|k| {
                        let s = k as Real / 16.0;
                        match gb {
                            Geom::Arc { sweep, .. } => gb.point(sweep * s),
                            Geom::Circle { .. } => gb.point(std::f64::consts::TAU * s),
                            Geom::Seg(..) => gb.point(s),
                        }
                    })
                    .find(|p| ga.contains(*p))
            }
            _ => None,
        }
    }

    /// Curves shorter than the tiny limit.
    fn diagnose_tiny(&self, o: &DoctorOptions, out: &mut Vec<Problem>) {
        for e in self.profile_curves() {
            let Some(c) = self.curve_of(e) else {
                continue;
            };
            let len: Real = c
                .sample(1e-4)
                .windows(2)
                .map(|w| (w[1] - w[0]).norm())
                .sum();
            if len >= o.tiny {
                continue;
            }
            let treatment = match self.entity(e) {
                Some(Entity::Line { .. } | Entity::Arc { .. }) => Treatment::Collapse(e),
                _ => Treatment::Delete(vec![e]),
            };
            out.push(Problem {
                kind: ProblemKind::Tiny,
                entities: vec![e],
                points: self.entity(e).map(Entity::endpoints).unwrap_or_default(),
                constraints: Vec::new(),
                at: c.point(0.5),
                size: Some(len),
                treatments: vec![treatment],
                safe: true,
            });
        }
    }

    /// Closed loops whose curves cross one another, and splines crossing themselves.
    fn diagnose_self_intersections(&self, out: &mut Vec<Problem>) {
        let scale = self.doctor_scale();
        let join = 1e-6 * scale;
        // Splines on their own.
        for e in self.profile_curves() {
            if !matches!(self.entity(e), Some(Entity::Spline { .. })) {
                continue;
            }
            let Some(c) = self.curve_of(e) else {
                continue;
            };
            let s = c.sample(1e-3 * scale);
            let n = s.len();
            'found: for i in 0..n.saturating_sub(1) {
                for j in i + 2..n.saturating_sub(1) {
                    // A closed spline's last segment touches its first.
                    if i == 0 && j == n - 2 && (s[0] - s[n - 1]).norm() <= join {
                        continue;
                    }
                    if let Some(x) = segments_cross(s[i], s[i + 1], s[j], s[j + 1]) {
                        out.push(Problem {
                            kind: ProblemKind::SelfIntersection,
                            entities: vec![e],
                            points: Vec::new(),
                            constraints: Vec::new(),
                            at: x,
                            size: None,
                            treatments: Vec::new(),
                            safe: false,
                        });
                        break 'found;
                    }
                }
            }
        }
        // Loops: curves joined end to end with exactly two ends meeting everywhere.
        let uses = self.end_uses();
        let mut groups = self.end_groups(&uses, join);
        let mut count: HashMap<usize, usize> = HashMap::new();
        for i in 0..uses.len() {
            *count.entry(groups.find(i)).or_default() += 1;
        }
        let curves = self.profile_curves();
        let idx: HashMap<EntityId, usize> =
            curves.iter().enumerate().map(|(i, e)| (*e, i)).collect();
        let mut comp = Groups::new(curves.len());
        let mut first_in: HashMap<usize, usize> = HashMap::new();
        for (i, u) in uses.iter().enumerate() {
            let g = groups.find(i);
            let Some(&k) = idx.get(&u.entity) else {
                continue;
            };
            if let Some(&f) = first_in.get(&g) {
                comp.join(f, k);
            } else {
                first_in.insert(g, k);
            }
        }
        let mut simple: HashMap<usize, bool> = HashMap::new();
        for (i, u) in uses.iter().enumerate() {
            let Some(&k) = idx.get(&u.entity) else {
                continue;
            };
            let c = comp.find(k);
            let ok = count[&groups.find(i)] == 2;
            let e = simple.entry(c).or_insert(true);
            *e = *e && ok;
        }
        let closed = |k: usize, comp: &mut Groups| {
            let c = comp.find(k);
            simple.get(&c).copied().unwrap_or(false)
        };
        let pieces = self.profile_pieces();
        let mut reported: Vec<usize> = Vec::new();
        for (e, piece) in &pieces {
            let Some(&k) = idx.get(e) else {
                continue;
            };
            if !closed(k, &mut comp) {
                continue;
            }
            let ends = self.entity(*e).map(Entity::endpoints).unwrap_or_default();
            let is_end = |p: Point2| {
                ends.iter()
                    .filter_map(|q| self.point(*q))
                    .any(|q| (q.position - p).norm() <= join)
            };
            for p in [piece.start(), piece.end()] {
                if is_end(p) {
                    continue;
                }
                // A cut inside this curve: by another curve of the same loop?
                let other = curves.iter().find(|&&f| {
                    f != *e
                        && idx.get(&f).is_some_and(|&kf| comp.find(kf) == comp.find(k))
                        && self.distance_to(f, p).is_some_and(|(d, _)| d <= join)
                });
                let c = comp.find(k);
                if let Some(&f) = other
                    && !reported.contains(&c)
                {
                    reported.push(c);
                    out.push(Problem {
                        kind: ProblemKind::SelfIntersection,
                        entities: vec![*e, f],
                        points: Vec::new(),
                        constraints: Vec::new(),
                        at: p,
                        size: None,
                        treatments: Vec::new(),
                        safe: false,
                    });
                }
            }
        }
    }

    /// Points at one place without a Coincident constraint between them.
    fn diagnose_coincidences(&self, out: &mut Vec<Problem>) {
        let join = 1e-6 * self.doctor_scale();
        let ids: Vec<PointId> = self.points().map(|(id, _)| id).collect();
        let pts: Vec<Point2> = self.points().map(|(_, p)| p.position).collect();
        let index: HashMap<PointId, usize> = ids.iter().enumerate().map(|(i, p)| (*p, i)).collect();
        let mut tied = Groups::new(ids.len());
        for (_, c) in self.constraints() {
            if let Constraint::Coincident { a, b } = *c
                && let (Some(&i), Some(&j)) = (index.get(&a), index.get(&b))
            {
                tied.join(i, j);
            }
        }
        let owners = |p: PointId| -> Vec<EntityId> {
            self.entities()
                .filter(|(_, e)| e.points().contains(&p))
                .map(|(id, _)| id)
                .collect()
        };
        let mut seen = Groups::new(ids.len());
        for (i, j, _) in near_pairs(&pts, join) {
            if tied.find(i) == tied.find(j) || seen.find(i) == seen.find(j) {
                continue;
            }
            let (a, b) = (ids[i], ids[j]);
            let (oa, ob) = (owners(a), owners(b));
            // Points of one curve (a closed spline's ends, an arc's centre on itself) and two
            // free points (no curve) are left alone.
            if (oa.is_empty() && ob.is_empty()) || oa.iter().any(|e| ob.contains(e)) {
                continue;
            }
            // Already held there by the constraints: a Coincident would only repeat them.
            let mut trial = self.clone();
            let before = trial.clone().solve().map_or(0, |r| r.redundant);
            if trial
                .add_constraint(Constraint::Coincident { a, b })
                .is_err()
                || !matches!(trial.solve(), Ok(r) if r.redundant <= before)
            {
                continue;
            }
            seen.join(i, j);
            let mut entities = oa;
            entities.extend(ob);
            out.push(Problem {
                kind: ProblemKind::LooseCoincidence,
                entities,
                points: vec![a, b],
                constraints: Vec::new(),
                at: pts[i],
                size: None,
                treatments: vec![Treatment::Join(a, b)],
                safe: true,
            });
        }
    }

    /// Redundant and conflicting constraints, from the solver's report: which constraints, when
    /// deleted, leave fewer redundant equations (or let the sketch solve) and no more freedom.
    fn diagnose_constraints(&self, out: &mut Vec<Problem>) {
        /// Above this many constraints the per-constraint solves would take too long.
        const MOST: usize = 300;
        let Ok(base) = self.clone().solve() else {
            return;
        };
        let failed = base.status == SolveStatus::Failed;
        if !failed && base.redundant == 0 {
            return;
        }
        let ids: Vec<ConstraintId> = self
            .constraints()
            .filter(|(id, _)| !self.is_driven(*id))
            .map(|(id, _)| id)
            .collect();
        if ids.len() > MOST {
            return;
        }
        // The same constraint twice: deleting the copy is safe.
        let mut copies: Vec<ConstraintId> = Vec::new();
        for (k, &a) in ids.iter().enumerate() {
            for &b in &ids[..k] {
                if self.constraint(a) == self.constraint(b) && !copies.contains(&b) {
                    copies.push(a);
                    break;
                }
            }
        }
        let mut culprits = Vec::new();
        for &c in &ids {
            let mut trial = self.clone();
            if trial.remove_constraint(c).is_err() {
                continue;
            }
            let Ok(r) = trial.solve() else {
                continue;
            };
            let helps = if failed {
                r.status == SolveStatus::Solved
            } else {
                r.status == SolveStatus::Solved && r.redundant < base.redundant && r.dof <= base.dof
            };
            if helps {
                culprits.push(c);
            }
        }
        if culprits.is_empty() {
            return;
        }
        // Copies first: the safe treatment.
        culprits.sort_by_key(|c| !copies.contains(c));
        let at = culprits
            .iter()
            .find_map(|&c| {
                self.dimension_anchor(c)
                    .or_else(|| self.constraint_place(c))
            })
            .unwrap_or_else(Point2::origin);
        let mut entities = Vec::new();
        for (e, _) in self.entities() {
            if culprits
                .iter()
                .any(|&c| self.constraint(c).is_some_and(|k| k.references_entity(e)))
            {
                entities.push(e);
            }
        }
        out.push(Problem {
            kind: if failed {
                ProblemKind::Conflict
            } else {
                ProblemKind::Redundant
            },
            entities,
            points: Vec::new(),
            safe: copies.contains(&culprits[0]),
            treatments: culprits.iter().map(|&c| Treatment::Remove(c)).collect(),
            constraints: culprits,
            at,
            size: None,
        });
    }

    /// A place for a constraint that is no dimension: its first point, or its first curve's middle.
    fn constraint_place(&self, c: ConstraintId) -> Option<Point2> {
        let k = self.constraint(c)?;
        if let Some((_, p)) = self.points().find(|(id, _)| k.references_point(*id)) {
            return Some(p.position);
        }
        let (e, _) = self.entities().find(|(id, _)| k.references_entity(*id))?;
        self.curve_of(e).map(|g| g.point(0.5))
    }

    /// Applies one treatment and solves; on any failure, or when the sketch would gain a
    /// redundant equation, the sketch is left as it was (rule 5).
    pub fn treat(&mut self, t: &Treatment) -> Result<(), SketchError> {
        let before = self.clone();
        let redundant = before.clone().solve().map_or(usize::MAX, |r| r.redundant);
        let result = self.apply_treatment(t).and_then(|()| self.solve());
        match result {
            Ok(r)
                if r.status == SolveStatus::Solved
                    && (r.redundant <= redundant || matches!(t, Treatment::Remove(_))) =>
            {
                Ok(())
            }
            Ok(r) => {
                *self = before;
                Err(SketchError::InvalidValue(
                    if r.status == SolveStatus::Solved {
                        "the repair would over-constrain the sketch"
                    } else {
                        "the repair conflicts with the sketch's constraints"
                    },
                ))
            }
            Err(e) => {
                *self = before;
                Err(e)
            }
        }
    }

    fn apply_treatment(&mut self, t: &Treatment) -> Result<(), SketchError> {
        match t {
            Treatment::Join(a, b) => {
                if a != b {
                    // One end goes onto the other first, so the solver has nothing to share out
                    // and the curves round the other end stay where they are: the one with fewer
                    // constraints moves (the second on a tie), a fixed one never.
                    let weight = |p: PointId| {
                        self.constraints()
                            .filter(|(_, c)| c.references_point(p))
                            .count()
                    };
                    let fixed = |p: PointId| self.point(p).is_none_or(|q| q.fixed);
                    let (stay, go) = if fixed(*b) || (!fixed(*a) && weight(*b) > weight(*a)) {
                        (*b, *a)
                    } else {
                        (*a, *b)
                    };
                    if !fixed(go)
                        && let Some(to) = self.point(stay).map(|q| q.position)
                    {
                        self.move_point(go, to)?;
                    }
                    self.add_constraint(Constraint::Coincident { a: *a, b: *b })?;
                }
            }
            Treatment::Connect(a, b) => {
                self.add_line_between(*a, *b)?;
            }
            Treatment::OnCurve { point, curve } => {
                let c = self
                    .on_curve(*point, *curve)
                    .ok_or(SketchError::WrongEntityKind("point on curve"))?;
                // The end goes to the nearest point of the curve's carrier first (as Join).
                if let Some(q) = self.point(*point).filter(|q| !q.fixed).map(|q| q.position)
                    && let Some(to) = self.carrier_foot(*curve, q)
                {
                    self.move_point(*point, to)?;
                }
                self.add_constraint(c)?;
            }
            Treatment::Extend { curve, at } => self.extend(*curve, *at)?,
            Treatment::Trim(pieces) => {
                for &(e, at) in pieces {
                    if self.entity(e).is_none() {
                        continue;
                    }
                    match Geom::of(self, e) {
                        Ok(_) => self.trim(e, at)?,
                        Err(_) => self.delete_with_points(e)?,
                    }
                }
            }
            Treatment::Delete(es) => {
                for &e in es {
                    self.delete_with_points(e)?;
                }
            }
            Treatment::Collapse(e) => {
                let ends = self
                    .entity(*e)
                    .map(Entity::endpoints)
                    .ok_or(SketchError::UnknownEntity)?;
                let centre = match self.entity(*e) {
                    Some(Entity::Arc { center, .. }) => Some(*center),
                    _ => None,
                };
                self.remove_entity(*e)?;
                if let [a, b] = ends[..]
                    && a != b
                {
                    let used =
                        |s: &Sketch, p: PointId| s.entities().any(|(_, x)| x.points().contains(&p));
                    match (used(self, a), used(self, b)) {
                        (true, true) => {
                            self.add_constraint(Constraint::Coincident { a, b })?;
                        }
                        _ => {
                            self.drop_orphan(a)?;
                            self.drop_orphan(b)?;
                        }
                    }
                }
                if let Some(c) = centre {
                    self.drop_orphan(c)?;
                }
            }
            Treatment::Remove(c) => {
                self.remove_constraint(*c)?;
            }
        }
        Ok(())
    }

    /// The foot of `p` on the line or circle carrying curve `e` (point-on-curve constraints hold
    /// on the carrier); `None` for splines.
    fn carrier_foot(&self, e: EntityId, p: Point2) -> Option<Point2> {
        match Geom::of(self, e).ok()? {
            Geom::Seg(a, b) => {
                let d = b - a;
                Some(a + d * ((p - a).dot(&d) / d.norm_squared().max(1e-300)))
            }
            Geom::Arc { c, r, .. } | Geom::Circle { c, r } => {
                let v = p - c;
                (v.norm() > 1e-300).then(|| c + v.normalize() * r)
            }
        }
    }

    /// Deletes a curve and the points no other curve uses.
    fn delete_with_points(&mut self, e: EntityId) -> Result<(), SketchError> {
        let pts = self.entity(e).map(Entity::points).unwrap_or_default();
        self.remove_entity(e)?;
        for p in pts {
            if self.point(p).is_some() {
                self.drop_orphan(p)?;
            }
        }
        Ok(())
    }

    /// Applies the safe treatment of every safe problem, diagnosing again after each one (ids
    /// change), until none is left; problems whose repair fails are skipped. Returns how many
    /// repairs were made. Each repair is checked like [`Sketch::treat`].
    pub fn fix_all_safe(&mut self, o: &DoctorOptions) -> usize {
        let mut fixed = 0;
        let mut refused: Vec<(ProblemKind, Point2)> = Vec::new();
        // Each round removes one problem or refuses one; the bound only guards against a loop.
        for _ in 0..10_000 {
            let problems = self.diagnose(o);
            let next = problems.iter().find(|p| {
                p.safe
                    && !refused
                        .iter()
                        .any(|(k, at)| *k == p.kind && (at - p.at).norm() < 1e-9)
            });
            let Some(p) = next else {
                break;
            };
            let Some(t) = p.safe_treatment() else {
                break;
            };
            match self.treat(t) {
                Ok(()) => fixed += 1,
                Err(_) => refused.push((p.kind, p.at)),
            }
        }
        fixed
    }

    /// Whether the sketch has curves that make profiles but no closed region (for the status
    /// bar and the profile commands' messages).
    pub fn lacks_profile(&self) -> bool {
        !self.profile_curves().is_empty() && self.regions().is_empty()
    }

    /// The open ends of the profile curves (for the markers drawn while sketching): ends that
    /// meet no other curve, without the ends of `ignore`.
    pub fn open_ends(&self, ignore: &[EntityId]) -> Vec<Point2> {
        let join = 1e-6 * self.doctor_scale();
        let uses = self.end_uses();
        let mut groups = self.end_groups(&uses, join);
        let mut count: HashMap<usize, usize> = HashMap::new();
        for i in 0..uses.len() {
            *count.entry(groups.find(i)).or_default() += 1;
        }
        let curves = self.profile_curves();
        let mut out = Vec::new();
        for (i, u) in uses.iter().enumerate() {
            if count[&groups.find(i)] != 1 || ignore.contains(&u.entity) {
                continue;
            }
            let on_other = curves.iter().any(|&e| {
                e != u.entity && self.distance_to(e, u.at).is_some_and(|(d, _)| d <= join)
            });
            if !on_other {
                out.push(u.at);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(sk: &Sketch) -> Vec<ProblemKind> {
        sk.diagnose(&DoctorOptions::default())
            .iter()
            .map(|p| p.kind)
            .collect()
    }

    /// A closed rectangle of four lines sharing their corners.
    fn rectangle(sk: &mut Sketch, w: Real, h: Real) -> Vec<EntityId> {
        let p = [
            sk.add_point(Point2::new(0.0, 0.0)),
            sk.add_point(Point2::new(w, 0.0)),
            sk.add_point(Point2::new(w, h)),
            sk.add_point(Point2::new(0.0, h)),
        ];
        (0..4)
            .map(|k| sk.add_line_between(p[k], p[(k + 1) % 4]).unwrap())
            .collect()
    }

    /// A rectangle whose last corner is left 0.05 mm open: one line end apart.
    fn gapped_rectangle() -> Sketch {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(40.0, 0.0));
        let c = sk.add_point(Point2::new(40.0, 20.0));
        let d = sk.add_point(Point2::new(0.0, 20.0));
        let a2 = sk.add_point(Point2::new(0.0, 0.05));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b, c).unwrap();
        sk.add_line_between(c, d).unwrap();
        sk.add_line_between(d, a2).unwrap();
        sk
    }

    #[test]
    fn a_clean_rectangle_has_no_problems() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 30.0, 20.0);
        assert!(kinds(&sk).is_empty(), "{:?}", kinds(&sk));
        assert!(!sk.lacks_profile());
        assert!(sk.open_ends(&[]).is_empty());
    }

    #[test]
    fn a_gap_is_found_and_closed() {
        let mut sk = gapped_rectangle();
        assert!(sk.lacks_profile());
        assert_eq!(sk.open_ends(&[]).len(), 2);
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::Gap);
        assert!((p[0].size.unwrap() - 0.05).abs() < 1e-9);
        assert!(p[0].safe);
        sk.treat(&p[0].treatments[0]).unwrap();
        assert_eq!(sk.regions().len(), 1);
        assert!(kinds(&sk).is_empty());
        let r = sk.clone().solve().unwrap();
        assert_eq!(r.redundant, 0);
    }

    /// Closing a gap moves one end onto the other: a curve standing on the other end's line
    /// stays on it (both ends moving half way tipped the line off a T junction).
    #[test]
    fn closing_a_gap_leaves_the_rest_in_place() {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(80.0, 0.0));
        let b2 = sk.add_point(Point2::new(80.03, 0.02));
        let c = sk.add_point(Point2::new(80.0, 50.0));
        let d = sk.add_point(Point2::new(0.0, 50.0));
        let bottom = sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b2, c).unwrap();
        sk.add_line_between(c, d).unwrap();
        sk.add_line_between(d, a).unwrap();
        sk.add_line(Point2::new(20.0, 0.0), Point2::new(20.0, 12.0));
        let before = sk.line_geometry(bottom).unwrap();
        assert_eq!(sk.fix_all_safe(&DoctorOptions::default()), 1);
        let after = sk.line_geometry(bottom).unwrap();
        assert!((before.0 - after.0).norm() < 1e-9 && (before.1 - after.1).norm() < 1e-9);
        assert_eq!(kinds(&sk), vec![ProblemKind::Dangling]);
    }

    #[test]
    fn a_gap_can_be_bridged_by_a_line() {
        let mut sk = gapped_rectangle();
        let p = sk.diagnose(&DoctorOptions::default());
        let t = p[0]
            .treatments
            .iter()
            .find(|t| matches!(t, Treatment::Connect(..)))
            .unwrap();
        sk.treat(t).unwrap();
        assert_eq!(sk.regions().len(), 1);
        assert_eq!(sk.entities().count(), 5);
    }

    #[test]
    fn a_wider_gap_is_an_open_loop_closed_by_a_line() {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(40.0, 0.0));
        let c = sk.add_point(Point2::new(40.0, 20.0));
        let d = sk.add_point(Point2::new(0.0, 20.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b, c).unwrap();
        sk.add_line_between(c, d).unwrap();
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::OpenLoop);
        assert!((p[0].size.unwrap() - 20.0).abs() < 1e-9);
        assert!(!p[0].safe);
        sk.treat(&p[0].treatments[0]).unwrap();
        assert_eq!(sk.regions().len(), 1);
        assert!(kinds(&sk).is_empty());
    }

    #[test]
    fn an_end_short_of_a_line_is_put_on_it() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 40.0, 20.0);
        // A divider from the bottom that stops 0.03 below the top.
        sk.add_line(Point2::new(20.0, 0.0), Point2::new(20.0, 19.97));
        let p = sk.diagnose(&DoctorOptions::default());
        let k: Vec<ProblemKind> = p.iter().map(|p| p.kind).collect();
        assert!(k.contains(&ProblemKind::EndNearCurve), "{k:?}");
        let near = p
            .iter()
            .find(|p| p.kind == ProblemKind::EndNearCurve)
            .unwrap();
        assert!((near.size.unwrap() - 0.03).abs() < 1e-9);
        sk.treat(&near.treatments[0]).unwrap();
        assert_eq!(sk.regions().len(), 2);
    }

    #[test]
    fn an_end_short_of_a_line_can_be_extended() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 40.0, 20.0);
        sk.add_line(Point2::new(20.0, 0.0), Point2::new(20.0, 19.97));
        let p = sk.diagnose(&DoctorOptions::default());
        let near = p
            .iter()
            .find(|p| p.kind == ProblemKind::EndNearCurve)
            .unwrap();
        let t = near
            .treatments
            .iter()
            .find(|t| matches!(t, Treatment::Extend { .. }))
            .unwrap();
        sk.treat(t).unwrap();
        assert_eq!(sk.regions().len(), 2);
    }

    #[test]
    fn a_dangling_line_and_an_overshoot_are_trimmed() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 40.0, 20.0);
        // Dangling into the region from the bottom edge's middle.
        sk.add_line(Point2::new(10.0, 0.0), Point2::new(10.0, 8.0));
        // Overshooting: crosses the right edge and runs 5 past it.
        sk.add_line(Point2::new(30.0, 10.0), Point2::new(45.0, 10.0));
        let p = sk.diagnose(&DoctorOptions::default());
        let k: Vec<ProblemKind> = p.iter().map(|p| p.kind).collect();
        assert!(k.contains(&ProblemKind::Dangling), "{k:?}");
        assert!(k.contains(&ProblemKind::Overshoot), "{k:?}");
        let over = p.iter().find(|p| p.kind == ProblemKind::Overshoot).unwrap();
        // The overshoot's dangling part inside the rectangle is also reported: 10 long, its
        // part outside 5.
        assert!(
            (over.size.unwrap() - 5.0).abs() < 1e-6 || (over.size.unwrap() - 10.0).abs() < 1e-6
        );
        let mut fixed = sk.clone();
        for prob in &p {
            if matches!(prob.kind, ProblemKind::Dangling | ProblemKind::Overshoot) {
                let _ = fixed.treat(&prob.treatments[0]);
            }
        }
        let left = kinds(&fixed);
        assert!(
            !left.contains(&ProblemKind::Overshoot)
                && left.iter().all(|k| *k != ProblemKind::OpenEnd),
            "{left:?}"
        );
        assert_eq!(fixed.regions().len(), 1);
        assert!(fixed.open_ends(&[]).len() < sk.open_ends(&[]).len());
    }

    #[test]
    fn a_stray_line_is_not_in_a_loop() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 10.0, 10.0);
        sk.add_line(Point2::new(50.0, 0.0), Point2::new(60.0, 0.0));
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::OpenEnd);
        sk.treat(&p[0].treatments[0]).unwrap();
        assert_eq!(sk.entities().count(), 4);
        assert_eq!(sk.points().count(), 4);
    }

    #[test]
    fn construction_and_reference_curves_are_left_alone() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 10.0, 10.0);
        let c = sk.add_line(Point2::new(50.0, 0.0), Point2::new(60.0, 0.0));
        sk.set_style(c, Style::Construction).unwrap();
        let r = sk.add_line(Point2::new(70.0, 0.0), Point2::new(80.0, 0.0));
        let o = DoctorOptions {
            ignore: vec![r],
            ..Default::default()
        };
        assert!(sk.diagnose(&o).is_empty(), "{:?}", sk.diagnose(&o));
        assert!(sk.open_ends(&[r]).is_empty());
    }

    #[test]
    fn duplicate_curves_lose_the_one_with_fewer_constraints() {
        let mut sk = Sketch::default();
        let lines = rectangle(&mut sk, 30.0, 20.0);
        let (a, b) = sk.line_points(lines[0]).unwrap();
        let dup = sk.add_line_between(b, a).unwrap();
        sk.add_constraint(Constraint::Horizontal { line: lines[0] })
            .unwrap();
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::Duplicate);
        assert_eq!(p[0].treatments[0], Treatment::Delete(vec![dup]));
        assert!(p[0].safe);
        sk.treat(&p[0].treatments[0]).unwrap();
        assert!(sk.entity(lines[0]).is_some() && sk.entity(dup).is_none());
        assert!(kinds(&sk).is_empty());
        // A duplicate circle.
        let mut sk = Sketch::default();
        sk.add_circle(Point2::new(0.0, 0.0), 5.0).unwrap();
        sk.add_circle(Point2::new(0.0, 0.0), 5.0).unwrap();
        // (Their two centres are also loose on each other: the duplicate goes first, taking its
        // centre with it.)
        assert_eq!(kinds(&sk)[0], ProblemKind::Duplicate);
        assert_eq!(sk.fix_all_safe(&DoctorOptions::default()), 1);
        assert_eq!(sk.entities().count(), 1);
    }

    #[test]
    fn overlapping_lines_and_arcs_are_found() {
        let mut sk = Sketch::default();
        rectangle(&mut sk, 30.0, 20.0);
        sk.add_line(Point2::new(5.0, 0.0), Point2::new(12.0, 0.0));
        let p = sk.diagnose(&DoctorOptions::default());
        let o = p
            .iter()
            .find(|p| p.kind == ProblemKind::Overlap)
            .expect("overlap");
        assert!(!o.safe);
        let mut fixed = sk.clone();
        fixed.treat(&o.treatments[0]).unwrap();
        assert!(kinds(&fixed).is_empty(), "{:?}", kinds(&fixed));
        // An arc on a circle.
        let mut sk = Sketch::default();
        sk.add_circle(Point2::new(0.0, 0.0), 5.0).unwrap();
        let c = sk.add_point(Point2::new(0.0, 0.0));
        let s = sk.add_point(Point2::new(5.0, 0.0));
        let e = sk.add_point(Point2::new(0.0, 5.0));
        sk.add_arc(c, s, e).unwrap();
        assert!(
            kinds(&sk).contains(&ProblemKind::Overlap),
            "{:?}",
            kinds(&sk)
        );
    }

    #[test]
    fn a_tiny_line_is_collapsed_and_its_ends_joined() {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(20.0, 0.0));
        let b2 = sk.add_point(Point2::new(20.0, 0.004));
        let c = sk.add_point(Point2::new(20.0, 20.0));
        sk.add_line_between(a, b).unwrap();
        let tiny = sk.add_line_between(b, b2).unwrap();
        sk.add_line_between(b2, c).unwrap();
        sk.add_line_between(c, a).unwrap();
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::Tiny);
        assert_eq!(p[0].treatments[0], Treatment::Collapse(tiny));
        sk.treat(&p[0].treatments[0]).unwrap();
        assert_eq!(sk.entities().count(), 3);
        assert_eq!(sk.regions().len(), 1);
        assert!(kinds(&sk).is_empty());
    }

    #[test]
    fn a_bow_tie_loop_intersects_itself() {
        let mut sk = Sketch::default();
        let p = [
            sk.add_point(Point2::new(0.0, 0.0)),
            sk.add_point(Point2::new(20.0, 20.0)),
            sk.add_point(Point2::new(20.0, 0.0)),
            sk.add_point(Point2::new(0.0, 20.0)),
        ];
        for k in 0..4 {
            sk.add_line_between(p[k], p[(k + 1) % 4]).unwrap();
        }
        let k = kinds(&sk);
        assert_eq!(k, vec![ProblemKind::SelfIntersection]);
        let at = sk.diagnose(&DoctorOptions::default())[0].at;
        assert!((at - Point2::new(10.0, 10.0)).norm() < 1e-6);
    }

    #[test]
    fn a_spline_crossing_itself_is_found() {
        let mut sk = Sketch::default();
        // One cubic span whose control points cross: the curve makes a loop.
        let pts = [(0.0, 0.0), (40.0, 30.0), (-10.0, 30.0), (30.0, 0.0)]
            .map(|(x, y)| sk.add_point(Point2::new(x, y)));
        sk.add_spline(pts.to_vec()).unwrap();
        let p = sk.diagnose(&DoctorOptions {
            open: false,
            ..Default::default()
        });
        assert!(
            p.iter().any(|p| p.kind == ProblemKind::SelfIntersection),
            "{p:?}"
        );
    }

    #[test]
    fn coincident_points_without_a_constraint_are_tied() {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(10.0, 0.0));
        let b2 = sk.add_point(Point2::new(10.0, 0.0));
        let c = sk.add_point(Point2::new(0.0, 10.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b2, c).unwrap();
        sk.add_line_between(c, a).unwrap();
        // Regions see the corner (it is at one place); the constraint is missing.
        assert_eq!(sk.regions().len(), 1);
        let p = sk.diagnose(&DoctorOptions::default());
        assert_eq!(p.len(), 1, "{p:?}");
        assert_eq!(p[0].kind, ProblemKind::LooseCoincidence);
        sk.treat(&p[0].treatments[0]).unwrap();
        assert!(kinds(&sk).is_empty());
        let r = sk.clone().solve().unwrap();
        // 4 points × 2 minus the Coincident's 2 = 6 degrees of freedom left, none redundant.
        assert_eq!((r.dof, r.redundant), (6, 0));
    }

    #[test]
    fn a_redundant_constraint_is_named_and_removed() {
        let mut sk = Sketch::default();
        let l = rectangle(&mut sk, 30.0, 20.0);
        sk.add_constraint(Constraint::Horizontal { line: l[0] })
            .unwrap();
        sk.add_constraint(Constraint::Horizontal { line: l[2] })
            .unwrap();
        sk.add_constraint(Constraint::Vertical { line: l[1] })
            .unwrap();
        sk.add_constraint(Constraint::Vertical { line: l[3] })
            .unwrap();
        // Parallel repeats what the two Horizontals say.
        let par = sk
            .add_constraint(Constraint::Parallel { a: l[0], b: l[2] })
            .unwrap();
        let r0 = sk.clone().solve().unwrap();
        assert_eq!(r0.redundant, 1);
        let p = sk.diagnose(&DoctorOptions::default());
        let red = p
            .iter()
            .find(|p| p.kind == ProblemKind::Redundant)
            .expect("redundant");
        assert!(red.constraints.contains(&par));
        assert!(!red.safe, "which of three to drop is the user's choice");
        sk.treat(&Treatment::Remove(par)).unwrap();
        let r = sk.clone().solve().unwrap();
        assert_eq!((r.redundant, r.dof), (0, r0.dof));
        // The same constraint twice is safe to drop.
        let mut sk2 = Sketch::default();
        let l = rectangle(&mut sk2, 30.0, 20.0);
        sk2.add_constraint(Constraint::Horizontal { line: l[0] })
            .unwrap();
        sk2.add_constraint(Constraint::Horizontal { line: l[0] })
            .unwrap();
        assert_eq!(sk2.fix_all_safe(&DoctorOptions::default()), 1);
        assert_eq!(sk2.clone().solve().unwrap().redundant, 0);
        assert_eq!(sk2.constraints().count(), 1);
    }

    #[test]
    fn conflicting_constraints_are_named() {
        let mut sk = Sketch::default();
        let a = sk.add_point(Point2::new(0.0, 0.0));
        let b = sk.add_point(Point2::new(10.0, 0.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_constraint(Constraint::Distance { a, b, value: 10.0 })
            .unwrap();
        let bad = sk
            .add_constraint(Constraint::Distance { a, b, value: 20.0 })
            .unwrap();
        let p = sk.diagnose(&DoctorOptions::default());
        let c = p
            .iter()
            .find(|p| p.kind == ProblemKind::Conflict)
            .expect("conflict");
        assert!(c.constraints.contains(&bad));
        assert_eq!(p[0].kind, ProblemKind::Conflict, "errors first");
    }

    #[test]
    fn a_refused_repair_leaves_the_sketch_unchanged() {
        let mut sk = gapped_rectangle();
        // Hold both ends of the gap where they are: closing it cannot solve.
        let p = sk.diagnose(&DoctorOptions::default());
        let Treatment::Join(a, b) = p[0].treatments[0] else {
            panic!("{p:?}")
        };
        sk.set_fixed(a, true).unwrap();
        sk.set_fixed(b, true).unwrap();
        let before = serde_json::to_string(&sk).unwrap();
        assert!(sk.treat(&Treatment::Join(a, b)).is_err());
        assert_eq!(serde_json::to_string(&sk).unwrap(), before);
        // Fix All Safe skips it and stops.
        assert_eq!(sk.fix_all_safe(&DoctorOptions::default()), 0);
        assert_eq!(serde_json::to_string(&sk).unwrap(), before);
    }

    #[test]
    fn tests_can_be_switched_off() {
        let sk = gapped_rectangle();
        let o = DoctorOptions {
            open: false,
            ..Default::default()
        };
        assert!(sk.diagnose(&o).is_empty());
    }

    /// A DXF outline whose pieces were drawn with small gaps (an export that rounded its
    /// coordinates), not joined on insertion: Fix All Safe closes it into the plate with a hole.
    #[test]
    fn a_dxf_with_gaps_is_repaired_into_profiles() {
        use crate::sketch::dxf::{DxfDrawing, DxfGeom, DxfItem, InsertOptions};
        let item = |geom| DxfItem {
            layer: "0".into(),
            geom,
        };
        let l = |a: (Real, Real), b: (Real, Real)| {
            item(DxfGeom::Line(Point2::new(a.0, a.1), Point2::new(b.0, b.1)))
        };
        let d = DxfDrawing {
            items: vec![
                l((0.0, 0.0), (60.0, 0.0)),
                l((60.02, 0.01), (60.0, 40.0)),
                l((60.0, 40.03), (0.0, 40.0)),
                l((0.0, 39.96), (0.0, 0.04)),
                // A doubled edge, as some exporters write them.
                l((60.0, 40.03), (0.0, 40.0)),
                item(DxfGeom::Circle {
                    c: Point2::new(30.0, 20.0),
                    r: 8.0,
                }),
            ],
            layers: vec!["0".into()],
            unit: 1.0,
        };
        let mut sk = Sketch::default();
        sk.insert_dxf(&d, &InsertOptions::default());
        assert!(
            sk.lacks_profile() || sk.regions().len() == 1,
            "only the hole's disc"
        );
        let before: Vec<ProblemKind> = kinds(&sk);
        // The doubled edge hides two of the gaps (its ends meet the edge's): they show as ends
        // short of a curve until it is gone.
        assert_eq!(
            before.iter().filter(|k| **k == ProblemKind::Gap).count(),
            2,
            "{before:?}"
        );
        assert!(before.contains(&ProblemKind::Duplicate), "{before:?}");
        let n = sk.fix_all_safe(&DoctorOptions::default());
        assert_eq!(n, 5, "the duplicate first, then four gaps");
        assert!(kinds(&sk).is_empty(), "{:?}", kinds(&sk));
        // The plate round its hole, and the hole's disc.
        assert_eq!(sk.regions().len(), 2);
        let r = sk.clone().solve().unwrap();
        assert_eq!(r.redundant, 0);
    }
}
