//! Recognize Features, stage 1 (`docs/spec/7.7b-feature-recognition.md`): parts with holes made by
//! our own features, written as STEP and imported (a body without history), then recognised and
//! rebuilt; the rebuilt body must be the original.

use super::*;
use crate::kernel::Real;
use crate::part::export::{ExportFormat, export_bytes};
use crate::part::import::ImportOp;
use crate::part::{ExtrudeFeature, OriginPlane, ProfileRef, SketchOptions, SketchPlacement};
use crate::sketch::Point2;

fn opts() -> SketchOptions {
    SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    }
}

/// A rectangle W×D extruded H on XY (top face `Extrusion1:End` at z = H).
fn plate(w: Real, d: Real, h: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(w, d))
        .unwrap();
    let r = sk.regions();
    part.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], h),
    )
    .unwrap();
    part
}

/// A disc Ø`d` × `h` with a bore Ø`b`, centred on the Z axis.
fn flange(d: Real, b: Real, h: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_circle(Point2::new(0.0, 0.0), d / 2.0).unwrap();
    sk.add_circle(Point2::new(0.0, 0.0), b / 2.0).unwrap();
    let r = sk.regions();
    let ring = r
        .iter()
        .find(|x| !x.holes.is_empty())
        .or(r.first())
        .unwrap();
    part.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(ring, ring.interior_point())], h),
    )
    .unwrap();
    part
}

fn holes_on(part: &mut PartDocument, face: &str, spec: HoleSpec, c: &[Point3]) -> String {
    let (i, ids) = part.create_hole_sketch(face, c).unwrap();
    let mut def = HoleFeature::new(spec);
    def.sketch = part.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    let id = part.add_hole(def).unwrap();
    assert!(part.feature_health.is_empty(), "{:?}", part.feature_health);
    id
}

fn top(part: &mut PartDocument, spec: HoleSpec, xy: &[(Real, Real)], z: Real) -> String {
    let pts: Vec<Point3> = xy.iter().map(|&(x, y)| Point3::new(x, y, z)).collect();
    holes_on(part, "Extrusion1:End", spec, &pts)
}

/// `p` written as STEP and imported into a new part.
fn imported(p: &PartDocument) -> PartDocument {
    let text = String::from_utf8(export_bytes(p, "Part1", ExportFormat::Step).unwrap()).unwrap();
    let mut q = PartDocument::default();
    q.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "part.step",
        text.as_str(),
    ))))
    .unwrap();
    assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
    q
}

fn through(d: Real) -> HoleSpec {
    let mut s = HoleSpec::simple(d, 10.0);
    s.termination = Termination::ThroughAll;
    s
}

fn near(a: Real, b: Real) -> bool {
    (a - b).abs() < 1e-6
}

/// Every item but the base (stage 4 has tests of its own).
fn but_base(found: &Found) -> Vec<usize> {
    (0..found.items())
        .filter(|&i| found.item(i) != Some(Item::Base))
        .collect()
}

/// Recognises everything, proposes everything, checks the rebuild.
fn recognise_all(q: &PartDocument, patterns: bool) -> (Found, Proposal) {
    let found = find(q, Standards::global());
    let all = but_base(&found);
    let prop = propose(q, &found, &all, patterns).unwrap();
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    (found, prop)
}

#[test]
fn every_kind_of_hole_on_a_plate() {
    let t = Standards::global();
    let mut p = plate(100.0, 60.0, 12.0);
    top(&mut p, through(6.0), &[(10.0, 10.0)], 12.0);
    let mut cb = HoleSpec::clearance(t, "ISO 273", "M6", FastenerFit::Normal).unwrap();
    assert!(cb.counterbore_from(t, "Socket Head Cap Screw ISO 4762", "M6"));
    top(&mut p, cb, &[(30.0, 10.0)], 12.0);
    let mut cs = through(6.6);
    cs.seat = SeatType::Countersink;
    cs.csink_diameter = 12.0;
    cs.csink_angle = 90f64.to_radians();
    top(&mut p, cs, &[(50.0, 10.0)], 12.0);
    let mut flat = HoleSpec::simple(5.0, 5.0);
    flat.drill_point = DrillPoint::Flat;
    top(&mut p, flat, &[(10.0, 40.0)], 12.0);
    top(&mut p, HoleSpec::simple(5.0, 6.0), &[(30.0, 40.0)], 12.0);
    let m8 = ThreadSpec::from_table(t, super::super::standards::ISO_METRIC, "M8", true).unwrap();
    top(&mut p, HoleSpec::tapped(m8, 9.0), &[(50.0, 40.0)], 12.0);
    let q = imported(&p);
    let found = find(&q, t);
    assert!(found.left.is_empty(), "{:?}", found.left);
    assert_eq!(found.holes.len(), 6, "{:#?}", found.holes);
    let at = |x: Real, y: Real| {
        found
            .holes
            .iter()
            .find(|h| near(h.center.x, x) && near(h.center.y, y))
            .unwrap_or_else(|| panic!("no hole at {x} {y}"))
    };
    for h in &found.holes {
        assert!(
            near(h.center.z, 12.0),
            "drilled from the top: {:?}",
            h.center
        );
        assert!(near(h.dir.z, -1.0), "{:?}", h.dir);
    }
    let h = &at(10.0, 10.0).spec;
    assert_eq!(h.termination, Termination::ThroughAll);
    assert!(near(h.diameter, 6.0) && h.seat == SeatType::None);
    let h = &at(30.0, 10.0).spec;
    assert_eq!(h.seat, SeatType::Counterbore);
    assert!(near(h.diameter, 6.6) && near(h.seat_diameter, 11.0) && near(h.seat_depth, 6.4));
    assert_eq!(h.hole_type, HoleType::Clearance);
    assert_eq!(
        at(30.0, 10.0).standard.as_deref(),
        Some("Clearance M6 (ISO 273, Normal)")
    );
    let h = &at(50.0, 10.0).spec;
    assert_eq!(h.seat, SeatType::Countersink);
    assert!(near(h.csink_diameter, 12.0), "{}", h.csink_diameter);
    assert!((h.csink_angle.to_degrees() - 90.0).abs() < 1e-3);
    let h = &at(10.0, 40.0).spec;
    assert_eq!(
        (h.termination.clone(), h.drill_point),
        (Termination::Distance, DrillPoint::Flat)
    );
    assert!(near(h.depth, 5.0));
    let h = &at(30.0, 40.0).spec;
    assert_eq!(h.drill_point, DrillPoint::Angle);
    assert!(near(h.depth, 6.0));
    assert!((h.point_angle.to_degrees() - 118.0).abs() < 1e-3);
    let h = &at(50.0, 40.0);
    assert_eq!(h.spec.hole_type, HoleType::Tapped, "{:?}", h.standard);
    assert_eq!(h.spec.thread.as_ref().unwrap().designation, "M8");
    assert!(near(h.spec.depth, 9.0));
    // Every hole rebuilds the same body.
    let (_, prop) = recognise_all(&q, true);
    let holes = prop
        .part
        .features
        .iter()
        .filter(|f| matches!(f, Feature::Hole(_)))
        .count();
    assert_eq!(holes, 6);
    // Asking again finds nothing more in the base.
    assert!(find(&prop.part, t).holes.is_empty());
}

#[test]
fn a_rectangular_pattern_becomes_one_hole_and_a_pattern() {
    let mut p = plate(80.0, 60.0, 8.0);
    let mut c = Vec::new();
    for i in 0..3 {
        for j in 0..2 {
            c.push((10.0 + 20.0 * i as Real, 15.0 + 30.0 * j as Real));
        }
    }
    top(&mut p, through(6.6), &c, 8.0);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.holes.len(), 6);
    assert_eq!(found.groups.len(), 1, "{:?}", found.groups);
    let Layout::Grid { n1, s1, n2, s2, .. } = found.groups[0].layout else {
        panic!("{:?}", found.groups[0].layout)
    };
    assert_eq!((n1, n2), (3, 2));
    assert!(near(s1, 20.0) && near(s2, 30.0));
    assert!(
        found.groups[0]
            .label(&found)
            .contains("rectangular pattern 3 × 2")
    );
    let (_, prop) = recognise_all(&q, true);
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Pattern(_)))
    );
    // As one Hole with six centres instead.
    let prop = propose(&q, &found, &[0], false).unwrap();
    let Some(Feature::Hole(h)) = prop
        .part
        .features
        .iter()
        .find(|f| matches!(f, Feature::Hole(_)))
    else {
        panic!("no hole")
    };
    assert_eq!(h.centers.len(), 6);
}

#[test]
fn a_bolt_circle_on_a_flange() {
    let mut p = flange(100.0, 30.0, 10.0);
    let c: Vec<Point3> = (0..6)
        .map(|i| {
            let a = std::f64::consts::TAU * i as Real / 6.0 + 0.3;
            Point3::new(35.0 * a.cos(), 35.0 * a.sin(), 10.0)
        })
        .collect();
    holes_on(&mut p, "Extrusion1:End", through(9.0), &c);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    // The bore Ø30 is a hole too; the six make a circle.
    assert_eq!(found.holes.len(), 7, "{:?}", found.left);
    let circle = found
        .groups
        .iter()
        .find(|g| g.holes.len() == 6)
        .expect("the bolt circle");
    let Layout::Circle { n, radius, .. } = circle.layout else {
        panic!("{:?}", circle.layout)
    };
    assert_eq!(n, 6);
    assert!(near(radius, 35.0));
    recognise_all(&q, true);
}

#[test]
fn holes_from_two_faces() {
    let mut p = plate(60.0, 40.0, 20.0);
    let mut flat = HoleSpec::simple(8.0, 6.0);
    flat.drill_point = DrillPoint::Flat;
    top(&mut p, flat.clone(), &[(15.0, 20.0)], 20.0);
    holes_on(
        &mut p,
        "Extrusion1:Start",
        flat,
        &[Point3::new(45.0, 20.0, 0.0)],
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.holes.len(), 2);
    assert_eq!(found.groups.len(), 2, "different planes: two groups");
    let up = found.holes.iter().find(|h| h.dir.z > 0.5).unwrap();
    assert!(near(up.center.z, 0.0) && near(up.center.x, 45.0));
    recognise_all(&q, true);
}

#[test]
fn an_inclined_hole_is_left_alone() {
    let mut p = plate(60.0, 40.0, 10.0);
    let axis = p
        .add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::Fixed {
            origin: [0.0, 0.0, 0.0],
            dir: [0.5, 0.0, -(0.75f64).sqrt()],
        })))
        .unwrap();
    let (i, ids) = p
        .create_hole_sketch("Extrusion1:End", &[Point3::new(30.0, 20.0, 10.0)])
        .unwrap();
    let mut def = HoleFeature::new(through(6.0));
    def.sketch = p.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    def.direction = Some(PullRef::Line(LineRef::Work(axis)));
    p.add_hole(def).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert!(found.holes.is_empty(), "{:?}", found.holes);
    // The hole, and the base it leaves (no prism: the bore is slanted).
    assert_eq!(found.left.len(), 2, "{:?}", found.left);
    assert!(
        found.left[0].reason.contains("inclined"),
        "{:?}",
        found.left
    );
}

#[test]
fn a_part_without_an_import_has_nothing_to_recognise() {
    let mut p = plate(40.0, 30.0, 10.0);
    top(&mut p, through(6.0), &[(20.0, 15.0)], 10.0);
    let found = find(&p, Standards::global());
    assert!(found.holes.is_empty() && found.groups.is_empty());
}

#[test]
fn a_wrong_proposal_is_refused_and_the_part_stays() {
    let mut p = plate(40.0, 30.0, 10.0);
    top(&mut p, through(6.0), &[(20.0, 15.0)], 10.0);
    let q = imported(&p);
    let mut found = find(&q, Standards::global());
    assert_eq!(found.holes.len(), 1);
    // A hole 0.2 mm too wide does not rebuild the same body.
    found.holes[0].spec.diameter += 0.2;
    let before = q.features.len();
    let e = propose(&q, &found, &[0], true).unwrap_err();
    assert!(e.contains("not the same"), "{e}");
    assert_eq!(q.features.len(), before, "the part is not touched");
    // Verify itself: the import against its own copy is the same.
    verify(&q, &q.clone()).unwrap();
}

#[test]
fn a_shaft_is_no_hole() {
    // A plate with a round boss: the boss's wall has its material inside.
    let mut p = plate(40.0, 30.0, 5.0);
    let i = p
        .create_sketch(SketchPlacement::on_face("Extrusion1:End"), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let c = sk.plane.project(&Point3::new(20.0, 15.0, 5.0));
    sk.add_circle(Point2::new(c.x, c.y), 5.0).unwrap();
    let r = sk.regions();
    let disc = r
        .iter()
        .find(|x| x.holes.is_empty() && x.area() < 100.0)
        .unwrap();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(disc, disc.interior_point())], 8.0),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let found = find(&imported(&p), Standards::global());
    assert!(found.holes.is_empty() && found.left.is_empty(), "{found:?}");
}

#[test]
fn counterbores_at_the_corners_of_a_plate() {
    // Found in the GUI check: one of four equal counterbores read its floor after the bore below
    // it (the levels a hair apart) and was left alone.
    let t = Standards::global();
    let mut p = plate(120.0, 80.0, 12.0);
    let mut cb = HoleSpec::clearance(t, "ISO 273", "M6", FastenerFit::Normal).unwrap();
    assert!(cb.counterbore_from(t, "Socket Head Cap Screw ISO 4762", "M6"));
    top(
        &mut p,
        cb,
        &[(15.0, 15.0), (105.0, 15.0), (15.0, 65.0), (105.0, 65.0)],
        12.0,
    );
    let q = imported(&p);
    let found = find(&q, t);
    assert!(found.left.is_empty(), "{:?}", found.left);
    assert_eq!(found.groups.len(), 1);
    assert!(matches!(
        found.groups[0].layout,
        Layout::Grid { n1: 2, n2: 2, .. }
    ));
    let (_, prop) = recognise_all(&q, true);
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| f.name() == "Recognized Holes")
    );
}

/// The pattern features of a proposal.
fn patterns_of(p: &PartDocument) -> Vec<&PatternFeature> {
    p.features
        .iter()
        .filter_map(|f| match f {
            Feature::Pattern(x) => Some(x),
            _ => None,
        })
        .collect()
}

#[test]
fn a_grid_with_empty_places_suppresses_their_copies() {
    let mut p = plate(100.0, 60.0, 8.0);
    let mut c = Vec::new();
    for j in 0..2 {
        for i in 0..4 {
            // Two places empty: the third of the first row, the second of the second.
            if (i, j) == (2, 0) || (i, j) == (1, 1) {
                continue;
            }
            c.push((15.0 + 20.0 * i as Real, 15.0 + 30.0 * j as Real));
        }
    }
    top(&mut p, through(6.6), &c, 8.0);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.groups.len(), 1, "{:?}", found.groups);
    let Layout::Grid {
        n1, n2, missing, ..
    } = &found.groups[0].layout
    else {
        panic!("{:?}", found.groups[0].layout)
    };
    assert_eq!((*n1, *n2), (4, 2));
    assert_eq!(missing.len(), 2, "{missing:?}");
    assert!(found.groups[0].label(&found).contains("2 places empty"));
    let (_, prop) = recognise_all(&q, true);
    let pats = patterns_of(&prop.part);
    assert_eq!(pats.len(), 1);
    assert_eq!(&pats[0].suppressed, missing);
}

#[test]
fn holes_along_an_arc_and_with_a_gap() {
    for (angles, n, missing) in [
        (&[0.0, 30.0, 60.0, 90.0][..], 4, vec![]),
        (&[20.0, 50.0, 110.0, 140.0][..], 5, vec![3]),
    ] {
        let mut p = flange(120.0, 40.0, 10.0);
        let c: Vec<Point3> = angles
            .iter()
            .map(|a: &Real| {
                let a = a.to_radians();
                Point3::new(45.0 * a.cos(), 45.0 * a.sin(), 10.0)
            })
            .collect();
        holes_on(&mut p, "Extrusion1:End", through(8.0), &c);
        let q = imported(&p);
        let found = find(&q, Standards::global());
        let g = found
            .groups
            .iter()
            .find(|g| g.holes.len() == angles.len())
            .expect("the arc");
        let Layout::Circle {
            n: got,
            angle,
            missing: gaps,
            ..
        } = &g.layout
        else {
            panic!("{:?}", g.layout)
        };
        assert_eq!(*got, n, "{angles:?}");
        assert!(near(angle.to_degrees(), 30.0 * (n - 1) as Real), "{angle}");
        assert_eq!(gaps, &missing);
        let (_, prop) = recognise_all(&q, true);
        let pats = patterns_of(&prop.part);
        assert_eq!(pats.len(), 1, "{angles:?}");
        assert_eq!(pats[0].suppressed, missing);
    }
}

#[test]
fn holes_mirrored_across_the_middle_of_a_plate() {
    let mut p = plate(100.0, 60.0, 8.0);
    top(
        &mut p,
        through(6.0),
        &[(10.0, 10.0), (27.0, 22.0), (90.0, 10.0), (73.0, 22.0)],
        8.0,
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.groups.len(), 1, "{:?}", found.groups);
    let Layout::Mirror {
        normal,
        point,
        half,
        ..
    } = &found.groups[0].layout
    else {
        panic!("{:?}", found.groups[0].layout)
    };
    assert!(normal.x.abs() > 1.0 - 1e-9 && near(point.x, 50.0));
    assert_eq!(half.len(), 2);
    let (_, prop) = recognise_all(&q, true);
    let pats = patterns_of(&prop.part);
    // The half (two holes) is a row: Hole + Rectangular Pattern, then the Mirror of both.
    assert_eq!(pats.len(), 2);
    let PatternKind::Mirror { .. } = &pats[1].kind else {
        panic!("{:?}", pats[1].kind)
    };
    assert_eq!(pats[1].features.len(), 2);
    // The plane is the middle of the plate's ends, not a fixed one.
    assert!(prop.part.features.iter().any(|f| matches!(
        f,
        Feature::Work(w) if matches!(w.def, WorkDef::Plane(super::super::work::WorkPlaneDef::Midplane { .. }))
    )));
}

#[test]
fn holes_mirrored_across_an_origin_plane() {
    let mut p = flange(100.0, 20.0, 10.0);
    let c: Vec<Point3> = [(30.0, 10.0), (-30.0, 10.0), (20.0, -25.0), (-20.0, -25.0)]
        .iter()
        .map(|&(x, y)| Point3::new(x, y, 10.0))
        .collect();
    holes_on(&mut p, "Extrusion1:End", through(6.0), &c);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    let g = found
        .groups
        .iter()
        .find(|g| g.holes.len() == 4)
        .expect("the four");
    assert!(matches!(g.layout, Layout::Mirror { .. }), "{:?}", g.layout);
    let (_, prop) = recognise_all(&q, true);
    let mirror = patterns_of(&prop.part)
        .into_iter()
        .find(|x| matches!(x.kind, PatternKind::Mirror { .. }))
        .expect("a mirror");
    assert!(matches!(
        &mirror.kind,
        PatternKind::Mirror {
            plane: Some(crate::part::placement::PlaneRef::Origin(OriginPlane::YZ))
        }
    ));
}

#[test]
fn a_row_along_a_slanted_edge_follows_the_edge() {
    let mut part = PartDocument::default();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_polygon(Point2::new(0.0, 0.0), Point2::new(60.0, 0.0), 6, true)
        .unwrap();
    let r = sk.regions();
    part.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 10.0),
    )
    .unwrap();
    // Along the edge from (60, 0) to (30, 52), 12 mm in from it.
    let a = 120f64.to_radians();
    let d = Vector3::new(a.cos(), a.sin(), 0.0);
    let inward = Vector3::new(-(30f64.to_radians()).cos(), -0.5, 0.0);
    let base = Point3::new(45.0, 25.98, 10.0) + inward * 12.0;
    let c: Vec<Point3> = (-1..=1).map(|k| base + d * (12.0 * k as Real)).collect();
    holes_on(&mut part, "Extrusion1:End", through(6.0), &c);
    let q = imported(&part);
    let (found, prop) = recognise_all(&q, true);
    assert!(
        found.blends.is_empty(),
        "a hexagon's sides are no chamfers: {:?}",
        found.blends
    );
    assert!(
        matches!(found.groups[0].layout, Layout::Grid { n1: 3, n2: 1, .. }),
        "{:?}",
        found.groups[0].layout
    );
    let pats = patterns_of(&prop.part);
    let PatternKind::Rectangular { first, .. } = &pats[0].kind else {
        panic!("{:?}", pats[0].kind)
    };
    assert!(
        matches!(&first.dir, Some(PullRef::Line(LineRef::Edge(_)))),
        "{:?}",
        first.dir
    );
    assert!(
        !prop
            .part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Work(_))),
        "no work axis needed"
    );
}

#[test]
fn holes_on_two_bodies_of_one_import() {
    let mut p = plate(60.0, 40.0, 10.0);
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(80.0, 0.0), Point2::new(140.0, 40.0))
        .unwrap();
    let r = sk.regions();
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 10.0);
    e.operation = crate::part::Operation::NewSolid;
    p.add_extrude(i, e).unwrap();
    top(&mut p, through(6.0), &[(15.0, 20.0), (45.0, 20.0)], 10.0);
    let second = p
        .body
        .faces()
        .find_map(|(f, x)| {
            let pl = p.body.face_plane(f)?;
            let m = x.mesh.as_ref()?;
            (pl.normal.z > 0.99 && m.positions.iter().all(|q| q.x > 79.0))
                .then(|| x.name.clone())?
        })
        .expect("the second plate's top");
    holes_on(
        &mut p,
        &second,
        HoleSpec::simple(5.0, 6.0),
        &[Point3::new(110.0, 20.0, 10.0)],
    );
    let q = imported(&p);
    let names: Vec<_> = q.body.solids().map(|(_, s)| s.name.clone()).collect();
    println!("bodies {names:?}");
    let (found, prop) = recognise_all(&q, true);
    for h in &found.holes {
        println!("hole {} at {:?}", h.body, h.center);
    }
    let bodies: HashSet<&str> = found.holes.iter().map(|h| h.body.as_str()).collect();
    assert_eq!(bodies.len(), 2, "{names:?} {:?}", found.left);
    let fills = prop
        .part
        .features
        .iter()
        .filter(|f| f.name().starts_with("Recognized Holes"))
        .count();
    assert_eq!(fills, 2, "one Delete Face per body");
}

// ---------------------------------------------------------- stage 2 ---

use crate::part::blend::{BlendFeature, BlendKind, ChamferMethod, EdgeRef};

/// A box 80 × 60 × 20 (`Box1:Top`, `Front` at y = 0, `Right` at x = 80…).
fn block() -> PartDocument {
    PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap()
}

fn edge(a: &str, b: &str, hint: [Real; 3]) -> EdgeRef {
    EdgeRef {
        faces: [format!("Box1:{a}"), format!("Box1:{b}")],
        hint,
    }
}

fn blended(p: &mut PartDocument, def: BlendFeature) {
    let id = p.add_blend(def).unwrap();
    assert!(p.feature_health.is_empty(), "{id}: {:?}", p.feature_health);
}

fn blend_features(p: &PartDocument) -> Vec<&BlendFeature> {
    p.features
        .iter()
        .filter_map(|f| match f {
            Feature::Blend(b) => Some(b),
            _ => None,
        })
        .collect()
}

#[test]
fn a_rounded_edge_becomes_a_fillet() {
    let mut p = block();
    blended(
        &mut p,
        BlendFeature::fillet(vec![edge("Top", "Front", [40.0, 0.0, 20.0])], 5.0),
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert!(found.holes.is_empty());
    assert_eq!(found.blends.len(), 1, "{:?} {:?}", found.blends, found.left);
    let b = &found.blends[0];
    assert_eq!(b.shape, BlendShape::Fillet { radius: 5.0 });
    assert!(b.convex);
    assert_eq!(b.edges.len(), 1);
    // The corner is the box's edge.
    let h = b.edges[0].hint;
    assert!(near(h[1], 0.0) && near(h[2], 20.0), "{h:?}");
    assert!(found.item_label(0).starts_with("Fillet R5, 1 edge"));
    let (_, prop) = recognise_all(&q, true);
    let bl = blend_features(&prop.part);
    assert_eq!(bl.len(), 1);
    assert!(matches!(bl[0].kind, BlendKind::Fillet { radius } if near(radius, 5.0)));
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| f.name() == "Recognized Blends")
    );
}

#[test]
fn rounds_round_the_top_are_one_fillet() {
    let mut p = block();
    blended(
        &mut p,
        BlendFeature::fillet(
            vec![
                edge("Top", "Front", [40.0, 0.0, 20.0]),
                edge("Top", "Back", [40.0, 60.0, 20.0]),
                edge("Top", "Left", [0.0, 30.0, 20.0]),
                edge("Top", "Right", [80.0, 30.0, 20.0]),
            ],
            3.0,
        ),
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.blends.len(), 1, "{:?} {:?}", found.blends, found.left);
    assert_eq!(found.blends[0].edges.len(), 4);
    let (_, prop) = recognise_all(&q, true);
    assert_eq!(blend_features(&prop.part).len(), 1);
}

#[test]
fn chamfers_equal_and_of_two_distances() {
    let mut p = block();
    blended(
        &mut p,
        BlendFeature::chamfer(vec![edge("Top", "Front", [40.0, 0.0, 20.0])], 2.0),
    );
    let mut two = BlendFeature::chamfer(vec![edge("Top", "Back", [40.0, 60.0, 20.0])], 2.0);
    two.kind = BlendKind::Chamfer {
        method: ChamferMethod::TwoDistances,
        distance: 2.0,
        distance2: 4.0,
        angle: std::f64::consts::FRAC_PI_4,
        flip: false,
    };
    blended(&mut p, two);
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.blends.len(), 2, "{:?} {:?}", found.blends, found.left);
    let mut sizes: Vec<(Real, Real)> = found
        .blends
        .iter()
        .map(|b| match b.shape {
            BlendShape::Chamfer { d1, d2 } => (d1.min(d2), d1.max(d2)),
            s => panic!("{s:?}"),
        })
        .collect();
    sizes.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    assert!(near(sizes[0].0, 2.0) && near(sizes[0].1, 2.0), "{sizes:?}");
    assert!(near(sizes[1].0, 2.0) && near(sizes[1].1, 4.0), "{sizes:?}");
    assert!(found.blends.iter().all(|b| b.convex));
    let (_, prop) = recognise_all(&q, true);
    assert_eq!(blend_features(&prop.part).len(), 2);
}

#[test]
fn an_inner_corner_round_adds_material() {
    // A plate with a block on it; the corner along the block's foot rounded.
    let mut p = plate(80.0, 60.0, 10.0);
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(20.0, 20.0), Point2::new(60.0, 40.0))
        .unwrap();
    let r = sk.regions();
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 25.0);
    e.operation = crate::part::Operation::Join;
    p.add_extrude(i, e).unwrap();
    // The block's wall facing -Y meets the plate's top along y = 20, z = 10.
    let wall = p
        .body
        .faces()
        .filter_map(|(f, x)| {
            let pl = p.body.face_plane(f)?;
            let m = x.mesh.as_ref()?;
            let on = m
                .positions
                .iter()
                .all(|q| (q.y - 20.0).abs() < 1e-6 && q.z > 10.0 - 1e-6);
            (pl.normal.y < -0.99 && on).then(|| x.name.clone())?
        })
        .next()
        .unwrap_or_else(|| {
            let walls: Vec<_> = p
                .body
                .faces()
                .filter_map(|(f, x)| {
                    let pl = p.body.face_plane(f)?;
                    let (lo, hi) = x.mesh.as_ref().map_or((0.0, 0.0), |m| {
                        m.positions
                            .iter()
                            .fold((1e9, -1e9), |(a, b), q| (q.z.min(a), q.z.max(b)))
                    });
                    (pl.normal.y < -0.99)
                        .then(|| format!("{:?} {:?} z {lo}..{hi}", x.name, pl.origin))
                })
                .collect();
            panic!("the block's front wall: {walls:?} {:?}", p.feature_health)
        });
    blended(
        &mut p,
        BlendFeature::fillet(
            vec![EdgeRef {
                faces: ["Extrusion1:End".into(), wall],
                hint: [40.0, 20.0, 10.0],
            }],
            4.0,
        ),
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.blends.len(), 1, "{:?} {:?}", found.blends, found.left);
    assert!(!found.blends[0].convex, "an inner corner");
    assert!(found.item_label(0).contains("(inner)"));
    recognise_all(&q, true);
}

#[test]
fn holes_and_rounds_together() {
    let mut p = block();
    blended(
        &mut p,
        BlendFeature::fillet(vec![edge("Top", "Front", [40.0, 0.0, 20.0])], 4.0),
    );
    holes_on(
        &mut p,
        "Box1:Top",
        through(8.0),
        &[Point3::new(30.0, 30.0, 20.0), Point3::new(50.0, 30.0, 20.0)],
    );
    let q = imported(&p);
    let (found, prop) = recognise_all(&q, true);
    assert_eq!(but_base(&found).len(), 2, "{:?}", found.left);
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| f.name() == "Recognized Features")
    );
    assert_eq!(blend_features(&prop.part).len(), 1);
}

/// Three rounds meeting at a corner: whatever is proposed rebuilds the body.
#[test]
fn where_three_rounds_meet() {
    let mut p = block();
    let def = BlendFeature::fillet(
        vec![
            edge("Top", "Front", [40.0, 0.0, 20.0]),
            edge("Top", "Right", [80.0, 30.0, 20.0]),
            edge("Front", "Right", [80.0, 0.0, 10.0]),
        ],
        3.0,
    );
    if p.add_blend(def).is_err() || !p.feature_health.is_empty() {
        return; // the kernel cannot round such a corner
    }
    let q = imported(&p);
    let found = find(&q, Standards::global());
    // The kernel's corner is a free-form patch: left alone, and so are the rounds running into it.
    assert!(
        found
            .left
            .iter()
            .any(|l| l.reason.starts_with("a corner patch where rounds meet")),
        "{:?}",
        found.left
    );
    assert!(found.blends.is_empty(), "{:?}", found.blends);
    let all = but_base(&found);
    if !all.is_empty()
        && let Ok(prop) = propose(&q, &found, &all, true)
    {
        assert!(verify(&q, &prop.part).is_ok());
    }
}

// ------------------------------------------------------------- stage 3 ---

/// A sketch on `face` drawn by `f` (world points at height `z`), its region holding `seed`
/// extruded `depth` (Cut: into the body, Join: out of it).
fn sketched(
    p: &mut PartDocument,
    face: &str,
    z: Real,
    f: impl FnOnce(&mut crate::sketch::Sketch, &dyn Fn(Real, Real) -> Point2),
    seed: (Real, Real),
    (op, extent, depth): (crate::part::Operation, crate::part::Extent, Real),
) -> String {
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = p.create_sketch(SketchPlacement::on_face(face), &o).unwrap();
    let sk = &mut p.sketches[i].sketch;
    let plane = sk.plane.clone();
    let at = move |x: Real, y: Real| {
        let q = plane.project(&Point3::new(x, y, z));
        Point2::new(q.x, q.y)
    };
    f(sk, &at);
    let s = at(seed.0, seed.1);
    let r = sk.regions();
    let reg = r.iter().find(|x| x.contains(s)).expect("the region");
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(reg, reg.interior_point())], depth);
    e.operation = op;
    e.extent = extent;
    if op == crate::part::Operation::Cut {
        e.direction = crate::part::ExtentDirection::Flipped;
    }
    let id = p.add_extrude(i, e).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    id
}

fn rect_on(
    sk: &mut crate::sketch::Sketch,
    at: &dyn Fn(Real, Real) -> Point2,
    x0: Real,
    y0: Real,
    x1: Real,
    y1: Real,
) {
    sk.add_rectangle_two_point(at(x0, y0), at(x1, y1)).unwrap();
}

/// Found and proposed with every item; the proposal checked.
fn shapes_of(p: &PartDocument) -> (Found, Proposal) {
    let q = imported(p);
    let found = find(&q, Standards::global());
    assert!(!found.shapes.is_empty(), "no shape: {:?}", found.left);
    let all = but_base(&found);
    let prop = propose(&q, &found, &all, true).unwrap();
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    assert!(verify(&q, &prop.part).is_ok());
    fully_dimensioned(&prop.part);
    (found, prop)
}

fn extrudes(p: &PartDocument) -> Vec<&ExtrudeFeature> {
    p.features
        .iter()
        .filter_map(|f| match f {
            Feature::Extrude(e) => Some(e),
            _ => None,
        })
        .collect()
}

#[test]
fn a_pocket_becomes_a_sketch_and_a_cut() {
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, 15.0, 50.0, 40.0),
        (30.0, 30.0),
        (Operation::Cut, Extent::Distance, 8.0),
    );
    let (found, prop) = shapes_of(&p);
    let s = &found.shapes[0];
    assert_eq!(found.shapes.len(), 1);
    assert_eq!(s.kind, ShapeKind::Pocket);
    assert!(!s.open && near(s.depth, 8.0) && s.loops.len() == 1 && s.loops[0].len() == 4);
    assert_eq!(s.label(), "Pocket 30 × 25, 8 deep");
    // Healed away with the Delete Face, then one Extrude Cut.
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| f.name() == "Recognized Shapes")
    );
    let e = extrudes(&prop.part);
    assert_eq!(e.len(), 1);
    assert_eq!(e[0].operation, Operation::Cut);
    assert!(near(e[0].distance, 8.0));
    // The sketch: four lines, horizontal and vertical.
    let sk = &prop
        .part
        .sketches
        .iter()
        .find(|x| x.id == e.last().unwrap().sketch)
        .unwrap()
        .sketch;
    assert_eq!(sk.entities().count(), 4);
    // H / V of every line, two lengths and the place from the origin.
    let r = sk.clone().solve().unwrap();
    assert_eq!((r.dof, r.redundant), (0, 0));
    assert_eq!(sk.constraints().count(), 8);
}

#[test]
fn a_slot_and_a_step_run_out_of_the_body() {
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, -5.0, 30.0, 40.0),
        (25.0, 20.0),
        (Operation::Cut, Extent::Distance, 8.0),
    );
    let (found, _) = shapes_of(&p);
    assert!(
        found.shapes[0].open && found.shapes[0].label().starts_with("Open pocket 40 × 10"),
        "{:?}",
        found.shapes
    );
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, -5.0, -5.0, 30.0, 70.0),
        (10.0, 30.0),
        (Operation::Cut, Extent::Distance, 5.0),
    );
    let (found, _) = shapes_of(&p);
    assert!(found.shapes[0].open && near(found.shapes[0].depth, 5.0));
}

#[test]
fn a_through_pocket_and_a_boss() {
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, 15.0, 50.0, 40.0),
        (30.0, 30.0),
        (Operation::Cut, Extent::ThroughAll, 8.0),
    );
    let (found, prop) = shapes_of(&p);
    assert_eq!(found.shapes[0].kind, ShapeKind::Through);
    assert!(matches!(
        extrudes(&prop.part).last().unwrap().extent,
        Extent::ThroughAll
    ));
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, 15.0, 50.0, 40.0),
        (30.0, 30.0),
        (Operation::Join, Extent::Distance, 8.0),
    );
    let (found, prop) = shapes_of(&p);
    assert_eq!(found.shapes[0].kind, ShapeKind::Boss);
    assert!(near(found.shapes[0].depth, 8.0));
    assert_eq!(
        extrudes(&prop.part).last().unwrap().operation,
        Operation::Join
    );
}

#[test]
fn a_rounded_slot_with_tangent_ends() {
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| {
            sk.add_slot_center_to_center(at(25.0, 30.0), at(55.0, 30.0), 12.0)
                .unwrap();
        },
        (40.0, 30.0),
        (Operation::Cut, Extent::Distance, 6.0),
    );
    let (found, prop) = shapes_of(&p);
    let s = &found.shapes[0];
    // The round ends are the pocket's, not "full rounds" left alone.
    assert!(found.left.is_empty(), "{:?}", found.left);
    assert!(
        s.loops[0].iter().any(|x| matches!(x, Seg::Arc { .. })),
        "{:?}",
        s.loops
    );
    // Round ends: no separate fillets of the corners.
    assert!(found.blends.is_empty(), "{:?}", found.blends);
    let e = extrudes(&prop.part);
    let sk = &prop
        .part
        .sketches
        .iter()
        .find(|x| x.id == e.last().unwrap().sketch)
        .unwrap()
        .sketch;
    let tangents = sk
        .constraints()
        .filter(|(_, c)| c.name() == "Tangent")
        .count();
    assert!(tangents >= 4, "{tangents}");
}

#[test]
fn a_pocket_with_an_island_and_holes_in_its_floor() {
    use crate::part::{Extent, Operation};
    let mut p = plate(100.0, 70.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| {
            rect_on(sk, at, 10.0, 10.0, 90.0, 60.0);
            rect_on(sk, at, 40.0, 25.0, 60.0, 45.0);
        },
        (20.0, 20.0),
        (Operation::Cut, Extent::Distance, 8.0),
    );
    let floor = p
        .features
        .last()
        .map(|f| format!("{}:End", f.id()))
        .unwrap();
    holes_on(
        &mut p,
        &floor,
        through(6.6),
        &[Point3::new(20.0, 20.0, 12.0), Point3::new(80.0, 20.0, 12.0)],
    );
    let (found, prop) = shapes_of(&p);
    let s = &found.shapes[0];
    assert_eq!(s.loops.len(), 2, "the island");
    assert!(s.label().ends_with("1 island"));
    assert_eq!(found.groups.len(), 1);
    // The holes go on the cut's floor.
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Hole(_)))
    );
}

// ------------------------------------------------------------ stage 4 ---

/// The part's sketches are fully dimensioned, with nothing redundant, and
/// every dimension has a parameter name.
fn fully_dimensioned(p: &PartDocument) {
    for ps in &p.sketches {
        let r = ps.sketch.clone().solve().unwrap();
        assert_eq!((r.dof, r.redundant), (0, 0), "{}", ps.id);
        for (id, c) in ps.sketch.constraints() {
            if c.is_dimension() {
                assert!(ps.sketch.dim_param(id).name.starts_with('d'), "{}", ps.id);
            }
        }
    }
}

/// Found and proposed with every item, the base included.
fn with_base(q: &PartDocument) -> (Found, Proposal) {
    let found = find(q, Standards::global());
    assert!(found.base.is_some(), "no base: {:?}", found.left);
    let all: Vec<usize> = (0..found.items()).collect();
    let prop = propose(q, &found, &all, true).unwrap();
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    assert!(verify(q, &prop.part).is_ok());
    // The import is gone: the base is the first feature.
    assert!(import_ids(&prop.part).is_empty());
    fully_dimensioned(&prop.part);
    (found, prop)
}

#[test]
fn a_plate_with_a_pocket_and_holes_becomes_an_extrude() {
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, 15.0, 50.0, 40.0),
        (30.0, 30.0),
        (Operation::Cut, Extent::Distance, 8.0),
    );
    top(&mut p, through(6.6), &[(65.0, 15.0), (65.0, 45.0)], 20.0);
    let q = imported(&p);
    let (found, prop) = with_base(&q);
    let b = found.base.as_ref().unwrap();
    assert_eq!(b.kind, BaseKind::Extrude);
    assert_eq!(b.label, "Base: Extrude 80 × 60 along Z, 20 long");
    let e = extrudes(&prop.part);
    assert_eq!(prop.part.features[0].id(), e[0].id);
    assert!(near(e[0].distance, 20.0) && e[0].direction == crate::part::ExtentDirection::Default);
    // Then the pocket and the holes on it.
    assert!(
        e.iter()
            .any(|x| x.operation == Operation::Cut && near(x.distance, 8.0))
    );
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Hole(_)))
    );
    assert!(
        !prop
            .part
            .features
            .iter()
            .any(|f| matches!(f, Feature::BodyOp(_)))
    );
}

#[test]
fn a_block_across_the_origin_plane_and_one_above_it() {
    use crate::part::ExtentDirection;
    use crate::part::work::{WorkFeature, WorkPlaneDef};
    // Symmetric about XY.
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(-10.0, 5.0), Point2::new(30.0, 25.0))
        .unwrap();
    let r = sk.regions();
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 12.0);
    e.direction = ExtentDirection::Symmetric;
    p.add_extrude(i, e).unwrap();
    let (_, prop) = with_base(&imported(&p));
    let e = extrudes(&prop.part);
    assert_eq!(e[0].direction, ExtentDirection::Symmetric);
    assert!(near(e[0].distance, 12.0));
    // On a work plane 5 above XY, along Y (the XZ plane: normal −Y).
    let mut p = PartDocument::default();
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: crate::part::placement::PlaneRef::Origin(OriginPlane::XZ),
            distance: 5.0,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: crate::part::placement::PlaneRef::Work(w),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    // An L: a prism along Y only.
    let pts: Vec<_> = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 8.0),
        (10.0, 8.0),
        (10.0, 20.0),
        (0.0, 20.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
    .collect();
    for k in 0..pts.len() {
        sk.add_line_between(pts[k], pts[(k + 1) % pts.len()])
            .unwrap();
    }
    let r = sk.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 15.0),
    )
    .unwrap();
    // The base alone (its step would be a stage 3 item, leaving a box).
    let q = imported(&p);
    let found = find(&q, Standards::global());
    let b = (0..found.items())
        .find(|&i| found.item(i) == Some(Item::Base))
        .unwrap();
    let prop = propose(&q, &found, &[b], true).unwrap();
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    fully_dimensioned(&prop.part);
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Work(_)))
    );
    assert!(near(extrudes(&prop.part)[0].distance, 15.0));
}

/// A stepped shaft with a chamfer and a round shoulder, turned about Z.
fn shaft() -> PartDocument {
    use crate::part::revolve::{AxisRef, RevolveFeature};
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pts: Vec<_> = [
        (0.0, 0.0),
        (18.0, 0.0),
        (20.0, 2.0),
        (20.0, 30.0),
        (12.0, 30.0),
        (12.0, 58.0),
        (10.0, 60.0),
        (0.0, 60.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
    .collect();
    for k in 0..pts.len() {
        sk.add_line_between(pts[k], pts[(k + 1) % pts.len()])
            .unwrap();
    }
    let r = sk.regions();
    p.add_revolve(
        i,
        RevolveFeature::new(
            vec![ProfileRef::of(&r[0], r[0].interior_point())],
            AxisRef::Origin(2),
        ),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    p
}

#[test]
fn a_turned_shaft_becomes_a_revolve() {
    let q = imported(&shaft());
    let (found, prop) = with_base(&q);
    let b = found.base.as_ref().unwrap();
    assert_eq!(
        (b.kind, b.axis.is_origin_axis(1e-6)),
        (BaseKind::Revolve, Some(2))
    );
    assert_eq!(b.label, "Base: Revolve Ø40 × 60 about Z");
    assert!(matches!(prop.part.features[0], Feature::Revolve(_)));
    // The section: 7 lines of the outline and one on the axis.
    let sk = &prop.part.sketches[0].sketch;
    assert_eq!(sk.entities().count(), 8);
}

/// An L outline on `placement`, extruded 15.
fn l_block(placement: SketchPlacement, p: &mut PartDocument) {
    let i = p.create_sketch(placement, &opts()).unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pts: Vec<_> = [
        (0.0, 0.0),
        (30.0, 0.0),
        (30.0, 8.0),
        (10.0, 8.0),
        (10.0, 20.0),
        (0.0, 20.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(Point2::new(x + 3.0, y + 4.0)))
    .collect();
    for k in 0..pts.len() {
        sk.add_line_between(pts[k], pts[(k + 1) % pts.len()])
            .unwrap();
    }
    let r = sk.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 15.0),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
}

#[test]
fn a_prism_along_a_slanted_direction() {
    use crate::part::work::{WorkFeature, WorkPlaneDef};
    let mut p = PartDocument::default();
    let (c, s) = (0.5_f64.cos(), 0.5_f64.sin());
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Fixed {
            origin: [12.0, -7.0, 9.0],
            normal: [0.0, -s, c],
            x_axis: [1.0, 0.0, 0.0],
        })))
        .unwrap();
    l_block(
        SketchPlacement {
            plane: crate::part::placement::PlaneRef::Work(w),
            ..Default::default()
        },
        &mut p,
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    let b = found.base.as_ref().expect("a base");
    assert_eq!(b.kind, BaseKind::Extrude);
    // Its step is a stage 3 item; what is left reads as a block.
    assert!(b.label.starts_with("Base: Extrude"), "{}", b.label);
    let i = (0..found.items())
        .find(|&i| found.item(i) == Some(Item::Base))
        .unwrap();
    let prop = propose(&q, &found, &[i], true).unwrap();
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    assert!(import_ids(&prop.part).is_empty());
    fully_dimensioned(&prop.part);
    let works: Vec<_> = prop
        .part
        .features
        .iter()
        .filter_map(|f| match f {
            Feature::Work(w) => Some(w),
            _ => None,
        })
        .collect();
    assert!(works.len() == 1 && !works[0].visible);
    assert!(near(extrudes(&prop.part)[0].distance, 15.0));
}

#[test]
fn a_shaft_turned_about_an_axis_off_the_origin() {
    use crate::part::revolve::{AxisRef, RevolveFeature};
    use crate::part::work::{WorkFeature, WorkPlaneDef};
    // A turned section in a plane through an axis along (0, 1, 1) / √2
    // through (40, 10, 0).
    let a = Vector3::new(0.0, 1.0, 1.0).normalize();
    let o = Point3::new(40.0, 10.0, 0.0);
    let u = Vector3::x();
    let n = u.cross(&a);
    let mut p = PartDocument::default();
    let ax = p
        .add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::Fixed {
            origin: [o.x, o.y, o.z],
            dir: [a.x, a.y, a.z],
        })))
        .unwrap();
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Fixed {
            origin: [o.x, o.y, o.z],
            normal: [n.x, n.y, n.z],
            x_axis: [u.x, u.y, u.z],
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: crate::part::placement::PlaneRef::Work(w),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pts: Vec<_> = [
        (0.0, 0.0),
        (18.0, 0.0),
        (20.0, 2.0),
        (20.0, 30.0),
        (12.0, 30.0),
        (12.0, 58.0),
        (10.0, 60.0),
        (0.0, 60.0),
    ]
    .iter()
    .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
    .collect();
    for k in 0..pts.len() {
        sk.add_line_between(pts[k], pts[(k + 1) % pts.len()])
            .unwrap();
    }
    let r = sk.regions();
    p.add_revolve(
        i,
        RevolveFeature::new(
            vec![ProfileRef::of(&r[0], r[0].interior_point())],
            AxisRef::Work(ax),
        ),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let q = imported(&p);
    let (found, prop) = with_base(&q);
    let b = found.base.as_ref().unwrap();
    assert_eq!(b.kind, BaseKind::Revolve);
    // The sketch's origin is the part origin's foot on the plane, so the
    // section lies 20 to 40 from the axis: a tube.
    assert_eq!(b.label, "Base: Revolve Ø80 × 60 about its own axis");
    assert!(b.axis.a.cross(&a).norm() < 1e-6);
    assert!(
        prop.part
            .features
            .iter()
            .any(|f| matches!(f, Feature::Revolve(_)))
    );
    let hidden = prop
        .part
        .features
        .iter()
        .filter(|f| matches!(f, Feature::Work(w) if !w.visible))
        .count();
    assert_eq!(hidden, 2);
}

#[test]
fn dimension_values_are_rounded_within_the_geometry() {
    use super::shapes::rounded;
    assert_eq!(rounded(59.99999), 60.0);
    assert_eq!(rounded(12.500004), 12.5);
    assert_eq!(rounded(-7.250001), -7.25);
    let v = 8.0_f64.sqrt();
    assert_eq!(rounded(v), v);
    assert_eq!(rounded(0.1 + 0.2), 0.3);
}

/// The name of the planar face of `p` through `at` (within its box).
fn plane_at(p: &PartDocument, at: [Real; 3]) -> String {
    let q = Point3::new(at[0], at[1], at[2]);
    p.body
        .faces()
        .find_map(|(f, x)| {
            let pl = p.body.face_plane(f)?;
            let m = x.mesh.as_ref()?;
            let (mut lo, mut hi) = (q.coords, q.coords);
            for v in &m.positions {
                lo = lo.inf(&v.coords);
                hi = hi.sup(&v.coords);
            }
            let inside = (0..3).all(|k| m.positions.iter().any(|v| v[k] <= q[k] + 1e-6))
                && (0..3).all(|k| m.positions.iter().any(|v| v[k] >= q[k] - 1e-6));
            ((q - pl.origin).dot(&pl.normal).abs() < 1e-6 && inside && lo != hi)
                .then(|| x.name.clone())
                .flatten()
        })
        .unwrap_or_else(|| panic!("no face at {at:?}"))
}

/// A plate with a pocket 40 × 30, 8 deep, its corners rounded R5 and its
/// floor's edges R2 (`entry`: the rim rounded R1 too).
fn rounded_pocket(entry: bool) -> PartDocument {
    use crate::part::blend::{BlendFeature, EdgeRef};
    use crate::part::{Extent, Operation};
    let mut p = plate(80.0, 60.0, 20.0);
    sketched(
        &mut p,
        "Extrusion1:End",
        20.0,
        |sk, at| rect_on(sk, at, 20.0, 15.0, 60.0, 45.0),
        (30.0, 30.0),
        (Operation::Cut, Extent::Distance, 8.0),
    );
    let e = |a: [Real; 3], b: [Real; 3], hint: [Real; 3]| EdgeRef {
        faces: [plane_at(&p, a), plane_at(&p, b)],
        hint,
    };
    let corners = vec![
        e([20.0, 30.0, 16.0], [40.0, 15.0, 16.0], [20.0, 15.0, 16.0]),
        e([60.0, 30.0, 16.0], [40.0, 15.0, 16.0], [60.0, 15.0, 16.0]),
        e([60.0, 30.0, 16.0], [40.0, 45.0, 16.0], [60.0, 45.0, 16.0]),
        e([20.0, 30.0, 16.0], [40.0, 45.0, 16.0], [20.0, 45.0, 16.0]),
    ];
    blended(&mut p, BlendFeature::fillet(corners, 5.0));
    let floor = plane_at(&p, [40.0, 30.0, 12.0]);
    let f = |w: [Real; 3], hint: [Real; 3]| EdgeRef {
        faces: [floor.clone(), plane_at(&p, w)],
        hint,
    };
    let floors = vec![
        f([20.0, 30.0, 16.0], [20.0, 30.0, 12.0]),
        f([60.0, 30.0, 16.0], [60.0, 30.0, 12.0]),
        f([40.0, 15.0, 16.0], [40.0, 15.0, 12.0]),
        f([40.0, 45.0, 16.0], [40.0, 45.0, 12.0]),
    ];
    blended(&mut p, BlendFeature::fillet(floors, 2.0));
    if entry {
        let top = plane_at(&p, [5.0, 5.0, 20.0]);
        let t = |w: [Real; 3], hint: [Real; 3]| EdgeRef {
            faces: [top.clone(), plane_at(&p, w)],
            hint,
        };
        let mut rims = vec![
            t([20.0, 30.0, 16.0], [20.0, 30.0, 20.0]),
            t([60.0, 30.0, 16.0], [60.0, 30.0, 20.0]),
            t([40.0, 15.0, 16.0], [40.0, 15.0, 20.0]),
            t([40.0, 45.0, 16.0], [40.0, 45.0, 20.0]),
        ];
        // Round the corners too (one tangent chain all round).
        let h = 5.0 - 5.0 * std::f64::consts::FRAC_1_SQRT_2;
        for (x, y, sx, sy) in [
            (20.0, 15.0, 1.0, 1.0),
            (60.0, 15.0, -1.0, 1.0),
            (60.0, 45.0, -1.0, -1.0),
            (20.0, 45.0, 1.0, -1.0),
        ] {
            let at = Point3::new(x + sx * h, y + sy * h, 20.0);
            let cyl = p
                .body
                .faces()
                .filter(|(f, _)| {
                    matches!(
                        surface_of(&p.body, *f),
                        Some(crate::kernel::Surface::Cylinder(_))
                    )
                })
                .min_by(|a, b| {
                    let d = |x: &crate::kernel::Face| {
                        x.mesh.as_ref().map_or(Real::INFINITY, |m| {
                            m.positions
                                .iter()
                                .map(|q| (q - at).norm())
                                .fold(Real::INFINITY, Real::min)
                        })
                    };
                    d(a.1).total_cmp(&d(b.1))
                })
                .and_then(|(_, x)| x.name.clone())
                .unwrap();
            rims.push(EdgeRef {
                faces: [top.clone(), cyl],
                hint: [at.x, at.y, at.z],
            });
        }
        blended(&mut p, BlendFeature::fillet(rims, 1.0));
    }
    p
}

#[test]
fn a_pocket_with_rounded_floor_edges() {
    for entry in [false, true] {
        let q = imported(&rounded_pocket(entry));
        let found = find(&q, Standards::global());
        assert_eq!(found.shapes.len(), 1, "{entry}: {:?}", found.left);
        assert_eq!(found.shapes[0].label(), "Pocket 40 × 30, 8 deep", "{entry}");
        // The four corners, the floor's chain (and the rim's).
        let radii: Vec<String> = found.blends.iter().map(|b| b.label()).collect();
        assert_eq!(radii.len(), 5 + usize::from(entry), "{radii:?}");
        assert!(radii.contains(&"Fillet R2, 4 edges (inner)".to_owned()));
        let all = but_base(&found);
        let prop = propose(&q, &found, &all, true).unwrap();
        assert!(prop.dropped.is_empty(), "{entry}: {:?}", prop.dropped);
        assert!(verify(&q, &prop.part).is_ok());
        fully_dimensioned(&prop.part);
    }
}

#[test]
fn a_chamfered_rim_of_a_cylinder() {
    use crate::part::blend::{BlendFeature, EdgeRef};
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_circle(Point2::new(0.0, 0.0), 15.0).unwrap();
    let r = sk.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 30.0),
    )
    .unwrap();
    let side = p
        .body
        .faces()
        .find_map(|(f, x)| {
            matches!(
                surface_of(&p.body, f),
                Some(crate::kernel::Surface::Cylinder(_))
            )
            .then(|| x.name.clone())
            .flatten()
        })
        .unwrap();
    let top = plane_at(&p, [0.0, 0.0, 30.0]);
    blended(
        &mut p,
        BlendFeature::chamfer(
            vec![EdgeRef {
                faces: [top, side],
                hint: [15.0, 0.0, 30.0],
            }],
            2.0,
        ),
    );
    let q = imported(&p);
    let found = find(&q, Standards::global());
    assert_eq!(found.blends.len(), 1, "{:?}", found.left);
    assert_eq!(found.blends[0].label(), "Chamfer 2, 1 edge (outer)");
    recognise_all(&q, true);
}

#[test]
fn a_tapered_block_is_no_base() {
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(40.0, 30.0))
        .unwrap();
    let r = sk.regions();
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 10.0);
    e.taper = -0.1;
    p.add_extrude(i, e).unwrap();
    let found = find(&imported(&p), Standards::global());
    assert!(found.base.is_none());
    assert!(
        found
            .left
            .iter()
            .any(|l| l.reason.starts_with("the base is neither")),
        "{:?}",
        found.left
    );
}

/// A survey of the STEP files under `tests/` (spec 7.7b): one line per file
/// with what was found, what was built, whether the base replaced the
/// import, why anything was left and the time taken.
///
/// `cargo test --no-default-features -p cadcraft3d-core --lib recognize_corpus -- --ignored --nocapture`
#[test]
#[ignore = "a survey of the STEP files in tests/, run by hand"]
fn recognize_corpus() {
    use std::time::Instant;
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests");
    let mut files = Vec::new();
    let mut dirs = vec![
        root.join("step_corpus"),
        root.join("data"),
        root.join("oracle"),
    ];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| x.eq_ignore_ascii_case("step") || x.eq_ignore_ascii_case("stp"))
            {
                files.push(p);
            }
        }
    }
    files.sort();
    if let Ok(only) = std::env::var("RECOGNIZE_ONLY") {
        files.retain(|f| f.to_string_lossy().contains(&only));
    }
    // Each file on a thread of its own, at most `RECOGNIZE_SECONDS` (60): a
    // file that takes longer is reported with the phase it was in.
    let cap = std::env::var("RECOGNIZE_SECONDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(60);
    for f in files {
        let name = f
            .strip_prefix(&root)
            .unwrap_or(&f)
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        let text = String::from_utf8_lossy(&std::fs::read(&f).unwrap()).into_owned();
        let (tx, rx) = std::sync::mpsc::channel::<(bool, String)>();
        let start = Instant::now();
        std::thread::spawn(move || survey_one(&text, &tx));
        let mut phase = String::from("import");
        loop {
            let left = std::time::Duration::from_secs(cap).saturating_sub(start.elapsed());
            match rx.recv_timeout(left) {
                Ok((true, line)) => {
                    println!("{name}: {line}");
                    break;
                }
                Ok((false, p)) => phase = p,
                Err(_) => {
                    println!("{name}: over {cap} s in {phase}");
                    break;
                }
            }
        }
    }
}

/// One file of [`recognize_corpus`]: sends the phases as they start
/// (`false`), then the result line (`true`).
fn survey_one(text: &str, tx: &std::sync::mpsc::Sender<(bool, String)>) {
    use std::time::Instant;
    let t0 = Instant::now();
    let mut q = PartDocument::default();
    let ok = q
        .add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
            "part.step",
            text,
        ))))
        .is_ok()
        && q.feature_health.is_empty();
    let solids = q.body.solids().filter(|(_, s)| !s.open).count();
    if !ok || solids == 0 {
        let _ = tx.send((true, format!("no solid ({} ms)", t0.elapsed().as_millis())));
        return;
    }
    let t_import = t0.elapsed();
    let faces = q.body.faces().count();
    let _ = tx.send((false, format!("find ({faces} faces)")));
    let t1 = Instant::now();
    let found = find(&q, Standards::global());
    let t_find = t1.elapsed();
    let all: Vec<usize> = (0..found.items()).collect();
    let labels: Vec<String> = all.iter().map(|&i| found.item_label(i)).collect();
    let _ = tx.send((
        false,
        format!("propose ({faces} faces; found {})", labels.join("; ")),
    ));
    let t2 = Instant::now();
    let (built, base, dropped) = if all.is_empty() {
        (0, false, Vec::new())
    } else {
        match propose(&q, &found, &all, true) {
            Ok(p) => (
                all.len() - p.dropped.len(),
                import_ids(&p.part).is_empty(),
                p.dropped
                    .iter()
                    .map(|(i, e)| format!("{}: {e}", labels[*i]))
                    .collect(),
            ),
            Err(e) => (0, false, vec![format!("all: {e}")]),
        }
    };
    let t_prop = t2.elapsed();
    let mut line = format!(
        "{faces} faces, found {} [{}], built {built}, base {}, import {} ms, find {} ms, propose {} ms",
        all.len(),
        labels.join("; "),
        if base { "replaced" } else { "kept" },
        t_import.as_millis(),
        t_find.as_millis(),
        t_prop.as_millis(),
    );
    for l in &found.left {
        line += &format!("\n    left: {}", l.reason);
    }
    for d in dropped {
        line += &format!("\n    dropped: {d}");
    }
    let _ = tx.send((true, line));
}

/// A part revolved about Z from a section drawn on XZ: `lines` points
/// joined in order, then `arcs` (centre, start, end) counter-clockwise.
fn turned(outline: &[(Real, Real)], arcs: &[((Real, Real), usize)]) -> PartDocument {
    use crate::part::revolve::{AxisRef, RevolveFeature};
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pts: Vec<_> = outline
        .iter()
        .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
        .collect();
    for k in 0..pts.len() {
        let (a, b) = (pts[k], pts[(k + 1) % pts.len()]);
        match arcs.iter().find(|x| x.1 == k) {
            // From b round to a: the groove goes into the material.
            Some(&((cx, cy), _)) => {
                let c = sk.add_point(Point2::new(cx, cy));
                sk.add_arc(c, b, a).unwrap();
            }
            None => {
                sk.add_line_between(a, b).unwrap();
            }
        }
    }
    let r = sk.regions();
    assert_eq!(r.len(), 1);
    p.add_revolve(
        i,
        RevolveFeature::new(
            vec![ProfileRef::of(&r[0], r[0].interior_point())],
            AxisRef::Origin(2),
        ),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    p
}

/// A shaft with a round groove (a torus face in the base) and one with a
/// rounded end (a torus face meeting the end at the axis' side).
#[test]
fn a_turned_base_with_round_faces_becomes_a_revolve() {
    // A Ø40 shaft with an R5 groove between z = 10 and 20.
    let groove = turned(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (20.0, 20.0),
            (20.0, 30.0),
            (0.0, 30.0),
        ],
        &[((20.0, 15.0), 2)],
    );
    // A Ø40 shaft whose top rim is a quarter round R4.
    let rounded_end = turned(
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 26.0),
            (16.0, 30.0),
            (0.0, 30.0),
        ],
        &[((16.0, 26.0), 2)],
    );
    for (name, p) in [("groove", groove), ("rounded end", rounded_end)] {
        let q = imported(&p);
        let (found, prop) = with_base(&q);
        let b = found.base.as_ref().unwrap();
        assert_eq!(b.kind, BaseKind::Revolve, "{name}");
        assert!(
            matches!(prop.part.features[0], Feature::Revolve(_)),
            "{name}"
        );
        let arcs = prop.part.sketches[0]
            .sketch
            .entities()
            .filter(|(_, e)| matches!(e, crate::sketch::Entity::Arc { .. }))
            .count();
        assert_eq!(arcs, 1, "{name}");
    }
}

/// A whole torus (a ring, its section a whole circle off the axis) is the
/// revolve of a circle.
#[test]
fn a_ring_becomes_the_revolve_of_a_circle() {
    use crate::part::revolve::{AxisRef, RevolveFeature};
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let c = sk.add_point(Point2::new(30.0, 5.0));
    sk.add_circle_at(c, 4.0).unwrap();
    let r = sk.regions();
    p.add_revolve(
        i,
        RevolveFeature::new(
            vec![ProfileRef::of(&r[0], r[0].interior_point())],
            AxisRef::Origin(2),
        ),
    )
    .unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let q = imported(&p);
    let (found, prop) = with_base(&q);
    assert_eq!(found.base.as_ref().unwrap().kind, BaseKind::Revolve);
    let sk = &prop.part.sketches[0].sketch;
    assert!(
        sk.entities()
            .any(|(_, e)| matches!(e, crate::sketch::Entity::Circle { .. }))
    );
}

fn corpus(name: &str) -> PartDocument {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/step_corpus")
        .join(name);
    let text = std::fs::read_to_string(path).unwrap();
    let mut q = PartDocument::default();
    q.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "part.step",
        text.as_str(),
    ))))
    .unwrap();
    assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
    q
}

/// Tori written as NURBS or as two faces of one torus (a patch and the rest
/// round it) by other programs.
#[test]
fn imported_tori_become_revolves() {
    for name in [
        "conformance/torus_ring_nurbs.step",
        "regressions/torus_patch_and_rest.step",
        "regressions/torus_patch_and_rest_revolved.step",
    ] {
        let q = corpus(name);
        let found = find(&q, Standards::global());
        let b = found
            .base
            .as_ref()
            .unwrap_or_else(|| panic!("{name}: {:?}", found.left));
        assert_eq!(b.kind, BaseKind::Revolve, "{name}");
        let k = (0..found.items())
            .find(|&i| found.item(i) == Some(Item::Base))
            .unwrap();
        let prop = propose(&q, &found, &[k], true).unwrap();
        assert!(prop.dropped.is_empty(), "{name}: {:?}", prop.dropped);
        assert!(import_ids(&prop.part).is_empty(), "{name}");
        verify(&q, &prop.part).unwrap();
        fully_dimensioned(&prop.part);
    }
}

/// A tetrahedron with a corner at the origin: its flat faces' corners lie
/// on circles about Y in (r, z), but it is no body of revolution.
#[test]
fn a_tetrahedron_is_no_revolve() {
    let q = corpus("regressions/net_steps_back_within_tolerance.step");
    let found = find(&q, Standards::global());
    assert!(found.base.is_none(), "{:?}", found.base);
    assert!(
        found
            .left
            .iter()
            .any(|l| l.reason.contains("neither a prism"))
    );
}

/// A cylinder 100 m from the origin: its sketch circle at x = 100000 made
/// no region (the profile's samples were 10 mm coarse there).
#[test]
fn a_cylinder_far_from_the_origin_becomes_an_extrude() {
    let q = corpus("conformance/far_cylinder.step");
    let (found, prop) = with_base(&q);
    assert_eq!(found.base.as_ref().unwrap().kind, BaseKind::Extrude);
    assert!(matches!(prop.part.features[0], Feature::Extrude(_)));
}
