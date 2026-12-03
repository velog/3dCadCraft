//! Direct Edit's logic behind its panel (`docs/spec/5.5a-direct-edit.md`): the planned panel's
//! options (`part_planned`, page *Direct Edit*) become a [`DirectEditOp`] step, the preview is
//! the planned panels' worker job, and the view shows the distance arrow or the angle arc.

use super::CadCraftApp;
use super::manip;
use super::part_planned::{PartDialog, PartPlanned, Planned, Row};
use super::select::SelItem;
use crate::kernel::exact::{self, FaceShape};
use crate::kernel::{Point3, Real, Vector3};
use crate::part::direct_edit::{DirectEditOp, DirectStep};
use crate::part::{BodyOp, FaceRef};

const OPERATIONS: [&str; 5] = ["Move", "Size", "Scale", "Rotate", "Delete"];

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

/// Options shown without their logic yet (rule 15): the tooltip says so.
pub(super) fn option_off(label: &str, choice: Option<&str>) -> Option<&'static str> {
    match (label, choice) {
        ("Snap To", None) => Some("Comes later: alignment with other geometry (spec 5.5a §3)"),
        ("Snap Parallel", None) => Some("Comes later: a face kept parallel (spec 5.5a §3)"),
        ("Scale", Some("Non Uniform")) => {
            Some("Comes later: the kernel scales uniformly (spec 5.5a §3)")
        }
        ("Triad", Some("Local")) => {
            Some("Comes later: Move along Normal is the face's own direction (spec 5.5a §3)")
        }
        _ => None,
    }
}

/// A row the chosen operation does not use: not drawn.
pub(super) fn row_hidden(d: &PartDialog, row: &Row) -> bool {
    let op = operation(d);
    let free = d.index(0, "Move along") == 4;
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
        "Scale" | "Factor" => op != "Scale",
        "Scale X" | "Scale Y" | "Scale Z" => true,
        "Angle" | "Snap Parallel" => op != "Rotate",
        "Automatic Blending" => !matches!(op, "Move" | "Rotate"),
        _ => false,
    }
}

fn arr(p: &Point3) -> [Real; 3] {
    [p.x, p.y, p.z]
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

    /// The rotation axis picked (a straight edge, a work axis, a cylinder's axis): a point and
    /// the unit direction.
    fn direct_axis(&self, d: &PartDialog) -> Option<(Point3, Vector3)> {
        let (item, at) = d.items_of("axis").first()?;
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

    /// The direction of Move: X / Y / Z, the first face's normal, or Free Move's offsets (with
    /// their length as the distance).
    fn direct_direction(
        &self,
        d: &PartDialog,
        faces: &[FaceRef],
    ) -> Result<(Vector3, Real), String> {
        let dist = d.num(0, "Distance").unwrap_or(0.0);
        match d.index(0, "Move along") {
            1 => Ok((Vector3::x(), dist)),
            2 => Ok((Vector3::y(), dist)),
            3 => Ok((Vector3::z(), dist)),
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
                Ok((v / n, n))
            }
            _ => match faces.first().map(|r| self.direct_shape(r)) {
                Some(FaceShape::Plane { normal, .. }) => Ok((normal, dist)),
                Some(_) => Err("Normal needs a planar face: choose X, Y or Z".into()),
                None => Err("select the faces".into()),
            },
        }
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
                    .map_or([0.0; 3], |(lo, hi)| arr(&nalgebra::center(&lo, &hi)))
                    .to_owned();
                DirectStep::Scale {
                    solids,
                    center,
                    factor: d.num(0, "Factor").unwrap_or(1.0),
                }
            }
            "Rotate" => {
                let (origin, axis) = match (self.direct_axis(d), prev) {
                    (Some(a), _) => (arr(&a.0), [a.1.x, a.1.y, a.1.z]),
                    (None, Some(DirectStep::Rotate { origin, axis, .. })) => (*origin, *axis),
                    _ => return Err("select the rotation axis".into()),
                };
                DirectStep::Rotate {
                    faces,
                    origin,
                    axis,
                    angle: d.num(0, "Angle").unwrap_or(0.0).to_radians(),
                    blending,
                }
            }
            _ => DirectStep::Delete { faces },
        };
        let op = DirectEditOp::of(step);
        op.validate()?;
        Ok(BodyOp::DirectEdit(op))
    }

    /// Edit Feature of a Direct Edit: the panel's options from its first step.
    pub(super) fn direct_fill(d: &mut PartDialog, op: &DirectEditOp) {
        let Some(s) = op.steps.first() else {
            return;
        };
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
        match s {
            DirectStep::Move {
                direction,
                distance,
                blending,
                ..
            } => {
                d.set_index(0, "Select", 0);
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
                d.set_check(0, "Automatic Blending", *blending);
            }
            DirectStep::MoveSolids {
                direction,
                distance,
                ..
            } => {
                d.set_index(0, "Select", 1);
                let k = axis_of(direction);
                d.set_index(0, "Move along", k);
                d.set_num(0, "Distance", *distance);
            }
            DirectStep::Offset { distance, .. } => {
                d.set_index(0, "Size", 0);
                d.set_num(0, "Value", *distance);
            }
            DirectStep::Radius { radius, .. } => {
                d.set_index(0, "Size", 1);
                d.set_num(0, "Value", *radius);
            }
            DirectStep::Scale { factor, .. } => {
                d.set_index(0, "Select", 1);
                d.set_num(0, "Factor", *factor);
            }
            DirectStep::Rotate {
                angle, blending, ..
            } => {
                d.set_num(0, "Angle", angle.to_degrees());
                d.set_check(0, "Automatic Blending", *blending);
            }
            DirectStep::Delete { .. } => {}
        }
    }

    /// The arrow (Move along an axis or a normal, Size › Offset) or the angle arc (Rotate) of the
    /// open Direct Edit panel, from its first face.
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
            "Move" if d.index(0, "Move along") != 4 && d.index(0, "Select") == 0 => {
                let Ok((dir, dist)) = self.direct_direction(d, &faces) else {
                    return Vec::new();
                };
                vec![manip::plane_offset_handle(at, dir, dist)]
            }
            "Size" if d.index(0, "Size") == 0 => {
                let FaceShape::Plane { normal, .. } = self.direct_shape(first) else {
                    return Vec::new();
                };
                let mut h =
                    manip::plane_offset_handle(at, normal, d.num(0, "Value").unwrap_or(0.0));
                h.field = "value";
                vec![h]
            }
            "Rotate" => {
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
}
