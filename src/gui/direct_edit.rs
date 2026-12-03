//! Direct Edit's logic behind its panel (`docs/spec/5.5a-direct-edit.md`): the planned panel's
//! options (`part_planned`, page *Direct Edit*) become a [`DirectEditOp`] step, the preview is
//! the planned panels' worker job, and the view shows the Move triad, the Size arrow or the
//! Rotate arc. Measure From, Snap To and Snap Parallel turn picked geometry into the step's
//! number; Locate puts the triad elsewhere; Apply makes one edit and keeps the panel; each Direct
//! Edit shows a glyph on its face that opens Edit Feature.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke};

use super::CadCraftApp;
use super::manip;
use super::part_planned::{PartDialog, PartPlanned, PickedItem, Planned, Row};
use super::select::SelItem;
use crate::kernel::exact::{self, FaceShape};
use crate::kernel::{Point3, Real, Vector3};
use crate::part::direct_edit::{DirectEditOp, DirectStep};
use crate::part::{BodyOp, FaceRef, Feature};

const OPERATIONS: [&str; 5] = ["Move", "Size", "Scale", "Rotate", "Delete"];

/// The Move triad's drag: the handle (arrows 0..3, plane squares 3..6 by their normal, the
/// centre 6), the move when it began and where on the handle it began.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Triad {
    pub drag: Option<(usize, Vector3, Point3)>,
}

/// Whether the open panel is Direct Edit's.
pub(super) fn is_direct(d: &PartDialog) -> bool {
    d.kind == Planned::Part(PartPlanned::Direct)
}

/// The operation chosen (`OPERATIONS`).
fn operation(d: &PartDialog) -> &'static str {
    OPERATIONS
        .get(d.index(0, "Operation"))
        .copied()
        .unwrap_or("Move")
}

/// Options shown without their logic yet (rule 15): every option has its logic now.
pub(super) fn option_off(_label: &str, _choice: Option<&str>) -> Option<&'static str> {
    None
}

/// A row the chosen operation does not use: not drawn.
pub(super) fn row_hidden(d: &PartDialog, row: &Row) -> bool {
    let op = operation(d);
    let free = d.index(0, "Move along") == 4;
    let uniform = d.index(0, "Scale") == 0;
    let label = match *row {
        Row::Head(t) => return t != op,
        Row::Combo(l, ..) | Row::Radio(l, ..) | Row::Check(l, _) | Row::Num(l, ..) => l,
        Row::Button(l) => l,
        _ => return false,
    };
    match label {
        "Move along" | "Triad" | "Locate" | "Measure From" | "Snap To" => op != "Move",
        "Distance" => op != "Move" || free,
        "Move X" | "Move Y" | "Move Z" => op != "Move" || !free,
        "Size" | "Value" => op != "Size",
        "Scale" => op != "Scale",
        "Factor" => op != "Scale" || !uniform,
        "Scale X" | "Scale Y" | "Scale Z" => op != "Scale" || uniform,
        "Angle" | "Snap Parallel" => op != "Rotate",
        "Automatic Blending" => !matches!(op, "Move" | "Rotate"),
        _ => false,
    }
}

/// A selector the options do not use: hidden, no picks.
pub(super) fn sel_hidden(d: &PartDialog, key: &str) -> bool {
    let op = operation(d);
    match key {
        "axis" => op != "Rotate",
        "locate" => op != "Move" || !d.check(0, "Locate"),
        "from" => op != "Move" || !d.check(0, "Measure From"),
        "snap" => op != "Move" || !d.check(0, "Snap To"),
        "parallel" => op != "Rotate" || !d.check(0, "Snap Parallel"),
        _ => false,
    }
}

/// A toggle (Locate, Measure From) or check box (Snap To, Snap Parallel) changed: on, its
/// selector waits for the pick; off, its pick goes.
pub(super) fn toggled(d: &mut PartDialog, label: &str, on: bool) {
    if !is_direct(d) {
        return;
    }
    let key = match label {
        "Locate" => "locate",
        "Measure From" => "from",
        "Snap To" => "snap",
        "Snap Parallel" => "parallel",
        _ => return,
    };
    if on {
        d.active = Some(key);
    } else {
        d.picks.remove(key);
        d.items.remove(key);
        d.refs.remove(key);
        if d.active == Some(key) {
            d.active = Some("objects");
        }
    }
}

/// After an Apply: the objects go (the next edit picks its own), the options stay.
pub(super) fn applied(d: &mut PartDialog) {
    for k in ["objects", "from", "snap", "parallel"] {
        d.picks.remove(k);
        d.items.remove(k);
        d.refs.remove(k);
    }
    d.direct = Triad::default();
    d.active = Some("objects");
}

fn arr(p: &Point3) -> [Real; 3] {
    [p.x, p.y, p.z]
}

/// Picked geometry as Measure From, Snap To and Snap Parallel read it.
#[derive(Clone, Copy, Debug)]
enum Geom {
    Plane(Point3, Vector3),
    Line(Point3, Vector3),
    Point(Point3),
}

impl Geom {
    /// How far `q` stands from it along `dir`: the move along `dir` that brings it there is the
    /// opposite. A plane across `dir` counts along `dir` up to the plane, a line square to
    /// itself; a plane along `dir` or a point count their own point's distance along `dir`.
    fn along(&self, q: Point3, dir: Vector3) -> Real {
        match *self {
            Geom::Plane(p, n) if n.dot(&dir).abs() > 1e-6 => (q - p).dot(&n) / n.dot(&dir),
            // Measured square to the line: any point of it will do.
            Geom::Line(p, a) => {
                let w = q - p;
                (w - a * w.dot(&a)).dot(&dir)
            }
            Geom::Plane(p, _) | Geom::Point(p) => (q - p).dot(&dir),
        }
    }
}

/// The signed angle about unit `axis` that turns `n` parallel to `t` (either way round: the
/// smaller turn).
pub(super) fn parallel_angle(axis: Vector3, n: Vector3, t: Vector3) -> Option<Real> {
    let flat = |v: Vector3| (v - axis * v.dot(&axis)).try_normalize(1e-9);
    let (n, t) = (flat(n)?, flat(t)?);
    let turn = |t: Vector3| axis.dot(&n.cross(&t)).atan2(n.dot(&t));
    let (a, b) = (turn(t), turn(-t));
    Some(if a.abs() <= b.abs() { a } else { b })
}

/// The face's own frame for the Local triad: two directions in it and its normal.
fn local_frame(n: Vector3) -> [Vector3; 3] {
    let seed = if n.x.abs() < 0.9 {
        Vector3::x()
    } else {
        Vector3::y()
    };
    let u = (seed - n * seed.dot(&n)).normalize();
    [u, n.cross(&u), n]
}

impl CadCraftApp {
    /// The faces picked in Objects as references.
    fn direct_faces(&self, d: &PartDialog) -> Vec<FaceRef> {
        d.items_of("objects")
            .iter()
            .filter_map(|(item, at)| match item {
                SelItem::Face(f) => {
                    at.or_else(|| self.item_point(item).map(|q| arr(&q)))
                        .map(|hint| FaceRef {
                            face: f.clone(),
                            hint,
                        })
                }
                _ => None,
            })
            .collect()
    }

    /// The analytic surface of face reference `r` on the part's exact bodies.
    fn direct_shape(&self, r: &FaceRef) -> FaceShape {
        let all = &self.part().exact_bodies.0;
        exact::faces_in_solids(all, &[(r.face.as_str(), Point3::from(r.hint))])
            .pop()
            .flatten()
            .map_or(FaceShape::Other, |(b, f)| exact::face_shape(&all[b], f))
    }

    /// The step being edited (Edit Feature), if any.
    fn direct_edited(&self, d: &PartDialog) -> Option<DirectStep> {
        match self.part().features.get(d.feature?)? {
            Feature::BodyOp(b) => match &b.op {
                BodyOp::DirectEdit(o) => o.steps.first().cloned(),
                _ => None,
            },
            _ => None,
        }
    }

    /// The rotation axis picked (a straight edge, a work axis, a cylinder's axis), else the
    /// edited step's: a point and the unit direction.
    fn direct_axis(&self, d: &PartDialog) -> Option<(Point3, Vector3)> {
        let Some((item, at)) = d.items_of("axis").first() else {
            return match self.direct_edited(d) {
                Some(DirectStep::Rotate { origin, axis, .. }) => {
                    Some((Point3::from(origin), Vector3::from(axis)))
                }
                _ => None,
            };
        };
        match item {
            SelItem::Edge(e) => {
                let pts = self
                    .part()
                    .body
                    .sample_edge(*e, &crate::kernel::TessellationOptions::default())
                    .ok()?;
                let (a, b) = (*pts.first()?, *pts.last()?);
                Some((a, (b - a).try_normalize(1e-12)?))
            }
            SelItem::Feature(id) => self.part().work.axes.get(id).copied(),
            SelItem::Face(f) => {
                let hint = at.or_else(|| self.item_point(item).map(|q| arr(&q)))?;
                match self.direct_shape(&FaceRef {
                    face: f.clone(),
                    hint,
                }) {
                    FaceShape::Cylinder { origin, axis, .. } => Some((origin, axis)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The geometry of a Measure From / Snap To / Snap Parallel pick.
    fn direct_geom(&self, (item, at): &PickedItem) -> Option<Geom> {
        let part = self.part();
        match item {
            SelItem::Face(f) => {
                let hint = at.or_else(|| self.item_point(item).map(|q| arr(&q)))?;
                match self.direct_shape(&FaceRef {
                    face: f.clone(),
                    hint,
                }) {
                    FaceShape::Plane { point, normal } => Some(Geom::Plane(point, normal)),
                    FaceShape::Cylinder { origin, axis, .. } => Some(Geom::Line(origin, axis)),
                    _ => Some(Geom::Point(Point3::from(hint))),
                }
            }
            SelItem::Feature(id) => {
                if let Some(p) = part.work.planes.get(id) {
                    Some(Geom::Plane(p.origin, p.normal.into_inner()))
                } else if let Some((o, a)) = part.work.axes.get(id) {
                    Some(Geom::Line(*o, *a))
                } else {
                    part.work.points.get(id).map(|q| Geom::Point(*q))
                }
            }
            SelItem::Vertex(n) => crate::part::placement::point_of(
                &crate::part::PointRef::Vertex(n.clone()),
                &part.body,
                &part.work,
            )
            .ok()
            .map(Geom::Point),
            _ => at
                .map(Point3::from)
                .or_else(|| self.item_point(item))
                .map(Geom::Point),
        }
    }

    /// A point of the first object: the first face's hint, or the first solid's box centre.
    fn direct_anchor(&self, d: &PartDialog) -> Option<Point3> {
        if let Some(f) = self.direct_faces(d).first() {
            return Some(Point3::from(f.hint));
        }
        let solids = self.solids_of(d.items_of("objects"));
        let name = solids.first()?;
        let all = &self.part().exact_bodies.0;
        let s = all
            .iter()
            .find(|s| s.name.as_deref() == Some(name.as_str()))?;
        exact::bounds(s).map(|(lo, hi)| nalgebra::center(&lo, &hi))
    }

    /// The direction of Move: X / Y / Z, the first face's normal, or Free Move's offsets (with
    /// their length as the distance). Snap To gives the distance that brings the first object to
    /// the target, Measure From the panel's distance counted from the reference.
    fn direct_direction(
        &self,
        d: &PartDialog,
        faces: &[FaceRef],
    ) -> Result<(Vector3, Real), String> {
        let dist = d.num(0, "Distance").unwrap_or(0.0);
        let (dir, dist) = match d.index(0, "Move along") {
            1 => (Vector3::x(), dist),
            2 => (Vector3::y(), dist),
            3 => (Vector3::z(), dist),
            4 => {
                let v = Vector3::new(
                    d.num(0, "Move X").unwrap_or(0.0),
                    d.num(0, "Move Y").unwrap_or(0.0),
                    d.num(0, "Move Z").unwrap_or(0.0),
                );
                let n = v.norm();
                if n < 1e-9 {
                    return Err("type the offsets X, Y, Z".into());
                }
                return Ok((v / n, n));
            }
            _ => match faces.first().map(|r| self.direct_shape(r)) {
                Some(FaceShape::Plane { normal, .. }) => (normal, dist),
                Some(_) => return Err("Normal needs a planar face: choose X, Y or Z".into()),
                None if d.index(0, "Select") == 1 => {
                    return Err("Normal needs a planar face: choose X, Y or Z".into());
                }
                None => return Err("select the faces".into()),
            },
        };
        let at = self.direct_anchor(d);
        let reference = |key: &str| {
            d.items_of(key)
                .first()
                .and_then(|p| self.direct_geom(p))
                .zip(at)
        };
        if d.check(0, "Snap To") {
            return match reference("snap") {
                Some((g, q)) => Ok((dir, -g.along(q, dir))),
                None => Err("Snap To: select the target".into()),
            };
        }
        if d.check(0, "Measure From")
            && let Some((g, q)) = reference("from")
        {
            return Ok((dir, dist - g.along(q, dir)));
        }
        Ok((dir, dist))
    }

    /// Rotate's angle: the panel's, or with Snap Parallel the turn that makes the first face
    /// parallel to the picked plane.
    fn direct_angle(&self, d: &PartDialog, faces: &[FaceRef]) -> Result<Real, String> {
        if !d.check(0, "Snap Parallel") {
            return Ok(d.num(0, "Angle").unwrap_or(0.0).to_radians());
        }
        let Some(Geom::Plane(_, t)) = d
            .items_of("parallel")
            .first()
            .and_then(|p| self.direct_geom(p))
        else {
            return Err("Snap Parallel: select a planar face or a plane".into());
        };
        let Some(FaceShape::Plane { normal, .. }) = faces.first().map(|r| self.direct_shape(r))
        else {
            return Err("Snap Parallel turns a planar face".into());
        };
        let (_, axis) = self
            .direct_axis(d)
            .ok_or_else(|| "select the rotation axis".to_owned())?;
        parallel_angle(axis, normal, t)
            .ok_or_else(|| "Snap Parallel: the planes cannot turn parallel about this axis".into())
    }

    /// Direct Edit's definition from the panel; empty selectors keep the edited step's own picks.
    pub(super) fn direct_op_from(
        &self,
        d: &PartDialog,
        old: Option<&BodyOp>,
    ) -> Result<BodyOp, String> {
        let prev = match old {
            Some(BodyOp::DirectEdit(o)) => o.steps.first(),
            _ => None,
        };
        let mut faces = self.direct_faces(d);
        if faces.is_empty()
            && let Some(p) = prev
        {
            faces = p.faces().to_vec();
        }
        let mut solids = self.solids_of(d.items_of("objects"));
        if solids.is_empty() {
            solids = match prev {
                Some(DirectStep::MoveSolids { solids, .. } | DirectStep::Scale { solids, .. }) => {
                    solids.clone()
                }
                _ => Vec::new(),
            };
        }
        let on_solids = d.index(0, "Select") == 1;
        let blending = d.check(0, "Automatic Blending");
        let step = match operation(d) {
            "Move" if on_solids => {
                let (dir, distance) = self.direct_direction(d, &[])?;
                DirectStep::MoveSolids {
                    solids,
                    direction: [dir.x, dir.y, dir.z],
                    distance,
                }
            }
            "Move" => {
                let (dir, distance) = self.direct_direction(d, &faces)?;
                DirectStep::Move {
                    faces,
                    direction: [dir.x, dir.y, dir.z],
                    distance,
                    blending,
                }
            }
            "Size" => {
                let v = d.num(0, "Value").unwrap_or(1.0);
                match d.index(0, "Size") {
                    0 => DirectStep::Offset { faces, distance: v },
                    1 => DirectStep::Radius { faces, radius: v },
                    _ => DirectStep::Radius {
                        faces,
                        radius: v / 2.0,
                    },
                }
            }
            "Scale" => {
                let center = solids
                    .first()
                    .and_then(|n| {
                        let all = &self.part().exact_bodies.0;
                        let s = all.iter().find(|s| s.name.as_deref() == Some(n.as_str()))?;
                        exact::bounds(s)
                    })
                    .map_or(
                        match prev {
                            Some(DirectStep::Scale { center, .. }) => *center,
                            _ => [0.0; 3],
                        },
                        |(lo, hi)| arr(&nalgebra::center(&lo, &hi)),
                    );
                let axes = (d.index(0, "Scale") == 1)
                    .then(|| ["Scale X", "Scale Y", "Scale Z"].map(|l| d.num(0, l).unwrap_or(1.0)));
                DirectStep::Scale {
                    solids,
                    center,
                    factor: d.num(0, "Factor").unwrap_or(1.0),
                    axes,
                }
            }
            "Rotate" => {
                let (origin, axis) = self
                    .direct_axis(d)
                    .ok_or_else(|| "select the rotation axis".to_owned())?;
                DirectStep::Rotate {
                    angle: self.direct_angle(d, &faces)?,
                    faces,
                    origin: arr(&origin),
                    axis: [axis.x, axis.y, axis.z],
                    blending,
                }
            }
            _ => DirectStep::Delete { faces },
        };
        let op = DirectEditOp::of(step);
        op.validate()?;
        Ok(BodyOp::DirectEdit(op))
    }

    /// The edited step's faces or solids as the Objects selector's picks (Edit Feature: they are
    /// drawn in the selector's colour, rule 23).
    pub(super) fn direct_edit_picks(&self, op: &DirectEditOp) -> Vec<(String, PickedItem)> {
        let Some(s) = op.steps.first() else {
            return Vec::new();
        };
        let items: Vec<PickedItem> = match s {
            DirectStep::MoveSolids { solids, .. } | DirectStep::Scale { solids, .. } => solids
                .iter()
                .map(|n| (SelItem::Body(n.clone()), None))
                .collect(),
            _ => s
                .faces()
                .iter()
                .map(|f| (SelItem::Face(f.face.clone()), Some(f.hint)))
                .collect(),
        };
        items
            .into_iter()
            .map(|it| (self.item_label(&it.0), it))
            .collect()
    }

    /// Edit Feature of a Direct Edit: the panel's options and picks from its first step.
    pub(super) fn direct_fill(
        d: &mut PartDialog,
        op: &DirectEditOp,
        picks: Vec<(String, PickedItem)>,
    ) {
        let Some(s) = op.steps.first() else {
            return;
        };
        let (labels, items): (Vec<String>, Vec<PickedItem>) = picks.into_iter().unzip();
        d.picks.insert("objects", labels);
        d.items.insert("objects", items);
        d.refs.remove("objects");
        let opi = |n: &str| OPERATIONS.iter().position(|o| *o == n).unwrap_or(0);
        d.set_index(0, "Operation", opi(s.label()));
        let axis_of = |v: &[Real; 3]| -> usize {
            match v {
                [x, _, _] if (x.abs() - 1.0).abs() < 1e-9 => 1,
                [_, y, _] if (y.abs() - 1.0).abs() < 1e-9 => 2,
                [_, _, z] if (z.abs() - 1.0).abs() < 1e-9 => 3,
                _ => 4,
            }
        };
        let set_move = |d: &mut PartDialog, direction: &[Real; 3], distance: Real| {
            let k = axis_of(direction);
            // A unit axis's sign goes into the distance.
            let sign = direction.iter().sum::<Real>().signum();
            d.set_index(0, "Move along", k);
            if k == 4 {
                d.set_num(0, "Move X", direction[0] * distance);
                d.set_num(0, "Move Y", direction[1] * distance);
                d.set_num(0, "Move Z", direction[2] * distance);
            } else {
                d.set_num(0, "Distance", distance * sign);
            }
        };
        match s {
            DirectStep::Move {
                direction,
                distance,
                blending,
                ..
            } => {
                d.set_index(0, "Select", 0);
                set_move(d, direction, *distance);
                d.set_check(0, "Automatic Blending", *blending);
            }
            DirectStep::MoveSolids {
                direction,
                distance,
                ..
            } => {
                d.set_index(0, "Select", 1);
                set_move(d, direction, *distance);
            }
            DirectStep::Offset { distance, .. } => {
                d.set_index(0, "Size", 0);
                d.set_num(0, "Value", *distance);
            }
            DirectStep::Radius { radius, .. } => {
                d.set_index(0, "Size", 1);
                d.set_num(0, "Value", *radius);
            }
            DirectStep::Scale { factor, axes, .. } => {
                d.set_index(0, "Select", 1);
                d.set_num(0, "Factor", *factor);
                if let Some(a) = axes {
                    d.set_index(0, "Scale", 1);
                    d.set_num(0, "Scale X", a[0]);
                    d.set_num(0, "Scale Y", a[1]);
                    d.set_num(0, "Scale Z", a[2]);
                }
            }
            DirectStep::Rotate {
                angle, blending, ..
            } => {
                d.set_num(0, "Angle", angle.to_degrees());
                d.set_check(0, "Automatic Blending", *blending);
            }
            DirectStep::Delete { .. } => {}
        }
        d.active = Some("objects");
    }

    /// Snap To and Snap Parallel show the value they give in the panel (once a frame).
    pub(super) fn direct_tick(&mut self) {
        let Some(d) = self.part_planned.as_ref().filter(|d| is_direct(d)) else {
            return;
        };
        let faces = self.direct_faces(d);
        let distance =
            (operation(d) == "Move" && d.check(0, "Snap To") && d.index(0, "Move along") != 4)
                .then(|| self.direct_direction(d, &faces).ok())
                .flatten();
        let angle = (operation(d) == "Rotate" && d.check(0, "Snap Parallel"))
            .then(|| self.direct_angle(d, &faces).ok())
            .flatten();
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        if let Some((_, v)) = distance
            && d.num(0, "Distance") != Some(v)
        {
            d.set_num(0, "Distance", v);
        }
        if let Some(a) = angle
            && d.num(0, "Angle") != Some(a.to_degrees())
        {
            d.set_num(0, "Angle", a.to_degrees());
        }
    }

    /// The Size arrow (Size › Offset of a planar face) or the Rotate arc of the open Direct Edit
    /// panel, from its first face. Move has the triad instead (`direct_triad_*`).
    pub(super) fn direct_handles(&self) -> Vec<manip::Handle> {
        let Some(d) = self.part_planned.as_ref().filter(|d| is_direct(d)) else {
            return Vec::new();
        };
        let faces = self.direct_faces(d);
        let Some(first) = faces.first() else {
            return Vec::new();
        };
        let at = Point3::from(first.hint);
        match operation(d) {
            "Size" if d.index(0, "Size") == 0 => {
                let FaceShape::Plane { normal, .. } = self.direct_shape(first) else {
                    return Vec::new();
                };
                let mut h =
                    manip::plane_offset_handle(at, normal, d.num(0, "Value").unwrap_or(0.0));
                h.field = "value";
                vec![h]
            }
            "Rotate" if !d.check(0, "Snap Parallel") => {
                let Some((o, axis)) = self.direct_axis(d) else {
                    return Vec::new();
                };
                let c = o + axis * (at - o).dot(&axis);
                let r = at - c;
                if r.norm() < 1e-6 {
                    return Vec::new();
                }
                let angle = d.num(0, "Angle").unwrap_or(0.0).to_radians();
                vec![manip::plane_angle_handle(c, axis, r, angle)]
            }
            _ => Vec::new(),
        }
    }

    /// A dragged Direct Edit handle's value into the panel.
    pub(super) fn direct_manip(&mut self, field: &str, v: Real) {
        let Some(d) = self.part_planned.as_mut().filter(|d| is_direct(d)) else {
            return;
        };
        match field {
            "distance" => d.set_num(0, "Distance", v),
            "value" => d.set_num(0, "Value", v),
            "angle" => d.set_num(0, "Angle", v.to_degrees()),
            _ => {}
        }
    }

    /// The names of the faces a Direct Edit works on (its preview draws their edges).
    pub(super) fn direct_preview_faces(op: &BodyOp) -> Option<Vec<String>> {
        let BodyOp::DirectEdit(o) = op else {
            return None;
        };
        let names: Vec<String> = o
            .steps
            .iter()
            .flat_map(|s| s.faces().iter().map(|f| f.face.clone()))
            .collect();
        Some(names)
    }

    // ------------------------------------------------------------ the triad ---

    /// The first planar face's normal (the Local triad, Move along Normal).
    fn direct_normal(&self, d: &PartDialog) -> Option<Vector3> {
        match self.direct_faces(d).first().map(|r| self.direct_shape(r)) {
            Some(FaceShape::Plane { normal, .. }) => Some(normal),
            _ => None,
        }
    }

    /// The Move triad: where it stands (Locate's point or the first object, moved with the
    /// edit), its three directions (World: X, Y, Z; Local: the face's two directions and its
    /// normal), the move it stands for and the arrows' length (70 px).
    fn direct_triad(&self, rect: Rect) -> Option<(Point3, [Vector3; 3], Vector3, Real)> {
        let d = self.part_planned.as_ref().filter(|d| is_direct(d))?;
        if operation(d) != "Move" || d.check(0, "Snap To") {
            return None;
        }
        let faces = self.direct_faces(d);
        let base = d
            .items_of("locate")
            .first()
            .filter(|_| d.check(0, "Locate"))
            .and_then(|p| match self.direct_geom(p)? {
                Geom::Point(q) => Some(q),
                Geom::Plane(q, _) | Geom::Line(q, _) => p.1.map(Point3::from).or(Some(q)),
            })
            .or_else(|| self.direct_anchor(d))?;
        let axes = match (d.index(0, "Triad"), self.direct_normal(d)) {
            (1, Some(n)) => local_frame(n),
            _ => [Vector3::x(), Vector3::y(), Vector3::z()],
        };
        let moved = self
            .direct_direction(d, &faces)
            .map(|(dir, dist)| dir * dist)
            .unwrap_or_else(|_| Vector3::zeros());
        let o = base + moved;
        let p0 = self.camera.project(&o, rect)?;
        let px = axes
            .iter()
            .filter_map(|a| self.camera.project(&(o + a), rect))
            .map(|q| q.distance(p0) as Real)
            .fold(0.0, Real::max);
        (px > 1e-9).then(|| (o, axes, moved, 70.0 / px))
    }

    /// The triad handle under `p`: an arrow 0..3, a plane square 3..6 or the centre 6.
    pub(super) fn direct_triad_hit(&self, p: Pos2, rect: Rect) -> Option<usize> {
        let (o, axes, _, len) = self.direct_triad(rect)?;
        let screen = |q: Point3| self.camera.project(&q, rect);
        if screen(o).is_some_and(|c| c.distance(p) <= 7.0) {
            return Some(6);
        }
        for k in 0..3 {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            if screen(o + (axes[i] + axes[j]) * (0.3 * len)).is_some_and(|c| c.distance(p) <= 8.0) {
                return Some(3 + k);
            }
        }
        (0..3).find(
            |&k| match (screen(o + axes[k] * (0.2 * len)), screen(o + axes[k] * len)) {
                (Some(a), Some(b)) => seg_dist(p, a, b) <= 8.0,
                _ => false,
            },
        )
    }

    /// Where the cursor ray meets handle `h`'s line or plane through `o`.
    fn direct_on_handle(
        &self,
        h: usize,
        o: Point3,
        axes: &[Vector3; 3],
        p: Pos2,
        rect: Rect,
    ) -> Option<Point3> {
        let (ro, rd) = self.camera.ray(p, rect)?;
        let rd = rd.try_normalize(1e-12)?;
        let on_plane = |n: Vector3| {
            let den = rd.dot(&n);
            (den.abs() > 1e-9).then(|| ro + rd * ((o - ro).dot(&n) / den))
        };
        match h {
            0..3 => {
                let a = axes[h];
                let w = ro - o;
                let ad = a.dot(&rd);
                let den = 1.0 - ad * ad;
                if den < 1e-9 {
                    return None; // looking along the arrow
                }
                Some(o + a * ((w.dot(&a) - ad * w.dot(&rd)) / den))
            }
            3..6 => on_plane(axes[h - 3]),
            _ => on_plane(self.camera.frame().0),
        }
    }

    /// The move `v` into the panel: along the face's normal or an axis when it lies along one
    /// (Normal / X / Y / Z and the distance), else Free Move's offsets.
    fn direct_set_move(&mut self, v: Vector3, normal: Option<Vector3>) {
        let Some(d) = self.part_planned.as_mut().filter(|d| is_direct(d)) else {
            return;
        };
        let along =
            |a: Vector3| v.norm() > 1e-9 && (v.normalize().dot(&a).abs() - 1.0).abs() < 1e-9;
        if let Some(n) = normal.filter(|n| along(*n)) {
            d.set_index(0, "Move along", 0);
            d.set_num(0, "Distance", v.dot(&n));
            return;
        }
        for (k, a) in [Vector3::x(), Vector3::y(), Vector3::z()]
            .into_iter()
            .enumerate()
        {
            if along(a) {
                d.set_index(0, "Move along", k + 1);
                d.set_num(0, "Distance", v.dot(&a));
                return;
            }
        }
        d.set_index(0, "Move along", 4);
        d.set_num(0, "Move X", v.x);
        d.set_num(0, "Move Y", v.y);
        d.set_num(0, "Move Z", v.z);
    }

    /// The view's input for the triad: drags of its arrows (along one direction), squares (in a
    /// plane) and centre (in the view's plane), in 0.5 mm steps (Ctrl: free). Returns whether
    /// the triad has the pointer.
    pub(super) fn direct_triad_input(
        &mut self,
        response: &egui::Response,
        ui: &egui::Ui,
        rect: Rect,
    ) -> bool {
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(p) = ui.input(|i| i.pointer.press_origin())
            && let Some(h) = self.direct_triad_hit(p, rect)
            && let Some((o, axes, moved, _)) = self.direct_triad(rect)
            && let Some(at) = self.direct_on_handle(h, o, &axes, p, rect)
            && let Some(d) = self.part_planned.as_mut()
        {
            d.direct.drag = Some((h, moved, at));
            return true;
        }
        let Some((h, v0, at0)) = self
            .part_planned
            .as_ref()
            .filter(|d| is_direct(d))
            .and_then(|d| d.direct.drag)
        else {
            return false;
        };
        if response.dragged_by(egui::PointerButton::Primary)
            && let Some(cursor) = response.interact_pointer_pos()
            && let Some((o, axes, moved, _)) = self.direct_triad(rect)
        {
            // Measured on the handle where the drag began (the triad follows the move).
            let start = o - moved + v0;
            if let Some(at) = self.direct_on_handle(h, start, &axes, cursor, rect) {
                let mut delta = at - at0;
                if h < 3 {
                    delta = axes[h] * delta.dot(&axes[h]);
                }
                let fine = ui.input(|i| i.modifiers.ctrl);
                let step = if fine { 0.01 } else { 0.5 };
                let snap = |x: Real| (x / step).round() * step;
                // Snapped along the triad's own directions.
                let w = v0 + delta;
                let v = axes[0] * snap(w.dot(&axes[0]))
                    + axes[1] * snap(w.dot(&axes[1]))
                    + axes[2] * snap(w.dot(&axes[2]));
                let normal = self
                    .part_planned
                    .as_ref()
                    .and_then(|d| self.direct_normal(d));
                if (v - moved).norm() > 1e-12 {
                    self.direct_set_move(v, normal);
                }
            }
        }
        if response.drag_stopped()
            && let Some(d) = self.part_planned.as_mut()
        {
            d.direct.drag = None;
        }
        true
    }

    /// Draws the triad: red / green / blue arrows, plane squares, the centre; the handle under
    /// the cursor is lit.
    pub(super) fn direct_triad_draw(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        let Some((o, axes, _, len)) = self.direct_triad(rect) else {
            return;
        };
        let c = super::theme::canvas();
        let colours = [c.axis_x, c.axis_y, c.axis_z];
        let hot = self
            .part_planned
            .as_ref()
            .and_then(|d| d.direct.drag.as_ref().map(|x| x.0))
            .or_else(|| pointer.and_then(|p| self.direct_triad_hit(p, rect)));
        let screen = |q: Point3| self.camera.project(&q, rect);
        let Some(c0) = screen(o) else {
            return;
        };
        for (k, &colour) in colours.iter().enumerate() {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            let quad: Vec<Pos2> = [(0.2, 0.2), (0.4, 0.2), (0.4, 0.4), (0.2, 0.4)]
                .iter()
                .filter_map(|(a, b)| screen(o + axes[i] * (a * len) + axes[j] * (b * len)))
                .collect();
            if quad.len() == 4 {
                let lit = hot == Some(3 + k);
                painter.add(egui::Shape::convex_polygon(
                    quad,
                    super::theme::with_alpha(colour, if lit { 150 } else { 50 }),
                    Stroke::new(if lit { 2.0 } else { 1.0 }, colour),
                ));
            }
        }
        for (k, a) in axes.iter().enumerate() {
            let Some(tip) = screen(o + a * len) else {
                continue;
            };
            let w = if hot == Some(k) { 4.0 } else { 2.5 };
            painter.line_segment([c0, tip], Stroke::new(w, colours[k]));
            let dir = (tip - c0).normalized();
            let side = egui::vec2(-dir.y, dir.x) * 5.0;
            painter.add(egui::Shape::convex_polygon(
                vec![tip + dir * 10.0, tip + side, tip - side],
                colours[k],
                Stroke::NONE,
            ));
        }
        let lit = hot == Some(6);
        painter.circle(
            c0,
            if lit { 7.0 } else { 5.0 },
            Color32::WHITE,
            Stroke::new(1.5, Color32::from_gray(60)),
        );
    }

    /// A click on the triad is no pick (it only drags); a click on a Direct Edit glyph opens
    /// that feature's Edit Feature. Either takes the click from the view.
    pub(super) fn direct_view_click(&mut self, response: &mut egui::Response, rect: Rect) {
        if !response.clicked_by(egui::PointerButton::Primary) {
            return;
        }
        let Some(p) = response.interact_pointer_pos() else {
            return;
        };
        let glyph = self.direct_glyph_at(p, rect);
        if glyph.is_none() && self.direct_triad_hit(p, rect).is_none() {
            return;
        }
        response
            .flags
            .remove(egui::response::Flags::CLICKED | egui::response::Flags::FAKE_PRIMARY_CLICKED);
        if let Some(k) = glyph {
            self.edit_feature_dialog(k);
        }
    }

    // ------------------------------------------------------------ the glyphs ---

    /// Each Direct Edit's first face as it stands now: a point on its piece nearest the edit's
    /// hint (the edit moved the face away from the hint), kept per body (rule 20).
    fn direct_glyph_points(&self) -> Vec<(usize, Point3)> {
        thread_local! {
            static CACHE: std::cell::RefCell<(String, Vec<(usize, Point3)>)> =
                Default::default();
        }
        let key = self.body_key();
        if let Some(v) = CACHE.with(|c| {
            let c = c.borrow();
            (c.0 == key).then(|| c.1.clone())
        }) {
            return v;
        }
        let part = self.part();
        let all = &part.exact_bodies.0;
        let mut out = Vec::new();
        for (k, f) in part.features.iter().enumerate() {
            let Feature::BodyOp(b) = f else {
                continue;
            };
            let BodyOp::DirectEdit(o) = &b.op else {
                continue;
            };
            if part.is_suppressed(k) || k >= part.build_limit() {
                continue;
            }
            let Some(r) = o.steps.first().and_then(|s| s.faces().first()) else {
                continue;
            };
            let hint = Point3::from(r.hint);
            let at = exact::faces_in_solids(all, &[(r.face.as_str(), hint)])
                .pop()
                .flatten()
                .and_then(|(bi, fi)| exact::face_point(&all[bi], fi))
                .unwrap_or(hint);
            out.push((k, at));
        }
        CACHE.with(|c| *c.borrow_mut() = (key, out.clone()));
        out
    }

    /// Each Direct Edit of the part: where its glyph stands (beside its first face's point,
    /// where the eye sees it) and its index.
    fn direct_glyphs(&self, rect: Rect) -> Vec<(usize, Pos2)> {
        let mut out = Vec::new();
        for (k, q) in self.direct_glyph_points() {
            let Some(sp) = self.camera.project(&q, rect) else {
                continue;
            };
            // Hidden behind another face: no glyph.
            let seen = self.camera.ray(sp, rect).is_some_and(|(eye, dir)| {
                let Some(dir) = dir.try_normalize(1e-12) else {
                    return false;
                };
                let far = (q - eye).dot(&dir);
                self.picker()
                    .pick(&eye, &dir)
                    .is_none_or(|(_, t)| t >= far - (far.abs() * 1e-3).max(0.05))
            });
            if seen {
                out.push((k, sp + egui::vec2(14.0, -14.0)));
            }
        }
        out
    }

    /// The glyph under `p`: the feature it edits.
    pub(super) fn direct_glyph_at(&self, p: Pos2, rect: Rect) -> Option<usize> {
        if !self.direct_glyphs_shown() {
            return None;
        }
        self.direct_glyphs(rect)
            .into_iter()
            .find(|(_, at)| at.distance(p) <= 9.0)
            .map(|(k, _)| k)
    }

    /// Glyphs show in the idle part view only.
    fn direct_glyphs_shown(&self) -> bool {
        !self.open_state().command_open()
            && self.editing.is_none()
            && !self.is_assembly()
            && !self.is_drawing()
    }

    /// Draws the Direct Edit glyphs (a small box with "DE"; lit under the cursor).
    pub(super) fn direct_glyphs_draw(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        if !self.direct_glyphs_shown() {
            return;
        }
        let c = super::theme::canvas();
        for (_, at) in self.direct_glyphs(rect) {
            let lit = pointer.is_some_and(|p| at.distance(p) <= 9.0);
            let r = Rect::from_center_size(at, egui::vec2(20.0, 14.0));
            painter.rect_filled(
                r,
                3.0,
                if lit {
                    c.hover_edge
                } else {
                    Color32::from_rgba_unmultiplied(40, 40, 48, 210)
                },
            );
            painter.text(
                at,
                egui::Align2::CENTER_CENTER,
                "DE",
                egui::FontId::proportional(10.0),
                Color32::WHITE,
            );
        }
    }
}

fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_sq().max(1e-9)).clamp(0.0, 1.0);
    (a + ab * t).distance(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parallel_angle_takes_the_smaller_turn() {
        let z = Vector3::z();
        // A face whose normal is X turned about Z until it is parallel to a plane facing Y.
        let a = parallel_angle(z, Vector3::x(), Vector3::y()).unwrap();
        assert!((a - std::f64::consts::FRAC_PI_2).abs() < 1e-12, "{a}");
        // Either way round: 30° rather than 150°.
        let t = Vector3::new(
            -(30f64.to_radians().cos()),
            -(30f64.to_radians().sin()),
            0.0,
        );
        let a = parallel_angle(z, Vector3::x(), t).unwrap();
        assert!((a - 30f64.to_radians()).abs() < 1e-12, "{}", a.to_degrees());
        // Along the axis: no turn makes them parallel.
        assert!(parallel_angle(z, z, Vector3::x()).is_none());
    }

    #[test]
    fn a_plane_counts_along_the_move() {
        let g = Geom::Plane(Point3::new(0.0, 0.0, 10.0), Vector3::z());
        // A face at z = 4 moving up: 6 mm short of the plane.
        assert!((g.along(Point3::new(1.0, 2.0, 4.0), Vector3::z()) + 6.0).abs() < 1e-12);
        let p = Geom::Point(Point3::new(5.0, 0.0, 0.0));
        assert!((p.along(Point3::new(2.0, 9.0, 0.0), Vector3::x()) + 3.0).abs() < 1e-12);
    }

    #[test]
    fn the_local_frame_is_right_handed() {
        let n = Vector3::new(1.0, 1.0, 0.0).normalize();
        let [u, v, w] = local_frame(n);
        assert!((u.cross(&v) - w).norm() < 1e-12);
        assert!(u.dot(&n).abs() < 1e-12);
    }
}
