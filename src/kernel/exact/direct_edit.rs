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

/// The analytic surface of a face, as far as direct editing needs it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum FaceShape {
    /// A plane: a point on it and its outward normal.
    Plane {
        /// A point on the plane.
        point: Point3,
        /// The outward unit normal.
        normal: Vector3,
    },
    /// A cylinder: a point on its axis, the axis (unit) and the radius.
    Cylinder {
        /// A point on the axis.
        origin: Point3,
        /// The axis direction (unit).
        axis: Vector3,
        /// The radius (mm).
        radius: Real,
    },
    /// A torus (a round along an arc): the ring's centre and axis, the tube's radius.
    Torus {
        /// The ring's centre.
        center: Point3,
        /// The ring's axis (unit).
        axis: Vector3,
        /// The tube's radius (mm).
        minor: Real,
    },
    /// Any other surface.
    Other,
}

/// The surface of face `face` of `s`.
pub fn face_shape(s: &ExactSolid, face: usize) -> FaceShape {
    let p = |v: super::sg::Vec3| Point3::new(v.x, v.y, v.z);
    let w = |v: super::sg::Vec3| Vector3::new(v.x, v.y, v.z);
    match guarded("face surface", || Ok(sk::face_surface(&s.body, face))) {
        Ok(Some(sk::FaceSurface::Plane { normal, point })) => FaceShape::Plane {
            point: p(point),
            normal: w(normal.vec()),
        },
        Ok(Some(sk::FaceSurface::Cylinder {
            origin,
            axis,
            radius,
        })) => FaceShape::Cylinder {
            origin: p(origin),
            axis: w(axis.vec()),
            radius,
        },
        Ok(Some(sk::FaceSurface::Torus {
            center,
            axis,
            minor,
            ..
        })) => FaceShape::Torus {
            center: p(center),
            axis: w(axis.vec()),
            minor,
        },
        _ => FaceShape::Other,
    }
}

/// `faces` with every other face of `s` on the same surface (the halves of a hole's wall).
pub fn same_surface(s: &ExactSolid, faces: &[usize]) -> Vec<usize> {
    let mut v = guarded("same surface", || Ok(sk::with_same_surface(&s.body, faces)))
        .unwrap_or_else(|_| faces.to_vec());
    v.extend_from_slice(faces);
    v.sort_unstable();
    v.dedup();
    v
}

/// Area and centroid of each face of `faces`.
pub fn face_areas(s: &ExactSolid, faces: &[usize]) -> Result<Vec<(Real, Point3)>, String> {
    let tol = (s.body.size() * 1e-4).max(1e-5);
    let all = guarded("faces", || s.body.faces(tol))?;
    Ok(faces
        .iter()
        .filter_map(|&f| all.iter().find(|i| i.index == f))
        .map(|i| {
            (
                i.area,
                Point3::new(i.centroid.x, i.centroid.y, i.centroid.z),
            )
        })
        .collect())
}

/// A solid cylinder from `base` along unit `axis`, `height` long; every face named `name`.
pub fn cylinder(
    base: Point3,
    axis: Vector3,
    radius: Real,
    height: Real,
    name: &str,
) -> Result<ExactSolid, String> {
    let body = guarded("cylinder", || {
        sk::cylinder(v3(&base), v3(&Point3::from(axis)), radius, height)
    })?;
    let face_names = vec![Some(name.to_owned()); body.face_count()];
    Ok(ExactSolid {
        prism: None,
        name: None,
        body,
        face_names,
        profiles: Vec::new(),
        sheet: false,
    })
}
