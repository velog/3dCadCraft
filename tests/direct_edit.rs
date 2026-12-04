//! Direct Edit (`docs/spec/5.5a-direct-edit.md`, `BodyOp::DirectEdit`): faces moved, resized,
//! turned and deleted, solids moved and scaled, on the part's body, with the volumes of the
//! kernel probe (`tests/direct_edit_probe.rs`). A face that is gone refuses the feature and
//! leaves the part as it was.

mod common;
use common::*;

use std::f64::consts::PI;
use std::time::Instant;

use cadcraft3d::kernel::{Point3, Real};
use cadcraft3d::part::direct_edit::{DirectEditOp, DirectStep};
use cadcraft3d::part::{BlendFeature, BodyOp, BodyOpFeature, EdgeRef, FaceRef, PartDocument};

fn solid_volume(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter(|s| !s.is_open())
        .filter_map(|s| s.measure_full().ok().map(|m| m.volume))
        .sum()
}

fn near(v: Real, want: Real, what: &str) {
    assert!(
        (v - want).abs() <= 1e-4 * want.abs().max(1.0),
        "{what}: {v:.4} vs {want:.4}"
    );
}

/// Adds the edit; prints its time; the part stays exact and healthy.
fn edit(p: &mut PartDocument, step: DirectStep, what: &str) -> Result<String, String> {
    let t = Instant::now();
    let r = p
        .add_body_op(BodyOpFeature::new(BodyOp::DirectEdit(DirectEditOp::of(
            step,
        ))))
        .map_err(|e| e.to_string());
    println!("{what}: {} ms", t.elapsed().as_millis());
    if r.is_ok() {
        assert!(
            p.feature_health.is_empty(),
            "{what}: {:?}",
            p.feature_health
        );
        assert!(p.exact, "{what}: the part went faceted");
    }
    r
}

fn block() -> PartDocument {
    PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap()
}

fn fref(name: &str, at: [Real; 3]) -> FaceRef {
    FaceRef {
        face: name.into(),
        hint: at,
    }
}

/// The block with its Top / Right edge rounded at 4.
fn rounded() -> PartDocument {
    let mut p = block();
    let e = EdgeRef {
        faces: ["Box1:Right".into(), "Box1:Top".into()],
        hint: [40.0, 15.0, 20.0],
    };
    p.add_blend(BlendFeature::fillet(vec![e], 4.0)).unwrap();
    p
}

/// A point in the middle of the round (r 4 on the Top / Right edge).
fn on_round(r: Real) -> [Real; 3] {
    let a = PI / 4.0;
    [40.0 - r + r * a.cos(), 15.0, 20.0 - r + r * a.sin()]
}

fn round_name(p: &PartDocument) -> String {
    p.body
        .faces()
        .filter_map(|(_, f)| f.name.clone())
        .find(|n| n.contains(":Round["))
        .expect("no round")
}

/// A plate 80 × 60 × 10 with a hole of radius 5 through it at (30, 30).
fn plate_with_hole() -> PartDocument {
    let mut p = plate(80.0, 60.0, 10.0);
    let t = top(&p, 10.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_circle(at(30.0, 30.0, 10.0), 5.0).unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    let c = plane.project(&Point3::new(30.0, 30.0, 10.0));
    cut(&mut p, j, None, move |r| r.contains(c));
    p
}

/// The hole wall's reference (a point on its +X side).
fn hole_wall(p: &PartDocument) -> FaceRef {
    let name = p
        .body
        .faces()
        .find(|(_, f)| {
            f.mesh.as_ref().is_some_and(|m| {
                m.positions
                    .iter()
                    .all(|q| ((q.x - 30.0).powi(2) + (q.y - 30.0).powi(2) - 25.0).abs() < 0.05)
            })
        })
        .and_then(|(_, f)| f.name.clone())
        .expect("no hole wall");
    face_ref(p, &name, [35.0, 30.0, 5.0])
}

#[test]
fn press_pull_a_face() {
    let mut p = block();
    let top = fref("Box1:Top", [20.0, 15.0, 20.0]);
    edit(
        &mut p,
        DirectStep::Move {
            faces: vec![top.clone()],
            direction: [0.0, 0.0, 1.0],
            distance: 5.0,
            blending: true,
        },
        "Move Top +5",
    )
    .unwrap();
    near(solid_volume(&p), 40.0 * 30.0 * 25.0, "Move Top +5");
    assert!(
        p.body
            .faces()
            .any(|(_, f)| f.name.as_deref() == Some("Box1:Top"))
    );
    let mut q = block();
    edit(
        &mut q,
        DirectStep::Offset {
            faces: vec![top],
            distance: -5.0,
        },
        "Offset Top -5",
    )
    .unwrap();
    near(solid_volume(&q), 40.0 * 30.0 * 15.0, "Offset Top -5");
}

#[test]
fn rotate_a_face() {
    let mut p = block();
    let deg = 5.0_f64.to_radians();
    edit(
        &mut p,
        DirectStep::Rotate {
            faces: vec![fref("Box1:Right", [40.0, 15.0, 10.0])],
            origin: [40.0, 0.0, 0.0],
            axis: [0.0, 1.0, 0.0],
            angle: deg,
            blending: true,
        },
        "Rotate Right 5°",
    )
    .unwrap();
    let wedge = 0.5 * 20.0 * (20.0 * deg.tan()) * 30.0;
    near(solid_volume(&p), 24000.0 + wedge, "Rotate Right 5°");
}

#[test]
fn move_a_side_with_its_round() {
    let side = fref("Box1:Right", [40.0, 15.0, 5.0]);
    let want = 45.0 * 30.0 * 20.0 - round_loss(4.0) * 30.0;
    // Along the normal: the kernel's offset carries the round.
    let mut p = rounded();
    edit(
        &mut p,
        DirectStep::Move {
            faces: vec![side.clone()],
            direction: [1.0, 0.0, 0.0],
            distance: 5.0,
            blending: true,
        },
        "Move side +5 (normal)",
    )
    .unwrap();
    near(solid_volume(&p), want, "Move side along its normal");
    // At a slant (its part in the face's own plane changes nothing): the round comes off, the
    // face moves, the round is made again (Automatic Blending).
    let mut q = rounded();
    let s = 0.5_f64.sqrt();
    edit(
        &mut q,
        DirectStep::Move {
            faces: vec![side],
            direction: [s, 0.0, s],
            distance: 5.0 / s,
            blending: true,
        },
        "Move side slanted",
    )
    .unwrap();
    near(
        solid_volume(&q),
        want,
        "Move side slanted, Automatic Blending",
    );
    assert!(
        q.body
            .faces()
            .any(|(_, f)| f.name.as_deref().is_some_and(|n| n.contains(":Round[")))
    );
}

#[test]
fn resize_and_move_a_hole() {
    let whole = 80.0 * 60.0 * 10.0;
    for (r, what) in [(7.0, "Hole r 5 -> 7"), (3.0, "Hole r 5 -> 3")] {
        let mut p = plate_with_hole();
        let wall = hole_wall(&p);
        edit(
            &mut p,
            DirectStep::Radius {
                faces: vec![wall],
                radius: r,
            },
            what,
        )
        .unwrap();
        near(solid_volume(&p), whole - PI * r * r * 10.0, what);
    }
    let mut p = plate_with_hole();
    let wall = hole_wall(&p);
    edit(
        &mut p,
        DirectStep::Move {
            faces: vec![wall],
            direction: [1.0, 0.0, 0.0],
            distance: 10.0,
            blending: true,
        },
        "Hole +10 in X",
    )
    .unwrap();
    let m = p.exact_bodies.0[0].measure_full().unwrap();
    near(m.volume, whole - PI * 25.0 * 10.0, "Hole +10 in X");
    // The hole at x = 40: the centroid back in the plate's middle.
    assert!((m.centroid.x - 40.0).abs() < 1e-3, "{}", m.centroid.x);
}

#[test]
fn resize_or_delete_a_round() {
    let mut p = rounded();
    let name = round_name(&p);
    edit(
        &mut p,
        DirectStep::Radius {
            faces: vec![fref(&name, on_round(4.0))],
            radius: 6.0,
        },
        "Round r 4 -> 6",
    )
    .unwrap();
    near(
        solid_volume(&p),
        24000.0 - round_loss(6.0) * 30.0,
        "Round r 4 -> 6",
    );
    assert_eq!(round_name(&p), name, "the round keeps its name");
    let mut q = rounded();
    edit(
        &mut q,
        DirectStep::Delete {
            faces: vec![fref(&name, on_round(4.0))],
        },
        "Delete round",
    )
    .unwrap();
    near(solid_volume(&q), 24000.0, "Delete round");
}

#[test]
fn move_and_scale_solids() {
    let mut p = block();
    let body = p.exact_bodies.0[0].name.clone().unwrap();
    edit(
        &mut p,
        DirectStep::MoveSolids {
            solids: vec![body.clone()],
            direction: [0.0, 1.0, 0.0],
            distance: 10.0,
        },
        "Move solid",
    )
    .unwrap();
    let m = p.exact_bodies.0[0].measure_full().unwrap();
    near(m.volume, 24000.0, "Move solid");
    assert!((m.bbox.0.y - 10.0).abs() < 1e-6);
    edit(
        &mut p,
        DirectStep::Scale {
            solids: vec![body],
            center: [0.0, 10.0, 0.0],
            factor: 2.0,
            axes: None,
        },
        "Scale ×2",
    )
    .unwrap();
    let m = p.exact_bodies.0[0].measure_full().unwrap();
    near(m.volume, 24000.0 * 8.0, "Scale ×2");
    assert!((m.bbox.1.x - 80.0).abs() < 1e-6);
}

#[test]
fn scale_a_solid_by_axes() {
    let mut p = block();
    let body = p.exact_bodies.0[0].name.clone().unwrap();
    let (lo, hi) = p.exact_bodies.0[0].measure_full().unwrap().bbox;
    edit(
        &mut p,
        DirectStep::Scale {
            solids: vec![body],
            center: [0.0, 0.0, 0.0],
            factor: 1.0,
            axes: Some([2.0, 1.0, 0.5]),
        },
        "Scale 2 x 1 x 0.5",
    )
    .unwrap();
    let m = p.exact_bodies.0[0].measure_full().unwrap();
    near(m.volume, 24000.0, "Scale 2 x 1 x 0.5");
    for (k, f) in [2.0, 1.0, 0.5].into_iter().enumerate() {
        assert!(
            (m.bbox.1[k] - m.bbox.0[k] - (hi[k] - lo[k]) * f).abs() < 1e-6,
            "axis {k}"
        );
    }
    // A factor of zero flattens the solid: refused, nothing changes.
    let mut q = block();
    let body = q.exact_bodies.0[0].name.clone().unwrap();
    let n = q.features.len();
    assert!(
        edit(
            &mut q,
            DirectStep::Scale {
                solids: vec![body],
                center: [0.0; 3],
                factor: 1.0,
                axes: Some([1.0, 0.0, 1.0]),
            },
            "Scale flat",
        )
        .is_err()
    );
    assert_eq!(q.features.len(), n);
}

#[test]
fn a_lost_face_refuses_and_changes_nothing() {
    let mut p = block();
    let before = solid_volume(&p);
    let n = p.features.len();
    let r = edit(
        &mut p,
        DirectStep::Offset {
            faces: vec![fref("Nothing:Here", [0.0; 3])],
            distance: 2.0,
        },
        "lost face",
    );
    assert!(r.is_err());
    assert_eq!(p.features.len(), n);
    near(solid_volume(&p), before, "unchanged");
    // A Radius on a plane: refused with the reason.
    let r = edit(
        &mut p,
        DirectStep::Radius {
            faces: vec![fref("Box1:Top", [20.0, 15.0, 20.0])],
            radius: 3.0,
        },
        "Radius of a plane",
    );
    assert!(r.unwrap_err().contains("not a cylinder"));
}

#[test]
fn a_direct_edit_survives_save_and_load() {
    let mut p = block();
    edit(
        &mut p,
        DirectStep::Offset {
            faces: vec![fref("Box1:Top", [20.0, 15.0, 20.0])],
            distance: 3.0,
        },
        "Offset",
    )
    .unwrap();
    let text = serde_json::to_string(&p).unwrap();
    let mut back: PartDocument = serde_json::from_str(&text).unwrap();
    back.regenerate().unwrap();
    near(solid_volume(&back), 40.0 * 30.0 * 23.0, "after load");
}

/// A file for looking at Direct Edit in the app: the rounded block and a plate with a hole as
/// two solids of one part (`CADCRAFT3D_DIRECT_SAMPLE=<path> cargo test --test direct_edit sample`).
#[test]
fn sample_file_when_asked() {
    let Some(path) = std::env::var_os("CADCRAFT3D_DIRECT_SAMPLE") else {
        return;
    };
    let mut p = rounded();
    let t = top(&p, 20.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_circle(at(15.0, 15.0, 20.0), 5.0).unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    let c = plane.project(&Point3::new(15.0, 15.0, 20.0));
    cut(&mut p, j, None, move |r| r.contains(c));
    let mut project = cadcraft3d::document::Project::new("DirectEdit");
    project.add_document("Part1", cadcraft3d::document::DocumentData::Part(p));
    project.save(std::path::Path::new(&path)).unwrap();
}

/// A hole made by the Hole command: its walls are named `Hole1:<role>:1`, and a moved or
/// resized wall keeps that name, whichever kernel pieces carry it.
#[test]
fn a_reshaped_hole_keeps_its_names() {
    use cadcraft3d::part::{HoleCenter, HoleFeature, HoleSpec};
    let mut p = plate(80.0, 60.0, 10.0);
    let (i, ids) = p
        .create_hole_sketch("Extrusion1:End", &[Point3::new(30.0, 30.0, 10.0)])
        .unwrap();
    let mut def = HoleFeature::new(HoleSpec::simple(10.0, 10.0));
    def.sketch = p.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    p.add_hole(def).unwrap();
    let names = |p: &PartDocument| {
        let mut v: Vec<String> = p.body.faces().filter_map(|(_, f)| f.name.clone()).collect();
        v.sort();
        v.dedup();
        v
    };
    let before = names(&p);
    let wall = hole_wall(&p);
    assert!(wall.face.starts_with("Hole1:"), "{}", wall.face);
    let whole = 80.0 * 60.0 * 10.0;
    let mut q = p.clone();
    edit(
        &mut q,
        DirectStep::Radius {
            faces: vec![wall.clone()],
            radius: 7.0,
        },
        "Hole1 r 5 -> 7",
    )
    .unwrap();
    near(solid_volume(&q), whole - PI * 49.0 * 10.0, "Hole1 r 5 -> 7");
    assert_eq!(names(&q), before, "a resized hole keeps its names");
    let mut q = p.clone();
    let t = Instant::now();
    edit(
        &mut q,
        DirectStep::Move {
            faces: vec![wall],
            direction: [1.0, 0.0, 0.0],
            distance: 10.0,
            blending: true,
        },
        "Hole1 +10 in X",
    )
    .unwrap();
    let ms = t.elapsed().as_millis();
    let m = q.exact_bodies.0[0].measure_full().unwrap();
    near(m.volume, whole - PI * 25.0 * 10.0, "Hole1 +10 in X");
    assert!((m.centroid.x - 40.0).abs() < 1e-3, "{}", m.centroid.x);
    assert_eq!(names(&q), before, "a moved hole keeps its names");
    // Rule 20: a moved hole is cut again at its new place, not reshaped by the kernel.
    assert!(
        ms < 2000 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
        "{ms} ms"
    );
}
