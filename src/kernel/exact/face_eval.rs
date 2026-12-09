//! The exact surfaces of named faces, for points found on their display triangles (within the
//! display tolerance, ~0.01 mm) that must lie on the faces themselves: the 3D sketch's Project to
//! Surface and Intersection Curve (`part::sketch3d_curves`). Every surface the kernel evaluates
//! is served (planes, cylinders, cones, spheres, tori, splines, revolutions): the foot of a point
//! is found by Newton's method from the parameters of a point near it. Only our own types cross
//! this boundary.

use std::cell::{Cell, RefCell};

use super::compat::sg;
use super::{ExactSolid, p3, v3, w3};
use crate::diagnostics::crash::guard;
use crate::kernel::{Point3, Real, Vector3};
use sg::tess::uv::Starts;
use solidcraft_kernel_services::brep::eval::SurfaceEval;

/// Where a point lay: the point, the reach it was searched within, and its parameters on each
/// face (by index) it lies on.
type Located = (Point3, Real, Vec<(usize, [Real; 2])>);

/// One face's surface, its search grid and the parameters it answered last.
struct One {
    eval: SurfaceEval,
    starts: Starts,
    last: Cell<Option<[Real; 2]>>,
}

/// The exact surfaces of some faces (every piece of their names).
#[derive(Default)]
pub struct FaceSurfaces {
    faces: Vec<One>,
    /// The faces the last `near` lay on, with its parameters on each (a Newton search along a
    /// ray asks again and again from the same point).
    located: RefCell<Option<Located>>,
}

impl std::fmt::Debug for FaceSurfaces {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FaceSurfaces")
            .field("faces", &self.faces.len())
            .finish()
    }
}

/// The surfaces of the faces of `solids` named any of `names` (faces the kernel cannot evaluate,
/// and mesh bodies, are left out).
pub fn face_surfaces_named(solids: &[ExactSolid], names: &[String]) -> FaceSurfaces {
    let mut faces = Vec::new();
    for s in solids {
        let got = guard(|| {
            if s.body.is_mesh() {
                return Vec::new();
            }
            let rec = s.body.record();
            let mut out = Vec::new();
            for (i, n) in s.face_names.iter().enumerate() {
                if !n.as_ref().is_some_and(|n| names.contains(n)) {
                    continue;
                }
                if let Some(e) = rec
                    .faces
                    .get(i)
                    .and_then(|f| SurfaceEval::new(f.parameters()).ok())
                {
                    out.push(e);
                }
            }
            out
        });
        faces.extend(got.unwrap_or_default().into_iter().map(|eval| One {
            eval,
            starts: Starts::default(),
            last: Cell::new(None),
        }));
    }
    FaceSurfaces {
        faces,
        located: RefCell::default(),
    }
}

impl One {
    /// The parameters of `p`, a point within `reach` of the surface, and its distance.
    fn locate(&self, p: Point3, reach: Real) -> Option<([Real; 2], Real)> {
        let uv = self
            .eval
            .project_with(&self.starts, v3(&p), self.last.get(), reach)?;
        let q = p3(self.eval.point(uv)?);
        let d = (q - p).norm();
        (d <= reach).then_some((uv, d))
    }

    /// The point of the surface nearest `p`, by Newton's method from `uv` (the local minimum of
    /// the distance there): its parameters.
    fn foot_from(&self, p: Point3, mut uv: [Real; 2]) -> Option<[Real; 2]> {
        let dom = self.eval.domain();
        let clamp = |uv: &mut [Real; 2]| {
            for (k, x) in uv.iter_mut().enumerate() {
                if dom.period[k].is_none()
                    && let Some((lo, hi)) = dom.range[k]
                {
                    *x = x.clamp(lo, hi);
                }
            }
        };
        for _ in 0..40 {
            let (s, su, sv) = self.eval.derivs(uv[0], uv[1])?;
            let (s, su, sv) = (p3(s), w3(su), w3(sv));
            let r = s - p;
            let g = [r.dot(&su), r.dot(&sv)];
            let (suu, suv, svv) = match self.eval.second(uv[0], uv[1]) {
                Some((a, b, c)) => (w3(a), w3(b), w3(c)),
                None => self.second_by_steps(uv)?,
            };
            let gauss = [su.dot(&su), su.dot(&sv), sv.dot(&sv)];
            let mut h = [
                gauss[0] + r.dot(&suu),
                gauss[1] + r.dot(&suv),
                gauss[2] + r.dot(&svv),
            ];
            // Far off a strongly curved surface the full Hessian may not be positive: then the
            // Gauss-Newton step (always downhill).
            if h[0] <= 0.0 || h[0] * h[2] - h[1] * h[1] <= 0.0 {
                h = gauss;
            }
            let det = h[0] * h[2] - h[1] * h[1];
            if det.is_nan() || det.abs() <= 1e-300 {
                return None;
            }
            let du = -(h[2] * g[0] - h[1] * g[1]) / det;
            let dv = -(h[0] * g[1] - h[1] * g[0]) / det;
            // Never uphill: where the curvature jumps (a C1 knot of a revolved spline) the full
            // Newton step jumped back and forth across the knot and never settled.
            let here = r.norm_squared();
            let mut step = 1.0;
            let mut next = uv;
            for _ in 0..30 {
                next = [uv[0] + step * du, uv[1] + step * dv];
                clamp(&mut next);
                let there = self
                    .eval
                    .point(next)
                    .map_or(Real::INFINITY, |q| (p3(q) - p).norm_squared());
                if there <= here * (1.0 + 1e-12) + 1e-30 {
                    break;
                }
                step *= 0.5;
            }
            let moved = (su * (next[0] - uv[0]) + sv * (next[1] - uv[1])).norm();
            uv = next;
            if moved < 1e-13 * (1.0 + s.coords.norm()) {
                break;
            }
        }
        (uv[0].is_finite() && uv[1].is_finite()).then_some(uv)
    }

    /// Second derivatives from the first ones a small step away (revolutions give none).
    fn second_by_steps(&self, uv: [Real; 2]) -> Option<(Vector3, Vector3, Vector3)> {
        let h = 1e-6;
        let (_, su0, sv0) = self.eval.derivs(uv[0], uv[1])?;
        let (_, su1, _) = self.eval.derivs(uv[0] + h, uv[1])?;
        let (_, su2, sv2) = self.eval.derivs(uv[0], uv[1] + h)?;
        Some((
            (w3(su1) - w3(su0)) / h,
            (w3(su2) - w3(su0)) / h,
            (w3(sv2) - w3(sv0)) / h,
        ))
    }
}

impl FaceSurfaces {
    /// Whether no face was found.
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// How many surfaces it holds.
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// The point nearest `p` on the surface of the face `near` lies on (within `reach`; of
    /// several, the nearest to it), searched from `near`'s place on it, and the surface's unit
    /// normal there (its own sense). `None` when `near` lies on none of them.
    pub fn foot(&self, p: Point3, near: Point3, reach: Real) -> Option<(Point3, Vector3)> {
        guard(|| {
            // Every face `near` lies on (by the display triangles it may be a neighbour's: a
            // revolved spline's faces meet at its knots), the foot on the one nearest `p`: a foot
            // held at a face's parameter range is no foot of the surface.
            let cached = self
                .located
                .borrow()
                .as_ref()
                .filter(|(at, r, _)| *at == near && *r == reach)
                .map(|(_, _, l)| l.clone());
            let on = match cached {
                Some(l) => l,
                None => {
                    let l: Vec<(usize, [Real; 2])> = self
                        .faces
                        .iter()
                        .enumerate()
                        .filter_map(|(k, f)| f.locate(near, reach).map(|(uv, _)| (k, uv)))
                        .collect();
                    *self.located.borrow_mut() = Some((near, reach, l.clone()));
                    l
                }
            };
            let (one, uv, _) = on
                .into_iter()
                .filter_map(|(k, uv)| Some((self.faces.get(k)?, uv)))
                .filter_map(|(f, uv)| {
                    let uv = f.foot_from(p, uv)?;
                    let q = p3(f.eval.point(uv)?);
                    Some((f, uv, (q - p).norm()))
                })
                .min_by(|a, b| a.2.total_cmp(&b.2))?;
            let (s, su, sv) = one.eval.derivs(uv[0], uv[1])?;
            let n = w3(su).cross(&w3(sv)).try_normalize(1e-300)?;
            one.last.set(Some(uv));
            Some((p3(s), n))
        })
        .ok()
        .flatten()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_foot_on_a_box_face_is_exact() {
        let b = super::super::box_named(Point3::origin(), Point3::new(40.0, 30.0, 20.0), "Box1")
            .unwrap();
        let fs = face_surfaces_named(std::slice::from_ref(&b), &["Box1:Top".to_owned()]);
        assert_eq!(fs.len(), 1);
        let near = Point3::new(10.0, 10.0, 19.995);
        let (q, n) = fs.foot(Point3::new(12.0, 7.0, 50.0), near, 0.05).unwrap();
        assert!((q - Point3::new(12.0, 7.0, 20.0)).norm() < 1e-9, "{q:?}");
        assert!((n.z.abs() - 1.0).abs() < 1e-12);
        // A point on no face of the list.
        assert!(fs.foot(near, Point3::new(10.0, 10.0, 0.0), 0.05).is_none());
    }
}
