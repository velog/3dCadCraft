//! Direct editing probe (spec 5.5, "Direct editing: kernel probe"): what the exact kernel's
//! local operations do on simple finished bodies, through `kernel::exact` only.
//!
//! Each case prints one row (operation, result, volume against the expected value, time) and
//! asserts the cases that work, so a kernel update that breaks one is seen. Run with
//! `cargo test --no-default-features --test direct_edit_probe -- --nocapture`.

use std::f64::consts::PI;
use std::time::Instant;

use cadcraft3d::kernel::exact::{self, ExactOp, ExactSolid};
use cadcraft3d::kernel::{Plane, Point3, ProfileSegment, Real, Segment2, Vector3};
use nalgebra::Point2;

fn seg(g: Segment2, n: &str) -> ProfileSegment {
    ProfileSegment {
        geometry: g,
        name: n.to_owned(),
    }
}

/// A plate 80 × 60 × 10 with a through hole of radius `r` at (`x`, 30).
fn plate_with_hole(x: Real, r: Real) -> ExactSolid {
    let plate = exact::box_named(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(80.0, 60.0, 10.0),
        "Plate",
    )
    .unwrap();
    let c = Point2::new(x, 30.0);
    let circle = vec![
        seg(
            Segment2::Arc {
                c,
                r,
                a0: 0.0,
                sweep: PI,
            },
            "c:0",
        ),
        seg(
            Segment2::Arc {
                c,
                r,
                a0: PI,
                sweep: PI,
            },
            "c:1",
        ),
    ];
    let prof = exact::profile(&circle, &[]).unwrap();
    let tool = exact::extrude(&Plane::xy(), &prof, -1.0, 11.0, 0.0, "Hole").unwrap();
    exact::boolean(&plate, &tool, ExactOp::Cut)
        .unwrap()
        .unwrap()
}

fn block() -> ExactSolid {
    exact::box_named(
        Point3::new(0.0, 0.0, 0.0),
        Point3::new(40.0, 30.0, 20.0),
        "Box",
    )
    .unwrap()
}

/// The block with its edge between Top and +X rounded at `r`.
fn rounded_block(r: Real) -> ExactSolid {
    exact::fillet(&block(), &[Point3::new(40.0, 15.0, 20.0)], r, "Fillet").unwrap()
}

/// Area a round of radius `r` takes off a square corner's section.
fn round_loss(r: Real) -> Real {
    r * r * (1.0 - PI / 4.0)
}

struct Row {
    case: &'static str,
    how: &'static str,
    outcome: Result<ExactSolid, String>,
    expected: Real,
    ms: u128,
}

impl Row {
    fn run(
        case: &'static str,
        how: &'static str,
        expected: Real,
        f: impl FnOnce() -> Result<ExactSolid, String>,
    ) -> Row {
        let t = Instant::now();
        let outcome = f();
        Row {
            case,
            how,
            outcome,
            expected,
            ms: t.elapsed().as_millis(),
        }
    }

    /// Volume and whether it is the expected one (relative 1e-4).
    fn volume(&self) -> Option<(Real, bool)> {
        let s = self.outcome.as_ref().ok()?;
        let v = s.measure_full().ok()?.volume;
        Some((v, (v - self.expected).abs() <= self.expected.abs() * 1e-4))
    }

    fn print(&self) {
        let what = match (&self.outcome, self.volume()) {
            (Err(e), _) => format!("FAILS: {e}"),
            (Ok(_), None) => "no volume".into(),
            (Ok(_), Some((v, true))) => format!("works, V {v:.3}"),
            (Ok(_), Some((v, false))) => format!("WRONG, V {v:.3}"),
        };
        println!(
            "| {} | {} | {} | expected {:.3} | {} ms |",
            self.case, self.how, what, self.expected, self.ms
        );
    }

    fn works(&self) -> bool {
        matches!(self.volume(), Some((_, true)))
    }
}

/// The name of the face at `p`, if any.
fn name_at(s: &ExactSolid, p: Point3) -> Option<String> {
    let i = exact::face_at(s, p)?;
    s.names().get(i).cloned().flatten()
}

#[test]
fn press_pull_of_a_planar_face() {
    let b = block();
    let top = Point3::new(20.0, 15.0, 20.0);
    let up = Row::run(
        "Press/Pull Top +5",
        "offset_faces",
        40.0 * 30.0 * 25.0,
        || exact::offset_faces(&b, &[top], 5.0),
    );
    up.print();
    let down = Row::run(
        "Press/Pull Top -5",
        "offset_faces",
        40.0 * 30.0 * 15.0,
        || exact::offset_faces(&b, &[top], -5.0),
    );
    down.print();
    let moved = Row::run("Move Top +5", "transform_face", 40.0 * 30.0 * 25.0, || {
        exact::transform_face(&b, top, Vector3::new(0.0, 0.0, 5.0), top, Vector3::z(), 0.0)
    });
    moved.print();
    assert!(up.works() && down.works() && moved.works());
    let r = up.outcome.as_ref().unwrap();
    assert_eq!(
        name_at(r, Point3::new(20.0, 15.0, 25.0)).as_deref(),
        Some("Box:Top")
    );
    println!(
        "  names after the pull: top {:?}, side {:?}",
        name_at(r, Point3::new(20.0, 15.0, 25.0)),
        name_at(r, Point3::new(40.0, 15.0, 22.0))
    );
}

#[test]
fn move_a_side_carrying_its_round() {
    let r = 4.0;
    let b = rounded_block(r);
    let side = Point3::new(40.0, 15.0, 5.0);
    let base = 40.0 * 30.0 * 20.0 - round_loss(r) * 30.0;
    let before = b.measure_full().unwrap().volume;
    println!("rounded block V {before:.3}, expected {base:.3}");
    let off = Row::run(
        "Side with round +5",
        "offset_faces",
        base + 5.0 * 30.0 * 20.0,
        || exact::offset_faces(&b, &[side], 5.0),
    );
    off.print();
    let tr = Row::run(
        "Side with round +5",
        "transform_face",
        base + 5.0 * 30.0 * 20.0,
        || {
            exact::transform_face(
                &b,
                side,
                Vector3::new(5.0, 0.0, 0.0),
                side,
                Vector3::z(),
                0.0,
            )
        },
    );
    tr.print();
    let r_off = off.works();
    let r_tr = tr.works();
    println!("offset_faces works: {r_off}, transform_face works: {r_tr}");
    // transform_face moves the side below the round only (a step 5 x 4 x 30 short).
    assert!(r_off, "offset_faces no longer carries the round");
}

#[test]
fn move_a_hole_sideways() {
    let (r, x0, dx) = (5.0, 30.0, 10.0);
    let b = plate_with_hole(x0, r);
    let expected = 80.0 * 60.0 * 10.0 - PI * r * r * 10.0;
    let wall = Point3::new(x0 + r, 30.0, 5.0);
    let tr = Row::run("Hole +10 in X", "transform_face", expected, || {
        exact::transform_face(
            &b,
            wall,
            Vector3::new(dx, 0.0, 0.0),
            wall,
            Vector3::z(),
            0.0,
        )
    });
    tr.print();
    // Delete the hole (heal), then cut it again at the new place.
    let redo = Row::run(
        "Hole +10 in X",
        "delete_faces (heal) + cut",
        expected,
        || {
            let mut faces: Vec<usize> = [
                Point3::new(x0 + r, 30.0, 5.0),
                Point3::new(x0 - r, 30.0, 5.0),
            ]
            .iter()
            .filter_map(|p| exact::face_at(&b, *p))
            .collect();
            faces.sort();
            faces.dedup();
            let healed = exact::delete_faces(&b, &faces, true)?;
            let fresh = plate_with_hole(x0 + dx, r);
            // Only the new hole's tool: the plate minus the fresh plate is the cylinder.
            let plate = exact::box_named(
                Point3::new(0.0, 0.0, 0.0),
                Point3::new(80.0, 60.0, 10.0),
                "P",
            )?;
            let cyl = exact::boolean(&plate, &fresh, ExactOp::Cut)?.ok_or("no tool")?;
            exact::boolean(&healed, &cyl, ExactOp::Cut)?.ok_or_else(|| "empty".to_string())
        },
    );
    redo.print();
    // Where did the hole go: the centroid's x tells (the plate's centre is at 40).
    for row in [&tr, &redo] {
        if let Ok(s) = &row.outcome {
            let m = s.measure_full().unwrap();
            let vp = 80.0 * 60.0 * 10.0;
            let vh = PI * r * r * 10.0;
            let want = (vp * 40.0 - vh * (x0 + dx)) / (vp - vh);
            println!(
                "  {}: centroid x {:.4} (hole moved: {:.4}, not moved: {:.4})",
                row.how,
                m.centroid.x,
                want,
                (vp * 40.0 - vh * x0) / (vp - vh)
            );
        }
    }
    assert!(tr.works() && redo.works());
}

#[test]
fn change_a_hole_radius() {
    let (r, x0) = (5.0, 30.0);
    let b = plate_with_hole(x0, r);
    let wall = Point3::new(x0 + r, 30.0, 5.0);
    let plate = 80.0 * 60.0 * 10.0;
    // The wall's outward normal points at the axis: a positive offset narrows the hole.
    let wider = Row::run(
        "Hole r 5 -> 7",
        "offset_faces -2",
        plate - PI * 49.0 * 10.0,
        || exact::offset_faces(&b, &[wall], -2.0),
    );
    wider.print();
    let narrower = Row::run(
        "Hole r 5 -> 3",
        "offset_faces +2",
        plate - PI * 9.0 * 10.0,
        || exact::offset_faces(&b, &[wall], 2.0),
    );
    narrower.print();
    assert!(wider.works() && narrower.works());
}

#[test]
fn change_a_round_radius() {
    let (r0, r1) = (4.0, 6.0);
    let b = rounded_block(r0);
    let expected = 40.0 * 30.0 * 20.0 - round_loss(r1) * 30.0;
    // A point on the round: its middle.
    let a = PI / 4.0;
    let on_round = Point3::new(40.0 - r0 + r0 * a.cos(), 15.0, 20.0 - r0 + r0 * a.sin());
    let redo = Row::run(
        "Round r 4 -> 6",
        "delete_faces (heal) + fillet",
        expected,
        || {
            let f = exact::face_at(&b, on_round).ok_or("no face on the round")?;
            let sharp = exact::delete_faces(&b, &[f], true)?;
            exact::fillet(&sharp, &[Point3::new(40.0, 15.0, 20.0)], r1, "Fillet")
        },
    );
    redo.print();
    // The round's face offset into the body: concentric, so no longer tangent to its faces.
    let off = Row::run(
        "Round r 4 -> 6",
        "offset_faces -2 (round face)",
        expected,
        || exact::offset_faces(&b, &[on_round], -2.0),
    );
    off.print();
    assert!(redo.works());
}

#[test]
fn rotate_a_planar_face() {
    let b = block();
    let deg = 5.0_f64.to_radians();
    // The +X side turned about its bottom edge (x = 40, z = 0, along Y).
    let wedge = 0.5 * 20.0 * (20.0 * deg.tan()) * 30.0;
    let side = Point3::new(40.0, 15.0, 10.0);
    let row = Row::run(
        "Rotate +X side 5 deg",
        "transform_face",
        24000.0 + wedge,
        || {
            exact::transform_face(
                &b,
                side,
                Vector3::zeros(),
                Point3::new(40.0, 0.0, 0.0),
                Vector3::y(),
                deg,
            )
        },
    );
    row.print();
    let back = Row::run(
        "Rotate +X side -5 deg",
        "transform_face",
        24000.0 - wedge,
        || {
            exact::transform_face(
                &b,
                side,
                Vector3::zeros(),
                Point3::new(40.0, 0.0, 0.0),
                Vector3::y(),
                -deg,
            )
        },
    );
    back.print();
    // One sense leans the side out (more material), the other in.
    assert!(row.works() && back.works());
}
