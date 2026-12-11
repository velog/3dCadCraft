//! Direct Edit on imported STEP bodies (`docs/spec/5.5a-direct-edit.md`, Imported bodies): planes
//! and cylinders of a supplier's part are moved, pulled and resized like those of a modelled
//! part, and so is a B-spline dome; cones and rounds that the kernel's offset cannot follow are
//! refused, and a refusal leaves the part as it was (rule 5).

use std::f64::consts::PI;

use cadcraft3d::kernel::Real;
use cadcraft3d::kernel::exact::{self, FaceShape};
use cadcraft3d::part::direct_edit::{DirectEditOp, DirectStep};
use cadcraft3d::part::import::ImportOp;
use cadcraft3d::part::{BodyOp, BodyOpFeature, FaceRef, PartDocument};

fn import(file: &str) -> PartDocument {
    let text = std::fs::read_to_string(file).expect(file);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect(file);
    p
}

fn volume(p: &PartDocument) -> Real {
    p.exact_bodies.0[0].measure_full().expect("volume").volume
}

/// The first face of the imported body whose shape `want` takes: its index, reference and shape.
fn face(p: &PartDocument, want: impl Fn(&FaceShape) -> bool) -> (usize, FaceRef, FaceShape) {
    let s = &p.exact_bodies.0[0];
    (0..s.names().len())
        .find_map(|f| {
            let shape = exact::face_shape(s, f);
            if !want(&shape) {
                return None;
            }
            let q = exact::face_point(s, f)?;
            let face = s.names()[f].clone()?;
            Some((
                f,
                FaceRef {
                    face,
                    hint: [q.x, q.y, q.z],
                },
                shape,
            ))
        })
        .expect("no such face")
}

fn edit(p: &mut PartDocument, step: DirectStep) -> Result<(), String> {
    p.add_body_op(BodyOpFeature::new(BodyOp::DirectEdit(DirectEditOp::of(
        step,
    ))))
    .map(|_| ())
    .map_err(|e| e.to_string())
}

/// A refused edit leaves the features and the volume as they were.
fn refuses(file: &str, want: impl Fn(&FaceShape) -> bool, step: impl Fn(FaceRef) -> DirectStep) {
    let mut p = import(file);
    let (v0, n) = (volume(&p), p.features.len());
    let (_, r, _) = face(&p, want);
    let what = r.face.clone();
    assert!(edit(&mut p, step(r)).is_err(), "{file} {what}: accepted");
    assert_eq!(p.features.len(), n, "{file}: a feature stayed");
    assert!((volume(&p) - v0).abs() < 1e-6, "{file}: the body changed");
}

const PLATE: &str = "tests/data/plate_hole.stp";

#[test]
fn an_imported_plate_is_pulled_and_its_hole_resized_and_moved() {
    let base = import(PLATE);
    let v0 = volume(&base);
    // Pull a planar face 2 mm out: the volume grows by its area x 2.
    let mut p = base.clone();
    let (k, r, shape) = face(&p, |s| matches!(s, FaceShape::Plane { .. }));
    let FaceShape::Plane { normal, .. } = shape else {
        panic!("not a plane")
    };
    let area = exact::face_areas(&p.exact_bodies.0[0], &[k]).expect("area")[0].0;
    edit(
        &mut p,
        DirectStep::Move {
            faces: vec![r],
            direction: [normal.x, normal.y, normal.z],
            distance: 2.0,
            blending: true,
        },
    )
    .expect("pull");
    assert!(p.exact, "went faceted");
    let got = volume(&p) - v0;
    assert!(
        (got - 2.0 * area).abs() < 1e-3 * area,
        "pull {got} vs {}",
        2.0 * area
    );

    // The hole one millimetre smaller in radius: material comes back.
    let mut p = base.clone();
    let (_, wall, shape) = face(&p, |s| matches!(s, FaceShape::Cylinder { .. }));
    let FaceShape::Cylinder { radius, .. } = shape else {
        panic!("not a cylinder")
    };
    edit(
        &mut p,
        DirectStep::Radius {
            faces: vec![wall.clone()],
            radius: radius - 1.0,
        },
    )
    .expect("radius");
    let ring = PI * (radius * radius - (radius - 1.0).powi(2));
    let grew = volume(&p) - v0;
    let depth = grew / ring;
    assert!(grew > 0.0 && depth > 0.1, "radius: {grew}");

    // The hole moved 2 mm along X: the same volume.
    let mut p = base;
    edit(
        &mut p,
        DirectStep::Move {
            faces: vec![wall],
            direction: [1.0, 0.0, 0.0],
            distance: 2.0,
            blending: true,
        },
    )
    .expect("move");
    assert!((volume(&p) - v0).abs() < 1e-3 * v0, "move");
}

#[test]
fn a_cone_face_offset_is_refused() {
    refuses(
        "tests/step_corpus/conformance/cone_point.step",
        |s| matches!(s, FaceShape::Other),
        |r| DirectStep::Offset {
            faces: vec![r],
            distance: 1.0,
        },
    );
}

/// A B-spline dome (a hemisphere of r 20 on its base) offset 1 mm is the hemisphere of r 21: the
/// kernel refused it ("opens across its seam") until the solidcore pin of 2026-12-08.
#[test]
fn a_b_spline_dome_is_offset() {
    let mut p = import("tests/step_corpus/conformance/dome_nurbs.step");
    let hemisphere = |r: Real| 2.0 / 3.0 * PI * r.powi(3);
    assert!((volume(&p) - hemisphere(20.0)).abs() < 1e-2 * hemisphere(20.0));
    let (_, r, _) = face(&p, |s| matches!(s, FaceShape::Other));
    edit(
        &mut p,
        DirectStep::Offset {
            faces: vec![r],
            distance: 1.0,
        },
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let v = volume(&p);
    assert!(
        (v - hemisphere(21.0)).abs() < 1e-3 * hemisphere(21.0),
        "{v} vs {}",
        hemisphere(21.0)
    );
}

#[test]
fn the_round_of_a_revolved_part_is_refused() {
    refuses(
        "tests/step_corpus/regressions/hole_round_revolved.step",
        |s| matches!(s, FaceShape::Torus { .. }),
        |r| DirectStep::Offset {
            faces: vec![r],
            distance: 0.5,
        },
    );
}
