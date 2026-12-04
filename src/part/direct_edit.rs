//! Direct Edit (`docs/spec/5.5a-direct-edit.md`, `BodyOp::DirectEdit`, format revision 79):
//! faces moved, resized, turned or deleted, solids moved or scaled, on the body as it stands —
//! no history needed (an imported body works the same way). The steps apply in order.
//!
//! Faces are [`FaceRef`]s (name + a point); a face that is gone is the feature's health. The
//! kernel's local operations keep every face's name (`kernel::exact::direct_edit`).

use serde::{Deserialize, Serialize};

use super::expr::Unit;
use super::shell::FaceRef;
use crate::kernel::Real;

fn yes() -> bool {
    true
}

fn is_true(b: &bool) -> bool {
    *b
}

/// One edit of Direct Edit.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum DirectStep {
    /// Move: the faces moved `distance` along `direction` (unit, model coordinates); their
    /// neighbours extend or trim. Along a planar face's normal it is a Press / Pull.
    Move {
        /// The faces.
        faces: Vec<FaceRef>,
        /// The direction (unit).
        direction: [Real; 3],
        /// How far (mm).
        distance: Real,
        /// Automatic Blending: rounds on a moved face are taken off and made again.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        blending: bool,
    },
    /// Size › Offset: the faces moved `distance` along their outward normals.
    Offset {
        /// The faces.
        faces: Vec<FaceRef>,
        /// How far (mm; negative into the body).
        distance: Real,
    },
    /// Size › Radius (Diameter shows twice the value): cylinders or rounds given a new radius.
    Radius {
        /// The faces (cylinders, rounds).
        faces: Vec<FaceRef>,
        /// The new radius (mm).
        radius: Real,
    },
    /// Rotate: the faces turned `angle` (radians, right-handed) about the line through `origin`
    /// along `axis` (unit).
    Rotate {
        /// The faces.
        faces: Vec<FaceRef>,
        /// A point of the axis.
        origin: [Real; 3],
        /// The axis direction (unit).
        axis: [Real; 3],
        /// The angle (radians).
        angle: Real,
        /// Automatic Blending.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        blending: bool,
    },
    /// Delete: the faces deleted, the gap healed.
    Delete {
        /// The faces.
        faces: Vec<FaceRef>,
    },
    /// Move of whole solids by `distance` along `direction`.
    MoveSolids {
        /// The solids (persistent names).
        solids: Vec<String>,
        /// The direction (unit).
        direction: [Real; 3],
        /// How far (mm).
        distance: Real,
    },
    /// Scale of whole solids about `center`: Uniform by `factor`, Non Uniform by `axes` (X, Y, Z;
    /// `factor` is then ignored).
    Scale {
        /// The solids (persistent names).
        solids: Vec<String>,
        /// The fixed point.
        center: [Real; 3],
        /// The factor.
        factor: Real,
        /// Non Uniform: a factor along each of X, Y and Z.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axes: Option<[Real; 3]>,
    },
}

impl DirectStep {
    /// The operation's name (browser, errors).
    pub fn label(&self) -> &'static str {
        match self {
            DirectStep::Move { .. } | DirectStep::MoveSolids { .. } => "Move",
            DirectStep::Offset { .. } | DirectStep::Radius { .. } => "Size",
            DirectStep::Rotate { .. } => "Rotate",
            DirectStep::Delete { .. } => "Delete",
            DirectStep::Scale { .. } => "Scale",
        }
    }

    /// The faces it works on (empty for solids).
    pub fn faces(&self) -> &[FaceRef] {
        match self {
            DirectStep::Move { faces, .. }
            | DirectStep::Offset { faces, .. }
            | DirectStep::Radius { faces, .. }
            | DirectStep::Rotate { faces, .. }
            | DirectStep::Delete { faces } => faces,
            DirectStep::MoveSolids { .. } | DirectStep::Scale { .. } => &[],
        }
    }

    /// Its number, as the feature's parameter: the field name and unit.
    pub fn field(&self) -> Option<(&'static str, Unit)> {
        match self {
            DirectStep::Move { .. } | DirectStep::MoveSolids { .. } => Some(("distance", Unit::Mm)),
            DirectStep::Offset { .. } => Some(("distance", Unit::Mm)),
            DirectStep::Radius { .. } => Some(("radius", Unit::Mm)),
            DirectStep::Rotate { .. } => Some(("angle", Unit::Deg)),
            DirectStep::Scale { .. } => Some(("factor", Unit::Ul)),
            DirectStep::Delete { .. } => None,
        }
    }

    /// The value of its number.
    pub fn value(&self) -> Option<Real> {
        match self {
            DirectStep::Move { distance, .. }
            | DirectStep::MoveSolids { distance, .. }
            | DirectStep::Offset { distance, .. } => Some(*distance),
            DirectStep::Radius { radius, .. } => Some(*radius),
            DirectStep::Rotate { angle, .. } => Some(*angle),
            DirectStep::Scale { factor, .. } => Some(*factor),
            DirectStep::Delete { .. } => None,
        }
    }

    /// Sets its number.
    pub fn set_value(&mut self, v: Real) {
        match self {
            DirectStep::Move { distance, .. }
            | DirectStep::MoveSolids { distance, .. }
            | DirectStep::Offset { distance, .. } => *distance = v,
            DirectStep::Radius { radius, .. } => *radius = v,
            DirectStep::Rotate { angle, .. } => *angle = v,
            DirectStep::Scale { factor, .. } => *factor = v,
            DirectStep::Delete { .. } => {}
        }
    }

    fn validate(&self) -> Result<(), String> {
        let unit = |d: &[Real; 3]| {
            let n = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            n.is_finite() && (n - 1.0).abs() < 1e-6
        };
        match self {
            DirectStep::MoveSolids { solids, .. } | DirectStep::Scale { solids, .. }
                if solids.is_empty() =>
            {
                return Err("select the solids".into());
            }
            DirectStep::MoveSolids { .. } | DirectStep::Scale { .. } => {}
            _ if self.faces().is_empty() => return Err("select the faces".into()),
            _ => {}
        }
        match self {
            DirectStep::Move {
                direction,
                distance,
                ..
            }
            | DirectStep::MoveSolids {
                direction,
                distance,
                ..
            } => {
                if !unit(direction) {
                    return Err("the direction has no length".into());
                }
                if !distance.is_finite() {
                    return Err("the distance is not a number".into());
                }
            }
            DirectStep::Offset { distance, .. } if !distance.is_finite() => {
                return Err("the distance is not a number".into());
            }
            DirectStep::Radius { radius, .. } if !(radius.is_finite() && *radius > 0.0) => {
                return Err("the radius must be greater than 0".into());
            }
            DirectStep::Rotate { axis, angle, .. } => {
                if !unit(axis) {
                    return Err("the axis has no direction".into());
                }
                if !angle.is_finite() {
                    return Err("the angle is not a number".into());
                }
            }
            DirectStep::Scale { axes: Some(a), .. }
                if !a.iter().all(|f| f.is_finite() && *f > 0.0) =>
            {
                return Err("each scale factor must be greater than 0".into());
            }
            DirectStep::Scale {
                factor, axes: None, ..
            } if !(factor.is_finite() && *factor > 0.0) => {
                return Err("the scale factor must be greater than 0".into());
            }
            _ => {}
        }
        Ok(())
    }
}

/// Direct Edit: its steps in order.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DirectEditOp {
    /// The edits, applied in order.
    pub steps: Vec<DirectStep>,
}

impl DirectEditOp {
    /// One edit.
    pub fn of(step: DirectStep) -> Self {
        Self { steps: vec![step] }
    }

    /// Refuses a definition that cannot be built.
    pub fn validate(&self) -> Result<(), String> {
        if self.steps.is_empty() {
            return Err("nothing to edit".into());
        }
        self.steps.iter().try_for_each(DirectStep::validate)
    }

    /// The browser's tooltip.
    pub fn describe(&self) -> String {
        let one = |s: &DirectStep| match s {
            DirectStep::Move {
                faces, distance, ..
            } => format!("Move {} face(s) {distance} mm", faces.len()),
            DirectStep::Offset { faces, distance } => {
                format!("Offset {} face(s) {distance} mm", faces.len())
            }
            DirectStep::Radius { faces, radius } => {
                format!("Radius of {} face(s) {radius} mm", faces.len())
            }
            DirectStep::Rotate { faces, angle, .. } => {
                format!("Rotate {} face(s) {:.3}°", faces.len(), angle.to_degrees())
            }
            DirectStep::Delete { faces } => format!("Delete {} face(s)", faces.len()),
            DirectStep::MoveSolids {
                solids, distance, ..
            } => format!("Move {} solid(s) {distance} mm", solids.len()),
            DirectStep::Scale {
                solids,
                axes: Some(a),
                ..
            } => format!(
                "Scale {} solid(s) by {} x {} x {}",
                solids.len(),
                a[0],
                a[1],
                a[2]
            ),
            DirectStep::Scale { solids, factor, .. } => {
                format!("Scale {} solid(s) by {factor}", solids.len())
            }
        };
        let v: Vec<String> = self.steps.iter().map(one).collect();
        v.join(", ")
    }

    /// The first step's number as the feature's parameter.
    pub fn fields(&self) -> Vec<(&'static str, Unit)> {
        self.steps
            .first()
            .and_then(DirectStep::field)
            .into_iter()
            .collect()
    }

    /// A field's value.
    pub fn value(&self, field: &str) -> Option<Real> {
        let s = self.steps.first()?;
        (s.field()?.0 == field).then(|| s.value()).flatten()
    }

    /// Sets a field.
    pub fn set(&mut self, field: &str, v: Real) {
        if let Some(s) = self.steps.first_mut()
            && s.field().is_some_and(|(f, _)| f == field)
        {
            s.set_value(v);
        }
    }
}

// ------------------------------------------------------------- building ---

use super::exact::Fail;
use crate::kernel::exact::{self, ExactOp, ExactSolid, FaceShape};
use crate::kernel::{Point3, Vector3};
use Fail::User;

fn p3(a: &[Real; 3]) -> Point3 {
    Point3::new(a[0], a[1], a[2])
}

fn v3(a: &[Real; 3]) -> Vector3 {
    Vector3::new(a[0], a[1], a[2])
}

/// The rigid motion of a step: turn `angle` about (`origin`, `axis`), then move by `translate`.
#[derive(Clone, Copy)]
struct Motion {
    translate: Vector3,
    origin: Point3,
    axis: Vector3,
    angle: Real,
}

impl Motion {
    fn apply(&self, q: Point3) -> Point3 {
        let r = nalgebra::Rotation3::from_axis_angle(
            &nalgebra::Unit::new_normalize(self.axis),
            self.angle,
        );
        self.origin + r * (q - self.origin) + self.translate
    }
}

/// The kernel's refusal as the feature's health.
fn kernel(step: &DirectStep) -> impl Fn(String) -> Fail + '_ {
    move |e| User(format!("{}: {e}", step.label()))
}

/// The body holding `r` and the face's index in it.
fn find(all: &[ExactSolid], r: &FaceRef) -> Result<(usize, usize), Fail> {
    exact::faces_in_solids(all, &[(r.face.as_str(), p3(&r.hint))])
        .pop()
        .flatten()
        .ok_or_else(|| User(format!("the face {} no longer exists", r.face)))
}

/// A point on face `f` of `s`.
fn point_on(s: &ExactSolid, f: usize, r: &FaceRef) -> Result<Point3, Fail> {
    exact::face_point(s, f).ok_or_else(|| User(format!("the face {} has no points", r.face)))
}

/// A round's own data: its feature prefix (`Fillet1` of `Fillet1:Round[A|B]`) and the two faces
/// it joins.
fn round_of(name: &str) -> Option<(&str, Vec<&str>)> {
    let (prefix, rest) = name.split_once(":Round[")?;
    let inner = rest.strip_suffix(']')?;
    Some((prefix, inner.split('|').collect()))
}

/// The face of `s` at `at` (`usize::MAX` when none: its shape then reads as Other).
fn f_on(s: &ExactSolid, at: Point3) -> usize {
    exact::face_at(s, at).unwrap_or(usize::MAX)
}

/// The radius of a round face, from its surface.
fn round_radius(s: &ExactSolid, f: usize) -> Option<Real> {
    match exact::face_shape(s, f) {
        FaceShape::Cylinder { radius, .. } => Some(radius),
        FaceShape::Torus { minor, .. } => Some(minor),
        _ => None,
    }
}

/// Face `r` of `all[b]` moved by `m`; with `blending`, the rounds on it come off first and are
/// made again on the moved edges at their radii (Inventor's Automatic Blending).
fn transform(
    all: &mut [ExactSolid],
    r: &FaceRef,
    m: Motion,
    blending: bool,
    step: &DirectStep,
) -> Result<(), Fail> {
    let (b, f) = find(all, r)?;
    let s = all[b].clone();
    let at = point_on(&s, f, r)?;
    // The rounds touching the face (their names list the faces they join).
    let mut rounds: Vec<(usize, String, Real, Point3)> = Vec::new();
    if blending {
        for (k, n) in s.names().iter().enumerate() {
            let Some(n) = n else { continue };
            let Some((prefix, joins)) = round_of(n) else {
                continue;
            };
            if !joins.contains(&r.face.as_str()) {
                continue;
            }
            let (Some(rad), Some(q)) = (round_radius(&s, k), exact::face_point(&s, k)) else {
                continue;
            };
            rounds.push((k, prefix.to_owned(), rad, q));
        }
    }
    let base = if rounds.is_empty() {
        s
    } else {
        let idx: Vec<usize> = rounds.iter().map(|x| x.0).collect();
        exact::delete_faces(&s, &idx, true).map_err(kernel(step))?
    };
    let mut out = exact::transform_face(&base, at, m.translate, m.origin, m.axis, m.angle)
        .map_err(kernel(step))?;
    // Where the rounds' edges went: a plane moves only along its normal (its motion within
    // itself changes nothing), so the edge does too.
    let mut moved = m;
    if let FaceShape::Plane { normal, .. } = exact::face_shape(&base, f_on(&base, at)) {
        moved.translate = normal * normal.dot(&m.translate);
    }
    for (_, prefix, rad, q) in &rounds {
        out = exact::fillet(&out, &[moved.apply(*q)], *rad, prefix).map_err(kernel(step))?;
    }
    all[b] = out;
    Ok(())
}

/// Face `r` (a cylinder or a round) given radius `radius`.
fn resize(
    all: &mut [ExactSolid],
    r: &FaceRef,
    radius: Real,
    step: &DirectStep,
) -> Result<(), Fail> {
    let (b, f) = find(all, r)?;
    let s = all[b].clone();
    let at = point_on(&s, f, r)?;
    if let Some((prefix, _)) = round_of(&r.face) {
        // A round: back to its sharp edge, then rounded again.
        let faces = exact::same_surface(&s, &[f]);
        let sharp = exact::delete_faces(&s, &faces, true).map_err(kernel(step))?;
        all[b] = exact::fillet(&sharp, &[at], radius, prefix).map_err(kernel(step))?;
        return Ok(());
    }
    let FaceShape::Cylinder {
        origin,
        axis,
        radius: r0,
    } = exact::face_shape(&s, f)
    else {
        return Err(User(format!(
            "{}: the face {} is not a cylinder or a round",
            step.label(),
            r.face
        )));
    };
    let wall = Wall {
        origin,
        axis,
        radius: r0,
    };
    let boss = !is_hole(&s, at, wall);
    if !boss && let Some(done) = rebore(&s, f, wall, Vector3::zeros(), radius) {
        all[b] = done;
        return Ok(());
    }
    // The kernel's offset of the wall: a hole's outward normal points at its axis.
    let d = if boss { radius - r0 } else { r0 - radius };
    all[b] = exact::offset_faces(&s, &[at], d).map_err(kernel(step))?;
    Ok(())
}

/// A cylinder face's axis and radius.
#[derive(Clone, Copy)]
struct Wall {
    origin: Point3,
    axis: Vector3,
    radius: Real,
}

/// Whether the cylinder `w` of `s` through `at` is a hole's wall: no material just inside it.
fn is_hole(s: &ExactSolid, at: Point3, w: Wall) -> bool {
    let foot = w.origin + w.axis * (at - w.origin).dot(&w.axis);
    let to_axis = (foot - at)
        .try_normalize(1e-12)
        .unwrap_or_else(Vector3::zeros);
    !exact::contains(s, at + to_axis * (w.radius * 1e-3).max(1e-4))
}

/// A through hole made again at radius `r1`, its axis moved by `shift` (square to it): its wall
/// deleted (healed), then a new cylinder cut — far cheaper than the kernel's offset or motion of a
/// cylinder (spec 5.5a §6). The new wall takes the old wall's name (Hole's rule: every piece of
/// one wall has one name). `None` when the hole is not a whole turn open at both ends, its pieces
/// carry different names (the kernel's own operation keeps each), or the result is not the volume
/// it must be.
fn rebore(s: &ExactSolid, f: usize, wall: Wall, shift: Vector3, r1: Real) -> Option<ExactSolid> {
    let Wall {
        origin,
        axis,
        radius: r0,
    } = wall;
    let faces = exact::same_surface(s, &[f]);
    let names = s.names();
    let name = names.get(f).cloned().flatten()?;
    if faces
        .iter()
        .any(|&g| names.get(g).cloned().flatten().as_deref() != Some(name.as_str()))
    {
        return None;
    }
    let areas = exact::face_areas(s, &faces).ok()?;
    let area: Real = areas.iter().map(|a| a.0).sum();
    if area <= 0.0 {
        return None;
    }
    let c = areas
        .iter()
        .fold(Vector3::zeros(), |acc, (a, q)| acc + q.coords * *a)
        / area;
    let c = Point3::from(c);
    let foot = origin + axis * (c - origin).dot(&axis);
    // A whole turn: the wall's centroid is on its axis.
    if (c - foot).norm() > r0 * 1e-3 {
        return None;
    }
    let len = area / (std::f64::consts::TAU * r0);
    let margin = (len * 0.1).max(1.0);
    let past = len / 2.0 + (r0 * 1e-2).max(1e-3);
    // Open at both ends: no material on the axis just past them.
    if exact::contains(s, foot + axis * past) || exact::contains(s, foot - axis * past) {
        return None;
    }
    let healed = exact::delete_faces(s, &faces, true).ok()?;
    let tool = exact::cylinder(
        foot + shift - axis * (len / 2.0 + margin),
        axis,
        r1,
        len + 2.0 * margin,
        &name,
    )
    .ok()?;
    let out = exact::boolean(&healed, &tool, ExactOp::Cut).ok()??;
    let tol = (s.size() * 1e-4).max(1e-4);
    let (v0, v1) = (s.volume_at(tol)?, out.volume_at(tol)?);
    let want = std::f64::consts::PI * (r1 * r1 - r0 * r0) * len;
    ((v0 - v1 - want).abs() <= want.abs() * 0.02 + v0 * 1e-6).then_some(out)
}

/// The solid named `name`.
fn solid(all: &[ExactSolid], name: &str) -> Result<usize, Fail> {
    all.iter()
        .position(|s| s.name.as_deref() == Some(name))
        .ok_or_else(|| User(format!("the body {name} no longer exists")))
}

fn apply(step: &DirectStep, all: &mut [ExactSolid]) -> Result<(), Fail> {
    match step {
        DirectStep::Offset { faces, distance } => {
            // Faces of one body move in one call (they meet each other's moved planes).
            let mut by_body: Vec<(usize, Vec<Point3>)> = Vec::new();
            for r in faces {
                let (b, f) = find(all, r)?;
                let q = point_on(&all[b], f, r)?;
                match by_body.iter_mut().find(|x| x.0 == b) {
                    Some(x) => x.1.push(q),
                    None => by_body.push((b, vec![q])),
                }
            }
            for (b, pts) in by_body {
                all[b] = exact::offset_faces(&all[b], &pts, *distance).map_err(kernel(step))?;
            }
        }
        DirectStep::Move {
            faces,
            direction,
            distance,
            blending,
        } => {
            let dir = v3(direction);
            for r in faces {
                let (b, f) = find(all, r)?;
                let at = point_on(&all[b], f, r)?;
                // Along a plane's normal: the kernel's offset, whose rounds follow by themselves.
                if let FaceShape::Plane { normal, .. } = exact::face_shape(&all[b], f) {
                    let c = normal.dot(&dir);
                    if (c.abs() - 1.0).abs() < 1e-9 {
                        all[b] = exact::offset_faces(&all[b], &[at], distance * c)
                            .map_err(kernel(step))?;
                        continue;
                    }
                }
                // A through hole moved sideways: cut again at its new place.
                if let FaceShape::Cylinder {
                    origin,
                    axis,
                    radius,
                } = exact::face_shape(&all[b], f)
                {
                    let w = Wall {
                        origin,
                        axis,
                        radius,
                    };
                    let t = dir * *distance;
                    let shift = t - axis * t.dot(&axis);
                    if shift.norm() > 1e-9
                        && is_hole(&all[b], at, w)
                        && let Some(done) = rebore(&all[b], f, w, shift, radius)
                    {
                        all[b] = done;
                        continue;
                    }
                }
                let m = Motion {
                    translate: dir * *distance,
                    origin: at,
                    axis: Vector3::z(),
                    angle: 0.0,
                };
                transform(all, r, m, *blending, step)?;
            }
        }
        DirectStep::Rotate {
            faces,
            origin,
            axis,
            angle,
            blending,
        } => {
            let m = Motion {
                translate: Vector3::zeros(),
                origin: p3(origin),
                axis: v3(axis),
                angle: *angle,
            };
            for r in faces {
                transform(all, r, m, *blending, step)?;
            }
        }
        DirectStep::Radius { faces, radius } => {
            for r in faces {
                resize(all, r, *radius, step)?;
            }
        }
        DirectStep::Delete { faces } => {
            let mut by_body: Vec<(usize, Vec<usize>)> = Vec::new();
            for r in faces {
                let (b, f) = find(all, r)?;
                match by_body.iter_mut().find(|x| x.0 == b) {
                    Some(x) => x.1.push(f),
                    None => by_body.push((b, vec![f])),
                }
            }
            for (b, fs) in by_body {
                all[b] = exact::delete_faces(&all[b], &fs, true)
                    .map_err(|e| User(format!("Delete: {}", e.replace("Delete Face: ", ""))))?;
            }
        }
        DirectStep::MoveSolids {
            solids,
            direction,
            distance,
        } => {
            let t = nalgebra::Matrix4::new_translation(&(v3(direction) * *distance));
            for n in solids {
                let i = solid(all, n)?;
                all[i] = exact::moved(&all[i], &t).map_err(kernel(step))?;
            }
        }
        DirectStep::Scale {
            solids,
            center,
            factor,
            axes,
        } => {
            let c = v3(center);
            let k = axes.map_or(Vector3::repeat(*factor), |a| v3(&a));
            let m = nalgebra::Matrix4::new_translation(&c)
                * nalgebra::Matrix4::new_nonuniform_scaling(&k)
                * nalgebra::Matrix4::new_translation(&-c);
            for n in solids {
                let i = solid(all, n)?;
                all[i] = if axes.is_some() {
                    exact::affine(&all[i], &m)
                } else {
                    exact::similar(&all[i], &m)
                }
                .map_err(kernel(step))?;
            }
        }
    }
    Ok(())
}

/// Direct Edit built on the solids `cur` (the surface bodies `sheets` pass through untouched).
pub(super) fn build(
    op: &DirectEditOp,
    cur: &[ExactSolid],
    sheets: &[ExactSolid],
) -> Result<Vec<ExactSolid>, Fail> {
    op.validate().map_err(User)?;
    let mut all = cur.to_vec();
    for step in &op.steps {
        apply(step, &mut all)?;
    }
    all.extend(sheets.iter().cloned());
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face() -> FaceRef {
        FaceRef {
            face: "Box1:Top".into(),
            hint: [0.0; 3],
        }
    }

    #[test]
    fn steps_validate_and_round_trip() {
        let op = DirectEditOp::of(DirectStep::Move {
            faces: vec![face()],
            direction: [0.0, 0.0, 1.0],
            distance: 5.0,
            blending: true,
        });
        assert!(op.validate().is_ok());
        let text = serde_json::to_string(&op).unwrap();
        assert!(!text.contains("blending"), "{text}");
        let back: DirectEditOp = serde_json::from_str(&text).unwrap();
        assert_eq!(back, op);
        let bad = DirectEditOp::of(DirectStep::Radius {
            faces: vec![face()],
            radius: 0.0,
        });
        assert!(bad.validate().is_err());
        let none = DirectEditOp::of(DirectStep::Delete { faces: Vec::new() });
        assert!(none.validate().is_err());
        let mut p = op.clone();
        p.set("distance", 7.0);
        assert_eq!(p.value("distance"), Some(7.0));
    }
}
