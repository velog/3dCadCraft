//! Direct editing probe (spec 5.5, "Direct editing: kernel probe"): the kernel's local
//! operations on a finished body, with no history behind it.
//!
//! - [`offset_faces`]: SMLib's offset of faces (`SmBrep::LocalOperation` in solidcore's port):
//!   the faces move along their outward normals, the faces round them extend or trim to meet
//!   them, tangent rounds on them follow.
//! - [`transform_face`]: one face's surface turned about an axis and moved, the neighbours
//!   retrimmed (the same local operation with a rigid motion).
//! - [`face_at`]: the face index under a point, to give [`super::delete_faces`] its faces.
//!
//! Every face left keeps its name through the kernel's history.

#[allow(unused_imports)]
use super::compat::prelude::*;
use super::{ExactSolid, guarded, names_from, sk, v3};
use crate::kernel::{Point3, Real, Vector3};

fn named(s: &ExactSolid, body: sk::Body) -> ExactSolid {
    let face_names = names_from(&body, &[s], &|_| None);
    ExactSolid {
        prism: None,
        name: s.name.clone(),
        body,
        face_names,
        profiles: Vec::new(),
        sheet: s.sheet,
    }
}

/// The faces of `s` nearest `at` moved `distance` along their outward normals (negative: into
/// the body); the faces round them extend or trim to meet them.
pub fn offset_faces(s: &ExactSolid, at: &[Point3], distance: Real) -> Result<ExactSolid, String> {
    let pts: Vec<_> = at.iter().map(v3).collect();
    let body = guarded("offset faces", || sk::offset_faces(&s.body, &pts, distance))?;
    Ok(named(s, body))
}

/// The face of `s` at `at` turned by `angle` (radians) about `axis` through `origin`, then moved
/// by `translate`; the faces round it extend or trim to meet it.
pub fn transform_face(
    s: &ExactSolid,
    at: Point3,
    translate: Vector3,
    origin: Point3,
    axis: Vector3,
    angle: Real,
) -> Result<ExactSolid, String> {
    let t = v3(&Point3::from(translate));
    let a = v3(&Point3::from(axis));
    let body = guarded("transform face", || {
        sk::transform_face(&s.body, v3(&at), t, v3(&origin), a, angle)
    })?;
    Ok(named(s, body))
}

/// The index of the face of `s` at `at` (within the kernel's pick reach).
pub fn face_at(s: &ExactSolid, at: Point3) -> Option<usize> {
    guarded("face at", || s.body.face_at_point(v3(&at)))
        .ok()
        .flatten()
}
