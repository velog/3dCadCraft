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

/// Recognises everything, proposes everything, checks the rebuild.
fn recognise_all(q: &PartDocument, patterns: bool) -> (Found, Proposal) {
    let found = find(q, Standards::global());
    let all: Vec<usize> = (0..found.groups.len()).collect();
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
    assert_eq!(found.left.len(), 1);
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
