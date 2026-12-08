//! Project to Surface and Intersection Curve on the exact surfaces: the
//! sketch's spline through the points keeps within the tolerance of the
//! surface (measured against the surface in closed form, or the revolved
//! profile, never through the code under test).

use super::*;
use crate::kernel::Real;
use crate::part::placement::OriginPlane;
use crate::part::placement::PlaneRef;
use crate::part::work::{WorkDef, WorkFeature, WorkPlaneDef};
use crate::part::{
    AxisRef, PartDocument, ProfileRef, RevolveFeature, SketchOptions, SketchPlacement,
};
use crate::sketch::{Point2, Vector2};

fn opts() -> SketchOptions {
    SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    }
}

/// A part revolved about Y from the profile `draw` makes on XY.
fn revolved(draw: impl FnOnce(&mut crate::sketch::Sketch)) -> PartDocument {
    let mut part = PartDocument::default();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    draw(&mut part.sketches[i].sketch);
    let r = part.sketches[i].sketch.regions();
    assert_eq!(r.len(), 1, "one profile");
    let pr = ProfileRef::of(&r[0], r[0].interior_point());
    part.add_revolve(i, RevolveFeature::new(vec![pr], AxisRef::Origin(1)))
        .unwrap();
    assert!(part.exact, "built by the exact kernel");
    part
}

/// A closed polyline of sketch points (lines between them).
fn polygon(sk: &mut crate::sketch::Sketch, pts: &[(Real, Real)]) -> Vec<crate::sketch::PointId> {
    let ids: Vec<_> = pts
        .iter()
        .map(|p| sk.add_fixed_point(Point2::new(p.0, p.1)))
        .collect();
    for k in 0..ids.len() {
        sk.add_line_between(ids[k], ids[(k + 1) % ids.len()])
            .unwrap();
    }
    ids
}

/// A sketch on the plane z = 40 with a circle and a slanted line.
fn source(
    part: &mut PartDocument,
    circle: ((Real, Real), Real),
    line: [(Real, Real); 2],
) -> String {
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 40.0,
        })))
        .unwrap();
    let placement = SketchPlacement {
        plane: PlaneRef::Work(wp),
        ..Default::default()
    };
    let i = part.create_sketch(placement, &opts()).unwrap();
    let sk = &mut part.sketches[i].sketch;
    let c = sk.add_fixed_point(Point2::new(circle.0.0, circle.0.1));
    sk.add_circle_at(c, circle.1).unwrap();
    sk.add_line(
        Point2::new(line[0].0, line[0].1),
        Point2::new(line[1].0, line[1].1),
    );
    part.sketches[i].id.clone()
}

/// The faces of the part all of whose display points lie on the surface
/// `dist` measures.
fn faces_on(part: &PartDocument, dist: &dyn Fn(Point3) -> Real) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for (_, f) in part.body.faces() {
        let (Some(n), Some(m)) = (&f.name, &f.mesh) else {
            continue;
        };
        if m.positions.iter().all(|p| dist(*p).abs() < 0.02) && !out.contains(n) {
            out.push(n.clone());
        }
    }
    assert!(!out.is_empty(), "a face on the surface");
    out
}

/// Before (display triangles, the old way) and after: the largest distance
/// of the splines from the surface, and the tolerance.
fn measure(
    part: &PartDocument,
    def: &CurveDef,
    dist: &dyn Fn(Point3) -> Real,
) -> (Real, Real, Real, usize) {
    let vars = |_: &str| None;
    let inp = Inputs {
        body: &part.body,
        works: &part.work,
        sketches: &part.sketches,
        vars: &vars,
        exact: &part.exact_bodies.0,
    };
    let (_, size) = inp.frame();
    let off = |x: Point3, _: Point3| dist(x).abs();
    let worst = |ps: &[Vec<Point3>]| {
        ps.iter()
            .map(|p| curves::spline_off(p, 64, &off))
            .fold(0.0, Real::max)
    };
    let old = curve_points(compute(def, &inp, 24).unwrap(), 24, size);
    let t = std::time::Instant::now();
    let new = pieces(def, &inp, 24).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1e3;
    assert!(!new.is_empty());
    let points: usize = new.iter().map(Vec::len).sum();
    let (b, a) = (worst(&old), worst(&new));
    let at_points = new
        .iter()
        .flatten()
        .map(|p| dist(*p).abs())
        .fold(0.0, Real::max);
    // The points themselves lie on the surface (the revolved spline's own oracle is a dense
    // polyline of its profile, ~3e-8 off).
    assert!(
        at_points < 1e-6,
        "points {at_points:.2e} mm off the surface"
    );
    let tol = curves::Refine::for_size(size).tol;
    eprintln!(
        "{}: before {b:.2e} mm, after {a:.2e} mm (tol {tol:.0e}), {} pieces, {points} points, {ms:.0} ms",
        def.label(),
        new.len()
    );
    (b, a, tol, points)
}

fn project(part: &PartDocument, faces: Vec<String>, sketch: String) -> CurveDef {
    let _ = part;
    CurveDef::Project {
        faces,
        sketches: vec![sketch],
        how: ProjectHow::Along([0.0, 0.0, 1.0]),
    }
}

/// Radius about the Y axis.
fn rho(p: Point3) -> Real {
    (p.x * p.x + p.z * p.z).sqrt()
}

#[test]
fn projection_onto_a_cylinder_is_exact() {
    let mut part = revolved(|sk| {
        polygon(sk, &[(0.0, 0.0), (10.0, 0.0), (10.0, 40.0), (0.0, 40.0)]);
    });
    let dist = |p: Point3| rho(p) - 10.0;
    let faces = faces_on(&part, &dist);
    let s = source(&mut part, ((0.0, 20.0), 6.0), [(-8.0, 5.0), (7.0, 35.0)]);
    let def = project(&part, faces, s);
    let (before, after, tol, _) = measure(&part, &def, &dist);
    assert!(after <= tol, "{after} > {tol}");
    assert!(before > after);
}

#[test]
fn projection_onto_a_sphere_is_exact() {
    let mut part = revolved(|sk| {
        let a = sk.add_fixed_point(Point2::new(0.0, -10.0));
        let b = sk.add_fixed_point(Point2::new(0.0, 10.0));
        let c = sk.add_fixed_point(Point2::new(0.0, 0.0));
        sk.add_arc(c, a, b).unwrap();
        sk.add_line_between(b, a).unwrap();
    });
    let dist = |p: Point3| (p - Point3::origin()).norm() - 10.0;
    let faces = faces_on(&part, &dist);
    let s = source(&mut part, ((2.0, 1.0), 5.0), [(-7.0, -3.0), (6.0, 4.0)]);
    let def = project(&part, faces, s);
    let (_, after, tol, _) = measure(&part, &def, &dist);
    assert!(after <= tol, "{after} > {tol}");
}

#[test]
fn projection_onto_a_cone_is_exact() {
    let mut part = revolved(|sk| {
        polygon(sk, &[(0.0, 0.0), (10.0, 0.0), (4.0, 30.0), (0.0, 30.0)]);
    });
    // Distance in the meridian plane to the line from (10, 0) to (4, 30).
    let dist = |p: Point3| {
        let (r, y) = (rho(p), p.y);
        let (dx, dy): (Real, Real) = (-6.0, 30.0);
        let l: Real = (dx * dx + dy * dy).sqrt();
        ((r - 10.0) * dy - y * dx) / l
    };
    let faces = faces_on(&part, &dist);
    let s = source(&mut part, ((0.0, 15.0), 4.0), [(-3.0, 3.0), (3.0, 27.0)]);
    let def = project(&part, faces, s);
    let (_, after, tol, _) = measure(&part, &def, &dist);
    assert!(after <= tol, "{after} > {tol}");
}

#[test]
fn projection_onto_a_revolved_spline_is_exact() {
    let mut profile: Option<crate::sketch::ProfileCurve> = None;
    let mut part = revolved(|sk| {
        let p = |sk: &mut crate::sketch::Sketch, x: Real, y: Real| {
            sk.add_fixed_point(Point2::new(x, y))
        };
        let (a, b) = (p(sk, 0.0, 0.0), p(sk, 10.0, 0.0));
        let (c, d) = (p(sk, 11.0, 36.0), p(sk, 0.0, 36.0));
        let (m1, m2) = (p(sk, 13.0, 12.0), p(sk, 9.0, 24.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(c, d).unwrap();
        sk.add_line_between(d, a).unwrap();
        let sp = sk.add_interp_spline(vec![b, m1, m2, c]).unwrap();
        profile = sk.curve_of(sp);
    });
    let profile = profile.unwrap();
    // The profile densely, y rising (bisection on y, then the pieces near).
    let n = 20000;
    let pts: Vec<Point2> = (0..=n)
        .map(|k| profile.point(k as Real / n as Real))
        .collect();
    assert!(pts.windows(2).all(|w| w[1].y > w[0].y), "y rises along it");
    let dist = |p: Point3| {
        let q = Point2::new(rho(p), p.y);
        let k = pts.partition_point(|a| a.y < q.y).min(n);
        let lo = k.saturating_sub(400);
        let hi = (k + 400).min(n);
        (lo..hi)
            .map(|i| {
                let (a, b) = (pts[i], pts[i + 1]);
                let ab = b - a;
                let t = ((q - a).dot(&ab) / ab.norm_squared()).clamp(0.0, 1.0);
                (a + ab * t - q).norm()
            })
            .fold(Real::INFINITY, Real::min)
    };
    let faces = faces_on(&part, &dist);
    let s = source(&mut part, ((0.0, 18.0), 7.0), [(-8.0, 4.0), (8.0, 32.0)]);
    let def = project(&part, faces, s);
    let (before, after, tol, _) = measure(&part, &def, &dist);
    assert!(after <= tol, "{after} > {tol}");
    assert!(before > after);
}

#[test]
fn intersection_of_a_cylinder_and_a_slanted_plane_is_exact() {
    let mut part = revolved(|sk| {
        polygon(sk, &[(0.0, 0.0), (10.0, 0.0), (10.0, 40.0), (0.0, 40.0)]);
    });
    let n = Vector3::new(0.0, 1.0, 0.6).normalize();
    let o = Point3::new(0.0, 20.0, 0.0);
    let faces = faces_on(&part, &|p: Point3| rho(p) - 10.0);
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Fixed {
            origin: [o.x, o.y, o.z],
            normal: [n.x, n.y, n.z],
            x_axis: [1.0, 0.0, 0.0],
        })))
        .unwrap();
    let def = CurveDef::Intersection {
        a: SurfaceInput::Faces(faces),
        b: SurfaceInput::Plane(PlaneRef::Work(wp)),
    };
    let dist = |p: Point3| (rho(p) - 10.0).abs().max((p - o).dot(&n).abs());
    let (before, after, tol, _) = measure(&part, &def, &dist);
    assert!(after <= tol, "{after} > {tol}");
    assert!(before > after);
}

// ---- Silhouette Curve on the exact surfaces ---------------------------------

/// The silhouette of `part` along `d`: before (display triangles) and after,
/// the largest distance of the splines from the true silhouette (`oracle`:
/// the distance of a point from it and the surface's unit normal nearest the
/// point), the largest |n·d| at the curves' points, and the tolerance.
fn silhouette_measure(
    part: &PartDocument,
    d: Vector3,
    oracle: &dyn Fn(Point3) -> (Real, Vector3),
) -> (Real, Real, Real, Real) {
    let vars = |_: &str| None;
    let inp = Inputs {
        body: &part.body,
        works: &part.work,
        sketches: &part.sketches,
        vars: &vars,
        exact: &part.exact_bodies.0,
    };
    let (_, size) = inp.frame();
    let def = CurveDef::Silhouette {
        dir: [d.x, d.y, d.z],
    };
    let off = |x: Point3, _: Point3| oracle(x).0;
    let worst = |ps: &[Vec<Point3>]| {
        ps.iter()
            .map(|p| curves::spline_off(p, 64, &off))
            .fold(0.0, Real::max)
    };
    let old = curve_points(compute(&def, &inp, 24).unwrap(), 24, size);
    let t = std::time::Instant::now();
    let new = pieces(&def, &inp, 24).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1e3;
    assert!(!new.is_empty(), "a silhouette");
    let points: usize = new.iter().map(Vec::len).sum();
    let (b, a) = (worst(&old), worst(&new));
    let du = d.normalize();
    // n·d along the splines (the normal of the surface nearest each sample).
    let mut nd: Real = 0.0;
    for p in &new {
        let spans = crate::part::sketch3d::interpolation_spans(p);
        for sp in &spans {
            for k in 0..=16 {
                let x = curves::bezier_at(sp, k as Real / 16.0);
                nd = nd.max(oracle(x).1.dot(&du).abs());
            }
        }
    }
    let (at_points, far) =
        new.iter()
            .flatten()
            .map(|p| (oracle(*p).0, *p))
            .fold(
                (0.0, Point3::origin()),
                |a, b| if b.0 > a.0 { b } else { a },
            );
    assert!(
        at_points < 1e-6,
        "points {at_points:.2e} mm off the silhouette ({far:?})"
    );
    let tol = curves::Refine::for_size(size).tol;
    eprintln!(
        "Silhouette along {d:?}: before {b:.2e} mm, after {a:.2e} mm (tol {tol:.0e}), |n.d| <= {nd:.1e}, {} pieces, {points} points, {ms:.0} ms",
        new.len()
    );
    (b, a, nd, tol)
}

/// Radius about the Z axis.
fn rho_z(p: Point3) -> Real {
    p.x.hypot(p.y)
}

/// A view 10° off the X axis (off the display mesh's angle grid), square to
/// the part's axis (Y, or Z when `z`).
fn view_10(z: bool) -> Vector3 {
    let (s, c) = 10f64.to_radians().sin_cos();
    if z {
        Vector3::new(c, s, 0.0)
    } else {
        Vector3::new(c, 0.0, s)
    }
}

/// `p` in the plane square to the axis (Y, or Z when `z`): its coordinate
/// across the view direction `d` and along it; a silhouette of a body of
/// revolution about the axis has 0 along it.
fn across_along(p: Point3, d: Vector3, z: bool) -> (Real, Real) {
    let (q, dd) = if z {
        (Vector2::new(p.x, p.y), Vector2::new(d.x, d.y))
    } else {
        (Vector2::new(p.x, p.z), Vector2::new(d.x, d.z))
    };
    let dd = dd.normalize();
    (q.dot(&Vector2::new(-dd.y, dd.x)), q.dot(&dd))
}

/// The unit radial direction of `p` about the Y axis.
fn radial_y(p: Point3) -> Vector3 {
    Vector3::new(p.x, 0.0, p.z) / rho(p).max(1e-300)
}

#[test]
fn silhouette_of_a_cylinder_seen_from_the_side_is_two_exact_lines() {
    let part = revolved(|sk| {
        polygon(sk, &[(0.0, 0.0), (10.0, 0.0), (10.0, 40.0), (0.0, 40.0)]);
    });
    // Along X and slanted along the axis: the silhouette is x = 0, z = ±10.
    // Off the mesh's grid, square to the axis and slanted along it: the
    // generators where the radial direction is square to the view.
    let v = view_10(false);
    for d in [v, v + Vector3::y() * 0.4, Vector3::x()] {
        let oracle = |p: Point3| {
            let (a, b) = across_along(p, d, false);
            (b.hypot(a.abs() - 10.0), radial_y(p))
        };
        let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
        assert!(after <= tol, "{after} > {tol}");
        assert!(nd < 1e-9, "n.d {nd}");
        assert!(after <= before.max(tol), "{after} > {before}");
    }
    // Two straight pieces of two points each.
    let vars = |_: &str| None;
    let inp = Inputs {
        body: &part.body,
        works: &part.work,
        sketches: &part.sketches,
        vars: &vars,
        exact: &part.exact_bodies.0,
    };
    let got = pieces(
        &CurveDef::Silhouette {
            dir: [v.x, v.y, v.z],
        },
        &inp,
        24,
    )
    .unwrap();
    assert_eq!(got.len(), 2, "{got:?}");
    assert!(got.iter().all(|l| l.len() == 2), "lines: {got:?}");
}

#[test]
fn silhouette_of_a_cone_is_exact() {
    let part = revolved(|sk| {
        polygon(sk, &[(0.0, 0.0), (10.0, 0.0), (4.0, 30.0), (0.0, 30.0)]);
    });
    // The generators in the plane x = 0; the normal leans by the half angle.
    let (dx, dy): (Real, Real) = (-6.0, 30.0);
    let l = dx.hypot(dy);
    let d = view_10(false);
    let oracle = |p: Point3| {
        let (a, b) = across_along(p, d, false);
        let meridian = ((a.abs() - 10.0) * dy - p.y * dx) / l;
        let u = radial_y(p);
        let n = u * (dy / l) + Vector3::y() * (-dx / l);
        (b.hypot(meridian), n)
    };
    let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
    assert!(after <= tol, "{after} > {tol}");
    assert!(nd < 1e-9, "n.d {nd}");
    assert!(before > after);
}

#[test]
fn silhouette_of_a_sphere_is_its_great_circle() {
    let part = revolved(|sk| {
        let a = sk.add_fixed_point(Point2::new(0.0, -10.0));
        let b = sk.add_fixed_point(Point2::new(0.0, 10.0));
        let c = sk.add_fixed_point(Point2::new(0.0, 0.0));
        sk.add_arc(c, a, b).unwrap();
        sk.add_line_between(b, a).unwrap();
    });
    let d = Vector3::new(1.0, 1.0, 1.0).normalize();
    let oracle = |p: Point3| {
        let r = (p - Point3::origin()).norm();
        ((r - 10.0).hypot(p.coords.dot(&d)), p.coords / r)
    };
    let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
    assert!(after <= tol, "{after} > {tol}");
    assert!(nd < 2e-6, "n.d {nd}");
    assert!(before > after);
}

#[test]
fn silhouette_of_a_torus_is_exact() {
    let part = revolved(|sk| {
        sk.add_circle(Point2::new(20.0, 0.0), 5.0).unwrap();
    });
    let d = Vector3::new(1.0, 0.8, 0.3).normalize();
    // The true silhouette densely: at each turn θ about Y, the two tube
    // angles φ where n = cos φ·u + sin φ·Y is square to d.
    let n = 20000;
    let branch = |k: usize| -> Vec<Point3> {
        (0..=n)
            .map(|i| {
                let th = std::f64::consts::TAU * i as Real / n as Real;
                let u = Vector3::new(th.cos(), 0.0, th.sin());
                let phi = (-u.dot(&d)).atan2(d.y) + k as Real * std::f64::consts::PI;
                let nn = u * phi.cos() + Vector3::y() * phi.sin();
                Point3::origin() + u * 20.0 + nn * 5.0
            })
            .collect()
    };
    let branches = [branch(0), branch(1)];
    let oracle = |p: Point3| {
        let th = p.z.atan2(p.x).rem_euclid(std::f64::consts::TAU);
        let k = ((th / std::f64::consts::TAU) * n as Real) as usize;
        let mut best = Real::INFINITY;
        for b in &branches {
            for j in k.saturating_sub(300)..(k + 300).min(n) {
                let (a, c) = (b[j], b[j + 1]);
                let ac = c - a;
                let t = ((p - a).dot(&ac) / ac.norm_squared()).clamp(0.0, 1.0);
                best = best.min((a + ac * t - p).norm());
            }
        }
        let ring = Point3::origin() + radial_y(p) * 20.0;
        (best, (p - ring).normalize())
    };
    let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
    assert!(after <= tol, "{after} > {tol}");
    // Between its points the spline keeps within tol of the outline, so n·d
    // there is at most about tol over the tube's radius.
    assert!(nd < tol / 5.0, "n.d {nd}");
    assert!(before > after);
}

#[test]
fn silhouette_of_a_revolved_spline_is_its_profile() {
    let mut profile: Option<crate::sketch::ProfileCurve> = None;
    let part = revolved(|sk| {
        let p = |sk: &mut crate::sketch::Sketch, x: Real, y: Real| {
            sk.add_fixed_point(Point2::new(x, y))
        };
        let (a, b) = (p(sk, 0.0, 0.0), p(sk, 10.0, 0.0));
        let (c, d) = (p(sk, 11.0, 36.0), p(sk, 0.0, 36.0));
        let (m1, m2) = (p(sk, 13.0, 12.0), p(sk, 9.0, 24.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(c, d).unwrap();
        sk.add_line_between(d, a).unwrap();
        let sp = sk.add_interp_spline(vec![b, m1, m2, c]).unwrap();
        profile = sk.curve_of(sp);
    });
    let profile = profile.unwrap();
    let n = 20000;
    let pts: Vec<Point2> = (0..=n)
        .map(|k| profile.point(k as Real / n as Real))
        .collect();
    // Seen square to the axis the outline is the profile itself in the plane
    // through the axis square to the view.
    let d = view_10(false);
    let oracle = |p: Point3| {
        let (a, b) = across_along(p, d, false);
        let q = Point2::new(a.abs(), p.y);
        let k = pts.partition_point(|a| a.y < q.y).min(n);
        let (mut best, mut tan) = (Real::INFINITY, Vector2::x());
        for i in k.saturating_sub(400)..(k + 400).min(n) {
            let (a, b) = (pts[i], pts[i + 1]);
            let ab = b - a;
            let t = ((q - a).dot(&ab) / ab.norm_squared()).clamp(0.0, 1.0);
            let e = (a + ab * t - q).norm();
            if e < best {
                (best, tan) = (e, ab.normalize());
            }
        }
        // The meridian's outward normal (tangent turned), about the radial direction.
        let n2 = Vector2::new(tan.y, -tan.x);
        (b.hypot(best), radial_y(p) * n2.x + Vector3::y() * n2.y)
    };
    let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
    assert!(after <= tol, "{after} > {tol}");
    assert!(nd < 1e-6, "n.d {nd}");
    assert!(before > after);
}

#[test]
fn silhouette_of_a_lofted_face_is_exact() {
    use crate::part::{LoftFeature, LoftSection};
    let mut part = PartDocument::default();
    let mut secs = Vec::new();
    for (z, r) in [(0.0, 10.0), (30.0, 6.0)] {
        let placement = if z == 0.0 {
            SketchPlacement::on_origin_plane(OriginPlane::XY)
        } else {
            let wp = part
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(OriginPlane::XY),
                    distance: z,
                })))
                .unwrap();
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            }
        };
        let i = part.create_sketch(placement, &opts()).unwrap();
        let sk = &mut part.sketches[i].sketch;
        sk.add_circle(Point2::new(0.0, 0.0), r).unwrap();
        let rg = sk.regions();
        secs.push(LoftSection::Profile {
            sketch: part.sketches[i].id.clone(),
            profile: ProfileRef::of(&rg[0], rg[0].interior_point()),
        });
    }
    part.add_loft(LoftFeature::new(secs)).unwrap();
    assert!(part.exact, "built by the exact kernel");
    // A ruled loft between two coaxial circles: the cone r = 10 - 4 z / 30
    // about Z; seen square to Z its outline is two generators.
    let (dz, dr): (Real, Real) = (30.0, -4.0);
    let l = dz.hypot(dr);
    let d = view_10(true);
    let oracle = |p: Point3| {
        let (a, b) = across_along(p, d, true);
        let meridian = ((a.abs() - 10.0) * dz - p.z * dr) / l;
        let u = Vector3::new(p.x, p.y, 0.0) / rho_z(p).max(1e-300);
        let n = u * (dz / l) + Vector3::z() * (-dr / l);
        (b.hypot(meridian), n)
    };
    let (before, after, nd, tol) = silhouette_measure(&part, d, &oracle);
    assert!(after <= tol, "{after} > {tol}");
    assert!(nd < 1e-6, "n.d {nd}");
    assert!(before > after);
}
