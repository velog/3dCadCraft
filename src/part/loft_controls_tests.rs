//! Loft weights, angles, Smooth (G2), sketch sections on a face, rounded
//! tips, point sets with positions, reordering, Area Loft section
//! dimensions, Merge Tangent Faces, save/load and Edit Feature
//! (`docs/spec/5.2-loft.md`), with measured against expected values.

use super::*;
use crate::kernel::Vector3;
use crate::part::FaceRef;
use crate::part::Feature;
use crate::part::placement::{OriginPlane, PlaneRef, SketchPlacement};

fn rel(v: Real, want: Real, tol: Real) {
    assert!(
        (v - want).abs() <= tol * want.abs(),
        "{v} vs {want} ({:.3} %)",
        100.0 * (v - want) / want
    );
}

fn cond(kind: ConditionKind, angle_deg: Real, weight: Real) -> LoftCondition {
    LoftCondition {
        kind,
        angle: angle_deg.to_radians(),
        weight,
        plane: None,
    }
}

/// Two squares `w` apart by `h`, the first with condition `c`: volume.
fn two_squares(w: Real, h: Real, c: Option<LoftCondition>) -> Real {
    let mut p = PartDocument::default();
    let a = at_height(&mut p, 0.0, |s| square(s, w));
    let b = at_height(&mut p, h, |s| square(s, w));
    loft_of(&mut p, &[a, b], |d| d.conditions = c.into_iter().collect()).unwrap();
    healthy(&p);
    volume(&p)
}

// ------------------------------------------------------- weight, angle ---

#[test]
fn weight_reaches_further_monotonically() {
    // Direction 60° leans inwards: a heavier weight carries the lean
    // further, so the volume falls with the weight; 120° the other way.
    for (w, h) in [
        (20.0, 40.0),
        (10.0, 30.0),
        (30.0, 30.0),
        (16.0, 50.0),
        (24.0, 20.0),
    ] {
        let prism = w * w * h;
        let weights = [0.5, 1.0, 2.0, 5.0, 20.0];
        let inward: Vec<Real> = weights
            .iter()
            .map(|&k| two_squares(w, h, Some(cond(ConditionKind::Direction, 60.0, k))))
            .collect();
        let outward: Vec<Real> = weights
            .iter()
            .map(|&k| two_squares(w, h, Some(cond(ConditionKind::Direction, 120.0, k))))
            .collect();
        for i in 1..weights.len() {
            assert!(inward[i] < inward[i - 1], "{w}×{h}: {inward:?}");
            assert!(outward[i] > outward[i - 1], "{w}×{h}: {outward:?}");
        }
        assert!(inward.iter().all(|v| *v < prism) && outward.iter().all(|v| *v > prism));
        // The reach saturates (2w/(1 + w)): from 5 to 20 changes less than
        // from 0.5 to 1.
        assert!(inward[3] - inward[4] < inward[0] - inward[1], "{inward:?}");
    }
    // Weight 0: no reach, the start keeps the chord's lean only.
    assert_eq!(crate::kernel::exact::reach(0.0), 0.0);
    assert!((crate::kernel::exact::reach(1.0) - 1.0).abs() < 1e-12);
}

#[test]
fn direction_angles_order_the_volume() {
    // 90° is the prism; below it the start leans inwards (less volume),
    // above it outwards; monotonic in the angle.
    for (w, h) in [
        (20.0, 40.0),
        (10.0, 20.0),
        (30.0, 45.0),
        (12.0, 60.0),
        (40.0, 25.0),
    ] {
        let prism = w * w * h;
        let angles = [30.0, 45.0, 90.0, 135.0, 150.0];
        let v: Vec<Real> = angles
            .iter()
            .map(|&a| two_squares(w, h, Some(cond(ConditionKind::Direction, a, 1.0))))
            .collect();
        rel(v[2], prism, 2e-3);
        for i in 1..v.len() {
            assert!(v[i] > v[i - 1], "{w}×{h}: {v:?}");
        }
        // 45° and 135° lean by the same amount either way: the volume
        // changes by nearly the same amount (the side's area grows with
        // the square of the size, so outwards gains a little more).
        let (dn, up) = (prism - v[1], v[3] - prism);
        assert!(up > dn, "{w}×{h}: −{dn} / +{up}");
    }
}

// ------------------------------------------------------ Tangent, Smooth ---

/// A square 20 extruded 10 with `taper` (deg): its top face.
fn tapered_top(p: &mut PartDocument, taper: Real) -> FaceRef {
    let base = at_height(p, 0.0, |s| square(s, 20.0));
    let pr = {
        let r = p.sketches[base].sketch.regions();
        vec![ProfileRef::of(&r[0], r[0].interior_point())]
    };
    let mut ex = ExtrudeFeature::new(pr, 10.0);
    ex.taper = taper.to_radians();
    p.add_extrude(base, ex).unwrap();
    let name = p
        .body
        .faces()
        .find(|(f, _)| {
            p.body
                .face_plane(*f)
                .is_some_and(|pl| pl.normal.z > 0.99 && (pl.origin.z - 10.0).abs() < 1e-6)
        })
        .and_then(|(_, x)| x.name.clone())
        .unwrap();
    FaceRef {
        face: name,
        hint: [0.0, 0.0, 10.0],
    }
}

/// The curvature (1/mm) of the station trajectory of outline point `j` at
/// the first section, κ = |P'' × P'| / |P'|³: one-sided differences of
/// third order over the first five stations (the station index is the
/// parameter, as in the kernel's interpolation through them).
fn seam_curvature(st: &[Vec<Point3>], j: usize) -> Real {
    let p: Vec<Vector3> = (0..5).map(|i| st[i][j].coords).collect();
    let d1 = (p[0] * -11.0 + p[1] * 18.0 - p[2] * 9.0 + p[3] * 2.0) / 6.0;
    let d2 = (p[0] * 35.0 - p[1] * 104.0 + p[2] * 114.0 - p[3] * 56.0 + p[4] * 11.0) / 12.0;
    d2.cross(&d1).norm() / d1.norm().powi(3)
}

/// The face loop of a tapered prism lofted to a square `top_w` at z = 40:
/// the loft's stations and volume with condition `kind`.
fn face_loft(taper: Real, top_w: Real, kind: ConditionKind) -> (Vec<Vec<Point3>>, Real) {
    let mut p = PartDocument::default();
    let face = tapered_top(&mut p, taper);
    let b = at_height(&mut p, 40.0, |s| square(s, top_w));
    let mut def = LoftFeature::new(vec![LoftSection::FaceLoop(face), section(&p, b)]);
    def.operation = Operation::Join;
    def.conditions = vec![cond(kind, 90.0, 1.0)];
    let st = def.stations(&p.sketches, &p.body, &p.work).unwrap();
    p.add_loft(def).unwrap();
    healthy(&p);
    (st, volume(&p))
}

#[test]
fn smooth_g2_continues_the_curvature() {
    // Planar tapered walls have no curvature across the top edge: with
    // Smooth the loft leaves them with (nearly) none either, with Tangent
    // it bends at once. Point 4 is the middle of the first side.
    for (taper, top) in [
        (-8.0, 30.0),
        (8.0, 14.0),
        (-4.0, 26.0),
        (12.0, 20.0),
        (0.0, 30.0),
    ] {
        let (st_t, v_t) = face_loft(taper, top, ConditionKind::Tangent);
        let (st_s, v_s) = face_loft(taper, top, ConditionKind::Smooth);
        let (kt, ks) = (seam_curvature(&st_t, 4), seam_curvature(&st_s, 4));
        eprintln!(
            "taper {taper}° → {top}: κ tangent {kt:.5}, smooth {ks:.5} 1/mm; V {v_t:.0} / {v_s:.0}"
        );
        assert!(kt > 1e-3, "{taper}: tangent bends at the seam ({kt})");
        assert!(ks < 0.02 * kt, "{taper}: {ks} vs {kt}");
        // Both are tangent: the first step leaves along the wall.
        let dir = |st: &[Vec<Point3>]| (st[1][4] - st[0][4]).normalize();
        let wall = Vector3::new(
            0.0,
            -Real::to_radians(taper).sin(),
            Real::to_radians(taper).cos(),
        );
        assert!(
            dir(&st_s).dot(&wall).abs() > 0.99,
            "{taper}: {:?}",
            dir(&st_s)
        );
        assert!((v_s - v_t).abs() > 1e-3 * v_t, "{taper}: {v_s} vs {v_t}");
    }
}

#[test]
fn smooth_g2_takes_over_a_spherical_curvature() {
    // A sphere zone R (z from 0 to R/2, revolved) under its flat top: with
    // Smooth the loft's meridian leaves the top edge bending like the
    // sphere, 1/R; with Tangent it does not.
    for (r, rise, shrink) in [
        (20.0, 20.0, 0.6),
        (30.0, 25.0, 0.7),
        (15.0, 15.0, 0.5),
        (25.0, 30.0, 0.8),
        (40.0, 30.0, 0.6),
    ] {
        let (c30, s30) = (Real::to_radians(30.0).cos(), 0.5);
        let run = |kind: ConditionKind| {
            let mut p = PartDocument::default();
            let k = p
                .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
                .unwrap();
            let pl = p.sketches[k].sketch.plane.clone();
            let uv = |x: Real, z: Real| {
                let q = pl.project(&Point3::new(x, 0.0, z));
                Point2::new(q.x, q.y)
            };
            let s = &mut p.sketches[k].sketch;
            let o = s.add_point(uv(0.0, 0.0));
            let a = s.add_point(uv(r, 0.0));
            let b = s.add_point(uv(r * c30, r * s30));
            let t = s.add_point(uv(0.0, r * s30));
            // Counter-clockwise from a to b about o in the sketch frame?
            let ccw = {
                let (pa, pb) = (uv(r, 0.0), uv(r * c30, r * s30));
                pa.x * pb.y - pa.y * pb.x > 0.0
            };
            let (from, to) = if ccw { (a, b) } else { (b, a) };
            s.add_arc(o, from, to).unwrap();
            s.add_line_between(b, t).unwrap();
            s.add_line_between(t, o).unwrap();
            s.add_line_between(o, a).unwrap();
            let regions = s.regions();
            let pr = ProfileRef::of(&regions[0], regions[0].interior_point());
            p.add_revolve(
                k,
                crate::part::RevolveFeature::new(vec![pr], crate::part::AxisRef::Origin(2)),
            )
            .unwrap();
            let top = p
                .body
                .faces()
                .find(|(f, _)| {
                    p.body.face_plane(*f).is_some_and(|q| {
                        q.normal.z.abs() > 0.99 && (q.origin.z - r * s30).abs() < 1e-6
                    })
                })
                .and_then(|(_, x)| x.name.clone())
                .unwrap();
            let face = FaceRef {
                face: top,
                hint: [0.0, 0.0, r * s30],
            };
            let up = at_height(&mut p, r * s30 + rise, |s| {
                s.add_circle(Point2::new(0.0, 0.0), r * c30 * shrink)
                    .unwrap();
            });
            let mut def = LoftFeature::new(vec![LoftSection::FaceLoop(face), section(&p, up)]);
            // New Solid: Join next to curved faces is refused (see
            // `joining_next_to_curved_faces_is_refused`).
            def.operation = Operation::NewSolid;
            def.conditions = vec![cond(kind, 90.0, 1.0)];
            let st = def.stations(&p.sketches, &p.body, &p.work).unwrap();
            p.add_loft(def).unwrap();
            healthy(&p);
            (seam_curvature(&st, 4), volume(&p))
        };
        let (kt, vt) = run(ConditionKind::Tangent);
        let (ks, vs) = run(ConditionKind::Smooth);
        eprintln!(
            "sphere R{r}: κ tangent {kt:.5}, smooth {ks:.5}, sphere {:.5} 1/mm; V {vt:.0} / {vs:.0}",
            1.0 / r
        );
        rel(ks, 1.0 / r, 5e-2);
        assert!(
            (ks - 1.0 / r).abs() <= (kt - 1.0 / r).abs(),
            "R{r}: tangent {kt}"
        );
    }
}

#[test]
fn joining_next_to_curved_faces_is_refused() {
    // The top of a cylinder (or of a sphere zone): the exact Boolean of a
    // loft sharing that curved edge took 2–4 minutes or failed, so Join is
    // refused at once (the part unchanged); New Solid builds.
    for (r, top) in [
        (10.0, 6.0),
        (5.0, 8.0),
        (20.0, 10.0),
        (8.0, 8.0),
        (12.0, 4.0),
    ] {
        let mut p = PartDocument::default();
        let base = at_height(&mut p, 0.0, |s| {
            s.add_circle(Point2::new(0.0, 0.0), r).unwrap();
        });
        let pr = {
            let rg = p.sketches[base].sketch.regions();
            vec![ProfileRef::of(&rg[0], rg[0].interior_point())]
        };
        p.add_extrude(base, ExtrudeFeature::new(pr, 10.0)).unwrap();
        let name = p
            .body
            .faces()
            .find(|(f, _)| {
                p.body
                    .face_plane(*f)
                    .is_some_and(|pl| pl.normal.z > 0.99 && (pl.origin.z - 10.0).abs() < 1e-6)
            })
            .and_then(|(_, x)| x.name.clone())
            .unwrap();
        let face = FaceRef {
            face: name,
            hint: [0.0, 0.0, 10.0],
        };
        let b = at_height(&mut p, 30.0, |s| {
            s.add_circle(Point2::new(0.0, 0.0), top).unwrap();
        });
        let mut def = LoftFeature::new(vec![LoftSection::FaceLoop(face), section(&p, b)]);
        def.operation = Operation::Join;
        def.conditions = vec![cond(ConditionKind::Smooth, 90.0, 1.0)];
        let t0 = std::time::Instant::now();
        let e = p.add_loft(def.clone()).unwrap_err().to_string();
        assert!(e.contains("curved faces"), "{e}");
        assert!(t0.elapsed().as_secs_f64() < 5.0);
        assert!(p.features.iter().all(|f| !matches!(f, Feature::Loft(_))));
        def.operation = Operation::NewSolid;
        p.add_loft(def).unwrap();
        healthy(&p);
    }
}

#[test]
fn mesh_curvature_of_a_cylinder() {
    // A cylinder R about Z, outward normals: across the axis 1/R (convex),
    // along it 0.
    for r in [5.0, 10.0, 20.0, 2.5, 40.0] {
        let mut mesh = crate::kernel::TriangleMesh::default();
        for i in 0..96 {
            for z in 0..5 {
                let a = std::f64::consts::TAU * i as Real / 96.0;
                mesh.positions
                    .push(Point3::new(r * a.cos(), r * a.sin(), z as Real * 2.0));
                mesh.normals.push(Vector3::new(a.cos(), a.sin(), 0.0));
            }
        }
        let q = Point3::new(r, 0.0, 0.0);
        // Into the face along −d: d = −y goes round the cylinder.
        let across = mesh_curvature(&mesh, &q, &-Vector3::y());
        let along = mesh_curvature(&mesh, &q, &-Vector3::z());
        rel(across, 1.0 / r, 2e-3);
        assert!(along.abs() < 1e-12, "{along}");
    }
}

#[test]
fn tangent_on_a_sketch_that_lies_on_a_face() {
    // A sketch on the prism's top face, its square the face's outline: the
    // section is next to the body, so Tangent follows the walls as for the
    // face loop itself.
    for taper in [-8.0, 8.0, -4.0, 12.0, 5.0] {
        let w = 20.0 + 2.0 * 10.0 * Real::to_radians(taper).tan();
        let face_vol = {
            let mut p = PartDocument::default();
            let face = tapered_top(&mut p, taper);
            let b = at_height(&mut p, 40.0, |s| square(s, w));
            let mut def = LoftFeature::new(vec![LoftSection::FaceLoop(face), section(&p, b)]);
            def.operation = Operation::Join;
            def.conditions = vec![cond(ConditionKind::Tangent, 90.0, 1.0)];
            p.add_loft(def).unwrap();
            volume(&p)
        };
        let mut p = PartDocument::default();
        let face = tapered_top(&mut p, taper);
        let k = p
            .create_sketch(SketchPlacement::on_face(&face.face), &opts())
            .unwrap();
        {
            let pl = p.sketches[k].sketch.plane.clone();
            let c = |x: Real, y: Real| {
                let q = pl.project(&Point3::new(x, y, 10.0));
                Point2::new(q.x, q.y)
            };
            p.sketches[k]
                .sketch
                .add_rectangle_two_point(c(-w / 2.0, -w / 2.0), c(w / 2.0, w / 2.0))
                .unwrap();
        }
        let b = at_height(&mut p, 40.0, |s| square(s, w));
        let mut def = LoftFeature::new(vec![section(&p, k), section(&p, b)]);
        def.operation = Operation::Join;
        def.conditions = vec![cond(ConditionKind::Tangent, 90.0, 1.0)];
        p.add_loft(def).unwrap();
        healthy(&p);
        rel(volume(&p), face_vol, 2e-3);
    }
}

// ------------------------------------------------------------- tips ---

/// The volume of the dome our meridian gives a section of area `a` and a
/// tip `h` above it: A·∫ s(t)² h'(t) dt, numerically.
fn dome_volume(a: Real, h: Real, weight: Real) -> Real {
    let k = (0.5 * crate::kernel::exact::reach(weight)).clamp(0.05, 0.95);
    let pts = [(1.0, 0.0), (2.0 / 3.0, 1.0 / 3.0), (k, 1.0), (0.0, 1.0)];
    let at = |t: Real| {
        let u = 1.0 - t;
        let b = [u * u * u, 3.0 * u * u * t, 3.0 * u * t * t, t * t * t];
        (0..4).fold((0.0, 0.0), |acc, i| {
            (acc.0 + pts[i].0 * b[i], acc.1 + pts[i].1 * b[i])
        })
    };
    let n = 4000;
    (0..n)
        .map(|i| {
            let (t0, t1) = (i as Real / n as Real, (i + 1) as Real / n as Real);
            let (q0, q1) = (at(t0), at(t1));
            let s = (q0.0 + q1.0) / 2.0;
            a * s * s * (q1.1 - q0.1) * h
        })
        .sum()
}

/// A circle R at z = 0 and a point `h` above its centre (`kind` there).
fn tip(r: Real, h: Real, c: LoftCondition) -> Result<(PartDocument, Real), String> {
    let mut p = PartDocument::default();
    let a = at_height(&mut p, 0.0, |s| {
        s.add_circle(Point2::new(0.0, 0.0), r).unwrap();
    });
    let t = at_height(&mut p, h, |s| {
        s.add_point(Point2::new(0.0, 0.0));
    });
    let point = p.sketches[t]
        .sketch
        .points()
        .map(|(id, _)| id)
        .next()
        .unwrap();
    let mut def = LoftFeature::new(vec![
        section(&p, a),
        LoftSection::Point {
            sketch: p.sketches[t].id.clone(),
            point,
        },
    ]);
    def.conditions = vec![LoftCondition::default(), c];
    p.add_loft(def).map_err(|e| e.to_string())?;
    healthy(&p);
    let v = volume(&p);
    Ok((p, v))
}

#[test]
fn rounded_tips() {
    for (r, h) in [
        (10.0, 20.0),
        (5.0, 15.0),
        (20.0, 10.0),
        (8.0, 30.0),
        (15.0, 15.0),
    ] {
        let area = std::f64::consts::PI * r * r;
        // Sharp Point: the cone (kernel's exact loft to a point).
        let (_, cone) = tip(r, h, LoftCondition::default()).unwrap();
        rel(cone, area * h / 3.0, 5e-3);
        // Tangent: a dome, fuller with the weight.
        let mut last = cone;
        for w in [0.5, 1.0, 2.0, 5.0] {
            let (p, v) = tip(r, h, cond(ConditionKind::TangentPoint, 90.0, w)).unwrap();
            rel(v, dome_volume(area, h, w), 1e-2);
            assert!(v > last, "R{r} h{h} w{w}: {v} vs {last}");
            last = v;
            // The tip is a tiny flat (0.2 % of the section) at the point.
            let top = p
                .body
                .faces()
                .filter_map(|(f, _)| p.body.face_plane(f))
                .map(|pl| pl.origin.z)
                .fold(Real::MIN, Real::max);
            assert!((top - h).abs() < 1e-6, "{top}");
        }
        // Tangent to Plane: a plane parallel to the section is the same
        // dome; a tilted one still gives a valid solid.
        let flat = LoftCondition {
            plane: Some(PlaneRef::Origin(OriginPlane::XY)),
            ..cond(ConditionKind::TangentToPlane, 90.0, 1.0)
        };
        let (_, v) = tip(r, h, flat).unwrap();
        rel(v, dome_volume(area, h, 1.0), 1e-2);
        let tilted = LoftCondition {
            plane: Some(PlaneRef::Origin(OriginPlane::YZ)),
            ..cond(ConditionKind::TangentToPlane, 90.0, 1.0)
        };
        // YZ is square to the section: the stations would turn a quarter
        // turn and fold back — refused, never an invalid solid.
        match tip(r, h, tilted) {
            Ok((p, _)) => healthy(&p),
            Err(e) => assert!(e.contains("cross itself"), "{e}"),
        }
    }
    // Without its plane, Tangent to Plane asks for one.
    let e = tip(10.0, 20.0, cond(ConditionKind::TangentToPlane, 90.0, 1.0)).unwrap_err();
    assert!(e.contains("select the plane"), "{e}");
}

#[test]
fn a_point_after_two_sections() {
    // Square 20 at 0, square 10 at h/2, a point at h: smooth through both
    // to a sharp tip — between the frustum + pyramid and the bounding prism.
    for h in [20.0, 30.0, 10.0, 40.0, 16.0] {
        let mut p = PartDocument::default();
        let a = at_height(&mut p, 0.0, |s| square(s, 20.0));
        let m = at_height(&mut p, h / 2.0, |s| square(s, 10.0));
        let t = at_height(&mut p, h, |s| {
            s.add_point(Point2::new(0.0, 0.0));
        });
        let point = p.sketches[t]
            .sketch
            .points()
            .map(|(id, _)| id)
            .next()
            .unwrap();
        let def = LoftFeature::new(vec![
            section(&p, a),
            section(&p, m),
            LoftSection::Point {
                sketch: p.sketches[t].id.clone(),
                point,
            },
        ]);
        p.add_loft(def).unwrap();
        healthy(&p);
        let v = volume(&p);
        let ruled = h / 2.0 / 3.0 * (400.0 + 200.0 + 100.0) + 100.0 * h / 2.0 / 3.0;
        assert!(v > 0.8 * ruled && v < 400.0 * h, "h{h}: {v} vs {ruled}");
    }
}

// ------------------------------------------------------------ Transition ---

fn squares_with_set(w: Real, h: Real, pos: [Real; 2]) -> Real {
    let mut p = PartDocument::default();
    let a = at_height(&mut p, 0.0, |s| square(s, w));
    let b = at_height(&mut p, h, |s| square(s, w));
    loft_of(&mut p, &[a, b], |d| {
        d.automatic_mapping = false;
        d.map_points = vec![MapPoint {
            points: Vec::new(),
            positions: pos.to_vec(),
        }];
    })
    .unwrap();
    healthy(&p);
    volume(&p)
}

#[test]
fn point_set_positions_turn_the_loft() {
    // One point set; the second section's position moves round the square:
    // 0 → the prism, a quarter (one side) → a quarter turn, 2/3 of the
    // prism (as `map_points_set_the_twist`); in between the volume falls.
    for (w, h) in [
        (20.0, 50.0),
        (10.0, 20.0),
        (30.0, 30.0),
        (16.0, 40.0),
        (24.0, 12.0),
    ] {
        let prism = w * w * h;
        let v: Vec<Real> = [0.0, 0.0625, 0.125, 0.1875, 0.25]
            .iter()
            .map(|&q| squares_with_set(w, h, [0.0, q]))
            .collect();
        rel(v[0], prism, 1e-3);
        rel(v[4], prism * 2.0 / 3.0, 1.5e-2);
        for i in 1..v.len() {
            assert!(v[i] < v[i - 1], "{w}×{h}: {v:?}");
        }
        // The same offset on both sections is no twist.
        rel(squares_with_set(w, h, [0.3, 0.3]), prism, 1e-3);
    }
}

#[test]
fn positions_and_points_agree() {
    // Position ↔ point on the outline: a square 20 from (−10, −10), so
    // 0.125 is the middle of the first side.
    let mut p = PartDocument::default();
    let a = at_height(&mut p, 0.0, |s| square(s, 20.0));
    let b = at_height(&mut p, 30.0, |s| {
        s.add_circle(Point2::new(0.0, 0.0), 8.0).unwrap();
    });
    let mut def = LoftFeature::new(vec![section(&p, a), section(&p, b)]);
    def.map_points = vec![MapPoint {
        points: Vec::new(),
        positions: vec![0.125, 0.6],
    }];
    for (j, pos) in [(0usize, 0.125), (1, 0.6)] {
        let q = def.map_point(&p.sketches, &p.body, 0, j).unwrap();
        let (back, d) = def.outline_position(&p.sketches, &p.body, j, &q).unwrap();
        assert!((back - pos).abs() < 1e-6 && d < 1e-6, "{j}: {back} {d}");
    }
    for pos in [0.0, 0.1, 0.37, 0.5, 0.99] {
        def.map_points[0].positions[1] = pos;
        let q = def.map_point(&p.sketches, &p.body, 0, 1).unwrap();
        // On the circle.
        let r = (q.x * q.x + q.y * q.y).sqrt();
        assert!((r - 8.0).abs() < 1e-6 && (q.z - 30.0).abs() < 1e-9, "{q:?}");
        let (back, _) = def.outline_position(&p.sketches, &p.body, 1, &q).unwrap();
        assert!((back - pos).abs() < 1e-6, "{pos} → {back}");
    }
}

#[test]
fn default_point_sets() {
    // Square → square: the four corners; square → circle: four points; the
    // loft through them is the automatic one.
    for (w, r, h) in [
        (20.0, None, 30.0),
        (10.0, None, 10.0),
        (20.0, Some(8.0), 30.0),
        (30.0, Some(12.0), 40.0),
        (16.0, Some(10.0), 20.0),
    ] {
        let mut p = PartDocument::default();
        let a = at_height(&mut p, 0.0, |s| square(s, w));
        let b = at_height(&mut p, h, |s| match r {
            Some(r) => {
                s.add_circle(Point2::new(0.0, 0.0), r).unwrap();
            }
            None => square(s, w),
        });
        let def = LoftFeature::new(vec![section(&p, a), section(&p, b)]);
        let sets = def
            .default_point_sets(&p.sketches, &p.body, &p.work)
            .unwrap();
        assert_eq!(sets.len(), 4, "{sets:?}");
        for s in &sets {
            assert_eq!(s.positions.len(), 2);
            // A corner of the square.
            let q = Point3::from(s.points[0]);
            assert!((q.x.abs() - w / 2.0).abs() < 1e-6 && (q.y.abs() - w / 2.0).abs() < 1e-6);
        }
        let mut manual = def.clone();
        manual.automatic_mapping = false;
        manual.map_points = sets;
        p.add_loft(manual).unwrap();
        healthy(&p);
        // Ruled sides pairing each side of the square with the quarter of
        // the circle between its corners' directions.
        rel(volume(&p), ruled_volume(w, r, h), 1.5e-2);
    }
}

/// Volume of the ruled loft from a square `w` to a circle `r` (or the same
/// square) `h` above, each side paired with the arc between its corners'
/// directions: h·(A₀ + A₁ + M)/3, M the mixed area ¼∮(L×C' + C×L').
fn ruled_volume(w: Real, r: Option<Real>, h: Real) -> Real {
    let Some(r) = r else {
        return w * w * h;
    };
    let q = w / 2.0;
    let corners = [(q, -q), (q, q), (-q, q), (-q, -q)];
    let n = 2000;
    let mut m = 0.0;
    for i in 0..4 {
        let (a, b) = (corners[i], corners[(i + 1) % 4]);
        let ta = a.1.atan2(a.0);
        for j in 0..n {
            let u = (j as Real + 0.5) / n as Real;
            let l = (a.0 + (b.0 - a.0) * u, a.1 + (b.1 - a.1) * u);
            let lp = (b.0 - a.0, b.1 - a.1);
            let t = ta + std::f64::consts::FRAC_PI_2 * u;
            let c = (r * t.cos(), r * t.sin());
            let k = r * std::f64::consts::FRAC_PI_2;
            let cp = (-k * t.sin(), k * t.cos());
            m += 0.25 * ((l.0 * cp.1 - l.1 * cp.0) + (c.0 * lp.1 - c.1 * lp.0)) / n as Real;
        }
    }
    h * (w * w + std::f64::consts::PI * r * r + m) / 3.0
}

// --------------------------------------------------------------- Curves ---

#[test]
fn reordering_sections() {
    // Picked out of order (0, h, h/2): the centre line of the run turns back
    // and the loft is refused; moving the last one up fixes it.
    for (a, m, b, h) in [
        (20.0, 15.0, 10.0, 20.0),
        (10.0, 20.0, 10.0, 30.0),
        (30.0, 10.0, 30.0, 40.0),
        (12.0, 16.0, 20.0, 24.0),
        (8.0, 8.0, 8.0, 10.0),
    ] {
        let mut p = PartDocument::default();
        let s0 = at_height(&mut p, 0.0, |s| square(s, a));
        let s1 = at_height(&mut p, h / 2.0, |s| square(s, m));
        let s2 = at_height(&mut p, h, |s| square(s, b));
        let mut def = LoftFeature::new(vec![section(&p, s0), section(&p, s2), section(&p, s1)]);
        def.conditions = vec![cond(ConditionKind::Direction, 90.0, 1.0)];
        assert!(p.clone().add_loft(def.clone()).is_err());
        assert!(def.move_section(2, true));
        assert!(!def.move_section(2, false));
        assert!(!def.move_section(0, true));
        assert_eq!(def.sections[1], section(&p, s1));
        assert_eq!(def.condition(0).kind, ConditionKind::Direction);
        // Moving the first down carries its condition along.
        let mut moved = def.clone();
        moved.move_section(0, false);
        assert_eq!(moved.condition(1).kind, ConditionKind::Direction);
        p.add_loft(def.clone()).unwrap();
        healthy(&p);
        let v = volume(&p);
        let lo = h / 2.0 / 3.0 * (a * a + a * m + m * m + m * m + m * b + b * b);
        assert!(v > 0.9 * lo && v < 1.2 * lo.max(a * a * h), "{v} vs {lo}");
        // Remove drops the section and its condition.
        def.remove_section(0);
        assert_eq!(def.sections.len(), 2);
        assert_eq!(def.condition(0).kind, ConditionKind::Free);
    }
}

fn area_part(a: Real, b: Real, h: Real) -> (PartDocument, LoftFeature) {
    let mut p = PartDocument::default();
    let s0 = at_height(&mut p, 0.0, |s| square(s, a));
    let s1 = at_height(&mut p, h, |s| square(s, b));
    let k = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    let pl = p.sketches[k].sketch.plane.clone();
    let uv = |q: Point3| {
        let c = pl.project(&q);
        Point2::new(c.x, c.y)
    };
    let e = p.sketches[k]
        .sketch
        .add_line(uv(Point3::origin()), uv(Point3::new(0.0, 0.0, h)));
    let mut def = LoftFeature::new(vec![section(&p, s0), section(&p, s1)]);
    def.guide = LoftGuide::AreaLoft;
    def.center_line = Some(crate::part::PathRef::Sketch {
        sketch: p.sketches[k].id.clone(),
        curves: vec![e],
    });
    (p, def)
}

#[test]
fn area_loft_section_dimensions() {
    // Squares 20 → 20 over 100, one placed section at `pos`: edit its area
    // (Edit Feature) and the volume follows the piecewise-linear law;
    // driven sections show the law's area.
    for (pos, a1, a2) in [
        (0.5, 800.0, 1200.0),
        (0.25, 600.0, 200.0),
        (0.75, 400.0, 900.0),
        (0.4, 1000.0, 500.0),
        (0.6, 300.0, 700.0),
    ] {
        let (mut p, mut def) = area_part(20.0, 20.0, 100.0);
        let law =
            |a: Real| 0.5 * pos * 100.0 * (400.0 + a) + 0.5 * (1.0 - pos) * 100.0 * (a + 400.0);
        def.placed = vec![PlacedSection {
            position: pos,
            proportional: true,
            size: a1,
            scale: false,
            driving: true,
        }];
        let id = p.add_loft(def.clone()).unwrap();
        healthy(&p);
        rel(volume(&p), law(a1), 2e-2);
        // The section dimensions: at the placed section the set area, half
        // way to the end the law's.
        let c = def.center_line_info(&p.sketches, &p.body, &p.work).unwrap();
        rel(c.span(), 100.0, 1e-9);
        let d = def.placed_distance(&def.placed[0], c.span());
        let mid = (d + 100.0) / 2.0;
        let areas = def
            .areas_at(&p.sketches, &p.body, &p.work, &[0.0, d, mid])
            .unwrap();
        rel(areas[0], 400.0, 1e-6);
        rel(areas[1], a1, 1e-6);
        rel(areas[2], (a1 + 400.0) / 2.0, 1e-6);
        // Edit Feature: the new area.
        let k = p.features.iter().position(|f| f.id() == id).unwrap();
        def.placed[0].size = a2;
        p.replace_feature(k, Feature::Loft(def.clone())).unwrap();
        healthy(&p);
        rel(volume(&p), law(a2), 2e-2);
        // Absolute distance: the same place in mm.
        def.placed[0].proportional = false;
        def.placed[0].position = pos * 100.0;
        p.replace_feature(k, Feature::Loft(def.clone())).unwrap();
        rel(volume(&p), law(a2), 2e-2);
        // Driven: it only shows the area (the plain 400 → 400 law).
        def.placed[0].driving = false;
        p.replace_feature(k, Feature::Loft(def.clone())).unwrap();
        rel(volume(&p), 40000.0, 5e-3);
        let shown = def.areas_at(&p.sketches, &p.body, &p.work, &[d]).unwrap();
        rel(shown[0], 400.0, 1e-6);
    }
}

// ----------------------------------------------- Merge Tangent Faces ---

fn rounded_rect(s: &mut Sketch, w: Real, d: Real, r: Real) {
    // Four lines joined by four tangent quarter arcs.
    let (x, y) = (w / 2.0, d / 2.0);
    let pts = [
        (x - r, -y),
        (x, -y + r),
        (x, y - r),
        (x - r, y),
        (-x + r, y),
        (-x, y - r),
        (-x, -y + r),
        (-x + r, -y),
    ];
    let ids: Vec<_> = pts
        .iter()
        .map(|q| s.add_point(Point2::new(q.0, q.1)))
        .collect();
    let centres = [
        (x - r, -y + r),
        (x - r, y - r),
        (-x + r, y - r),
        (-x + r, -y + r),
    ];
    for (i, c) in centres.iter().enumerate() {
        let cc = s.add_point(Point2::new(c.0, c.1));
        s.add_arc(cc, ids[2 * i], ids[2 * i + 1]).unwrap();
        s.add_line_between(ids[2 * i + 1], ids[(2 * i + 2) % 8])
            .unwrap();
    }
}

#[test]
fn merge_tangent_faces() {
    // Rounded rectangles: 4 lines + 4 arcs, all tangent → one side face all
    // round with the option (the kernel closes a face on itself), eight
    // without; squares have no tangent joints.
    for (w, d, r, h) in [
        (30.0, 20.0, 4.0, 25.0),
        (20.0, 20.0, 5.0, 10.0),
        (40.0, 10.0, 3.0, 30.0),
        (16.0, 12.0, 2.0, 20.0),
        (24.0, 24.0, 8.0, 15.0),
    ] {
        let faces = |merge: bool| {
            let mut p = PartDocument::default();
            let a = at_height(&mut p, 0.0, |s| rounded_rect(s, w, d, r));
            let b = at_height(&mut p, h, |s| rounded_rect(s, w * 0.8, d * 0.8, r * 0.8));
            loft_of(&mut p, &[a, b], |x| x.merge_tangent_faces = merge).unwrap();
            healthy(&p);
            let n = p.exact_bodies.0[0].face_names.len();
            (n, volume(&p))
        };
        let (n0, v0) = faces(false);
        let (n1, v1) = faces(true);
        assert_eq!(n0, 10, "{w}×{d}");
        assert_eq!(n1, 3, "{w}×{d}: one side face + caps");
        rel(v1, v0, 1e-3);
        // A frustum of the rounded rectangle (area scales by 0.64).
        let area = w * d - (4.0 - std::f64::consts::PI) * r * r;
        rel(v1, h / 3.0 * area * (1.0 + 0.8 + 0.64), 1e-2);
    }
    // Squares: nothing to merge, the faces stay.
    let mut p = PartDocument::default();
    let a = at_height(&mut p, 0.0, |s| square(s, 20.0));
    let b = at_height(&mut p, 20.0, |s| square(s, 10.0));
    loft_of(&mut p, &[a, b], |x| x.merge_tangent_faces = true).unwrap();
    assert_eq!(p.exact_bodies.0[0].face_names.len(), 6);
}

// ------------------------------------------------- save/load, edit ---

#[test]
fn new_options_save_load_and_edit() {
    for w in [10.0, 20.0, 30.0, 14.0, 26.0] {
        let mut p = PartDocument::default();
        let a = at_height(&mut p, 0.0, |s| square(s, w));
        let b = at_height(&mut p, 30.0, |s| square(s, w));
        let id = loft_of(&mut p, &[a, b], |d| {
            d.conditions = vec![cond(ConditionKind::Direction, 70.0, 2.0)];
            d.automatic_mapping = false;
            d.map_points = vec![MapPoint {
                points: Vec::new(),
                positions: vec![0.0, 0.05],
            }];
            d.merge_tangent_faces = true;
        })
        .unwrap();
        healthy(&p);
        let v = volume(&p);
        let json = serde_json::to_string(&p).unwrap();
        assert!(json.contains("\"positions\":[0.0,0.05]"), "{json}");
        let mut q: PartDocument = serde_json::from_str(&json).unwrap();
        q.regenerate().unwrap();
        healthy(&q);
        rel(volume(&q), v, 1e-9);
        // Edit Feature: weight back to 1, the twist off.
        let k = q.features.iter().position(|f| f.id() == id).unwrap();
        let Feature::Loft(mut def) = q.features[k].clone() else {
            panic!("not a loft");
        };
        def.conditions[0].weight = 1.0;
        def.map_points[0].positions[1] = 0.0;
        q.replace_feature(k, Feature::Loft(def)).unwrap();
        healthy(&q);
        let v2 = volume(&q);
        assert!(v2 > v, "{v2} vs {v}");
        // An old file's set (points only) still loads and builds.
        let old = r#"{"points":[[1.0,2.0,3.0]]}"#;
        let m: MapPoint = serde_json::from_str(old).unwrap();
        assert!(m.positions.is_empty());
        // A Tangent to Plane condition keeps its plane.
        let c = LoftCondition {
            plane: Some(PlaneRef::Work("Work3".into())),
            ..cond(ConditionKind::TangentToPlane, 90.0, 1.0)
        };
        let back: LoftCondition =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert_eq!(back, c);
    }
}
