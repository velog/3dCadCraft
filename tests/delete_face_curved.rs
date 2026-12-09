//! Delete Face with Heal across curved neighbours (`docs/spec/2.14-delete-face.md`, kernel
//! update 5): the kernel now closes a ring groove of a turned part, takes off a hole whose
//! neighbour is a cylinder, rounds whose neighbours are rounds, and a blind hole picked by its
//! wall alone (its floor goes with it, as nothing else holds it). Each part comes back to what it
//! was before the feature, by volume and face count.

mod common;
use common::*;

use cadcraft3d::kernel::Real;
use cadcraft3d::part::body_op::{DeleteFaceOp, DeleteSelect};
use cadcraft3d::part::{
    AxisRef, BlendFeature, BodyOp, BodyOpFeature, Extent, ExtentDirection, ExtrudeFeature, FaceRef,
    Operation, OriginPlane, PartDocument, RevolveFeature, SketchPlacement,
};
use cadcraft3d::sketch::Point2;
use std::f64::consts::PI;

fn solid_volume(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter(|s| !s.is_open())
        .filter_map(|s| s.volume_at(1e-3))
        .sum()
}

fn near(v: Real, want: Real, what: &str) {
    assert!(
        (v - want).abs() <= 1e-4 * want.abs().max(1.0),
        "{what}: {v:.4} vs {want:.4}"
    );
}

fn healthy(p: &PartDocument, what: &str) {
    assert!(p.exact, "{what}: rebuilt faceted");
    assert!(
        p.feature_health.is_empty(),
        "{what}: {:?}",
        p.feature_health
    );
    for (s, sol) in p.body.solids() {
        if !sol.open {
            p.body
                .validate_solid(s)
                .unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }
}

/// One reference per face whose reference point `keep` takes.
fn faces_where(p: &PartDocument, keep: impl Fn([Real; 3], &str) -> bool) -> Vec<FaceRef> {
    p.body
        .faces()
        .filter_map(|(id, _)| cadcraft3d::part::shell::face_ref(&p.body, id, None))
        .filter(|r| keep(r.hint, &r.face))
        .collect()
}

fn heal(p: &mut PartDocument, faces: Vec<FaceRef>) -> Result<String, String> {
    let mut d = DeleteFaceOp::new();
    d.faces = faces;
    d.select = DeleteSelect::Faces;
    d.heal = true;
    p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(d)))
        .map_err(|e| e.to_string())
}

/// A profile in the XZ plane (x = radius, z = height) revolved about Z.
fn turned(pts: &[(Real, Real)]) -> PartDocument {
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap_or_else(|e| panic!("{e}"));
    let sk = &mut p.sketches[i].sketch;
    let ids: Vec<_> = pts
        .iter()
        .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
        .collect();
    for k in 0..ids.len() {
        sk.add_line_between(ids[k], ids[(k + 1) % ids.len()])
            .unwrap_or_else(|e| panic!("{e}"));
    }
    let reg = sk.regions();
    p.add_revolve(
        i,
        RevolveFeature::new(region_profiles(&reg, |_| true), AxisRef::Origin(2)),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    p
}

fn radius(h: [Real; 3]) -> Real {
    (h[0] * h[0] + h[1] * h[1]).sqrt()
}

/// A ring groove (r 10 → `floor`, z 20..25) of a turned shaft 50 long: its floor and both
/// walls deleted, the shaft is a plain cylinder again.
#[test]
fn a_ring_groove_of_a_turned_shaft_closes() {
    for floor in [8.0, 6.0, 9.5] {
        let mut p = turned(&[
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 20.0),
            (floor, 20.0),
            (floor, 25.0),
            (10.0, 25.0),
            (10.0, 50.0),
            (0.0, 50.0),
        ]);
        let whole = PI * 100.0 * 50.0;
        assert!(solid_volume(&p) < whole - 1.0);
        let groove = faces_where(&p, |h, _| {
            h[2] > 20.0 - 1e-6 && h[2] < 25.0 + 1e-6 && radius(h) < 10.0 - 1e-3
        });
        assert!(groove.len() >= 3, "floor {floor}: {groove:?}");
        let what = format!("groove to r {floor}");
        heal(&mut p, groove).unwrap_or_else(|e| panic!("{what}: {e}"));
        healthy(&p, &what);
        near(solid_volume(&p), whole, &what);
    }
}

/// A hole across a round bar (its wall meets only the bar's cylinder): deleted, the bar is whole.
#[test]
fn a_cross_hole_in_a_round_bar_closes() {
    for (r, z) in [(3.0, 25.0), (2.0, 15.0)] {
        let mut p = turned(&[(0.0, 0.0), (10.0, 0.0), (10.0, 50.0), (0.0, 50.0)]);
        let whole = PI * 100.0 * 50.0;
        let i = p
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
            .unwrap();
        let sk = &mut p.sketches[i].sketch;
        sk.add_circle(Point2::new(0.0, z), r).unwrap();
        let reg = sk.regions();
        let mut ex = ExtrudeFeature::new(region_profiles(&reg, |_| true), 40.0);
        ex.operation = Operation::Cut;
        ex.direction = ExtentDirection::Symmetric;
        ex.extent = Extent::ThroughAll;
        p.add_extrude(i, ex).unwrap_or_else(|e| panic!("{e}"));
        let v = solid_volume(&p);
        assert!(v < whole - 1.0, "the hole cut nothing");
        let wall = faces_where(&p, |_, n| n.starts_with("Extrusion"));
        assert!(!wall.is_empty());
        let what = format!("cross hole r {r}");
        heal(&mut p, wall).unwrap_or_else(|e| panic!("{what}: {e}"));
        healthy(&p, &what);
        near(solid_volume(&p), whole, &what);
    }
}

/// A blind hole picked by its wall alone: its floor has no edge on anything else, so it goes too.
#[test]
fn a_blind_holes_wall_takes_its_floor_along() {
    for (r, depth) in [(8.0, 5.0), (4.0, 12.0)] {
        let mut p = plate(80.0, 60.0, 20.0);
        let whole = 80.0 * 60.0 * 20.0;
        let t = top(&p, 20.0);
        let j = sketch_on(&mut p, &t, |s, at| {
            s.add_circle(at(30.0, 30.0, 20.0), r).unwrap();
        });
        let plane = p.sketches[j].sketch.plane.clone();
        let pick = move |g: &cadcraft3d::sketch::Region| {
            let ip = g.interior_point();
            let q = plane.point_at(ip.x, ip.y);
            (q.x - 30.0).hypot(q.y - 30.0) < r
        };
        cut(&mut p, j, Some(depth), pick);
        near(solid_volume(&p), whole - PI * r * r * depth, "the hole");
        let wall = faces_where(&p, |h, n| {
            n.starts_with("Extrusion2") && h[2] > 20.0 - depth + 1e-3 && h[2] < 20.0 - 1e-3
        });
        assert!(!wall.is_empty(), "no wall");
        let what = format!("blind hole r {r} depth {depth}");
        heal(&mut p, wall).unwrap_or_else(|e| panic!("{what}: {e}"));
        healthy(&p, &what);
        near(solid_volume(&p), whole, &what);
        assert_eq!(p.body.faces().count(), 6, "{what}: a plate again");
    }
}

/// A box whose four vertical edges are rounded: the four rounds go together, a box again.
#[test]
fn rounds_of_every_vertical_edge_go_together() {
    for r in [3.0, 8.0] {
        let mut p = plate(80.0, 60.0, 20.0);
        let whole = 80.0 * 60.0 * 20.0;
        p.add_blend(BlendFeature::fillet(vertical(&p, 80.0, 60.0, 20.0), r))
            .unwrap_or_else(|e| panic!("{e}"));
        near(
            solid_volume(&p),
            whole - 4.0 * round_loss(r) * 20.0,
            "rounded",
        );
        let rounds = faces_where(&p, |_, n| n.starts_with("Fillet1"));
        assert!(rounds.len() >= 4, "{rounds:?}");
        let what = format!("vertical rounds r {r}");
        heal(&mut p, rounds).unwrap_or_else(|e| panic!("{what}: {e}"));
        healthy(&p, &what);
        near(solid_volume(&p), whole, &what);
        assert_eq!(p.body.faces().count(), 6, "{what}: a box again");
    }
}

/// A round boss on a plate with its foot rounded: wall, top and the round deleted.
#[test]
fn a_rounded_boss_comes_off() {
    let mut p = plate(80.0, 60.0, 20.0);
    let whole = 80.0 * 60.0 * 20.0;
    let t = top(&p, 20.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_circle(at(40.0, 30.0, 20.0), 10.0).unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    boss(&mut p, j, 15.0, move |g| {
        let ip = g.interior_point();
        let q = plane.point_at(ip.x, ip.y);
        (q.x - 40.0).hypot(q.y - 30.0) < 10.0
    });
    let foot = edges_where(&p, |h| {
        (h[2] - 20.0).abs() < 1e-6 && ((h[0] - 40.0).hypot(h[1] - 30.0) - 10.0).abs() < 1e-3
    });
    assert!(!foot.is_empty(), "no foot edge");
    p.add_blend(BlendFeature::fillet(foot, 2.0))
        .unwrap_or_else(|e| panic!("{e}"));
    let faces = faces_where(&p, |h, n| {
        (n.starts_with("Extrusion2") || n.starts_with("Fillet1")) && h[2] > 20.0 - 1e-6
    });
    assert!(faces.len() >= 3, "{faces:?}");
    heal(&mut p, faces).unwrap_or_else(|e| panic!("rounded boss: {e}"));
    healthy(&p, "rounded boss");
    near(solid_volume(&p), whole, "rounded boss");
    assert_eq!(p.body.faces().count(), 6, "a plate again");
}

/// Writes the grooved shaft and the plate with a blind hole into the folder
/// `DELETE_FACE_OUT`, before the Delete Face, for a look in the app.
#[test]
#[ignore = "writes files for a visual check"]
fn save_parts_for_a_visual_check() {
    let Ok(out) = std::env::var("DELETE_FACE_OUT") else {
        return;
    };
    let shaft = turned(&[
        (0.0, 0.0),
        (10.0, 0.0),
        (10.0, 20.0),
        (8.0, 20.0),
        (8.0, 25.0),
        (10.0, 25.0),
        (10.0, 50.0),
        (0.0, 50.0),
    ]);
    let mut blind = plate(80.0, 60.0, 20.0);
    let t = top(&blind, 20.0);
    let j = sketch_on(&mut blind, &t, |s, at| {
        s.add_circle(at(30.0, 30.0, 20.0), 8.0).unwrap();
    });
    let plane = blind.sketches[j].sketch.plane.clone();
    cut(&mut blind, j, Some(5.0), move |g| {
        let ip = g.interior_point();
        let q = plane.point_at(ip.x, ip.y);
        (q.x - 30.0).hypot(q.y - 30.0) < 8.0
    });
    for (name, p) in [("groove", shaft), ("blind", blind)] {
        let mut project = cadcraft3d::document::Project::new(name);
        project.add_document(name, cadcraft3d::document::DocumentData::Part(p));
        project
            .save(&std::path::Path::new(&out).join(format!("{name}.3dcadcraft")))
            .unwrap_or_else(|e| panic!("{e}"));
    }
}
