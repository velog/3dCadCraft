//! Design Doctor (spec 0.22) on a regenerated part: a feature whose face is gone is a sick
//! feature row, a sketch with an open end and a gap gives Sketch Doctor's rows, Fix All Safe
//! closes the gap, imported loose faces are body rows. With `CADCRAFT_DOCTOR_OUT=<file>` the
//! part is saved for a check in the app.

use cadcraft3d::doctor::{self, Area, Remedy, Severity, Subject};
use cadcraft3d::document::{DocumentData, Project};
use cadcraft3d::part::shell::{FaceRef, face_ref};
use cadcraft3d::part::{
    Feature, OriginPlane, PartDocument, ShellFeature, SketchOptions, SketchPlacement,
};
use cadcraft3d::sketch::{Point2, ProblemKind};

fn sick_part() -> PartDocument {
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).expect("box");
    let top = part.body.find_face("Box1:Top").expect("top");
    let mut sh = ShellFeature::new(2.0);
    sh.remove
        .push(face_ref(&part.body, top, None).expect("face"));
    part.add_shell(sh).expect("shell");
    // The shell's face is renamed away: it becomes sick at the next regeneration.
    let k = part.features.len() - 1;
    if let Feature::Shell(s) = &mut part.features[k] {
        s.remove = vec![FaceRef {
            face: "Box1:Gone".into(),
            hint: [0.0, 0.0, 20.0],
        }];
    }
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
        .expect("sketch");
    let sk = &mut part.sketches[i].sketch;
    sk.add_line(Point2::new(-20.0, -10.0), Point2::new(20.0, -10.0));
    sk.add_line(Point2::new(20.05, -10.0), Point2::new(20.05, 10.0));
    part.regenerate().expect("regenerate");
    part
}

#[test]
fn a_regenerated_part_lists_its_sick_feature_and_sketch_problems() {
    let part = sick_part();
    let issues = doctor::part_issues(&part);
    let shell = issues
        .iter()
        .find(|x| matches!(&x.subject, Subject::Feature { id, .. } if id.starts_with("Shell")))
        .unwrap_or_else(|| panic!("no shell row in {issues:#?}"));
    assert_eq!(shell.severity, Severity::Error);
    assert_eq!(shell.area, Area::Features);
    assert!(shell.remedies.contains(&Remedy::SuppressFeature));
    assert!(
        issues
            .iter()
            .any(|x| x.sketch_kind == Some(ProblemKind::Gap) && x.safe),
        "{issues:#?}"
    );
    assert!(doctor::quick_count(&part) >= 1);

    if let Some(out) = std::env::var_os("CADCRAFT_DOCTOR_OUT") {
        let mut project = Project::new("Design Doctor");
        project.add_document("Part1", DocumentData::Part(part.clone()));
        project.save(std::path::Path::new(&out)).expect("save");
    }

    let mut fixed = part.clone();
    assert!(doctor::fix_all_safe(&mut fixed) >= 1);
    fixed.regenerate().expect("regenerate");
    let after = doctor::part_issues(&fixed);
    assert!(
        !after
            .iter()
            .any(|x| x.sketch_kind == Some(ProblemKind::Gap))
    );
    // The sick feature stays: Fix All Safe repairs sketches only.
    assert!(
        after
            .iter()
            .any(|x| matches!(&x.subject, Subject::Feature { .. }))
    );
}

/// Imported loose faces: each is a surface whose sides meet the next one's unstitched, so the
/// Bodies section lists their gaps (Repair Bodies' Find Errors) and offers Repair Bodies.
#[test]
fn unstitched_imported_faces_are_body_rows() {
    use cadcraft3d::part::import::ImportOp;
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let file = "tests/data/open_box_faces.stp";
    let text = std::fs::read_to_string(file).expect(file);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect(file);
    let rows: Vec<_> = doctor::part_issues(&p)
        .into_iter()
        .filter(|x| x.area == Area::Bodies)
        .collect();
    assert_eq!(rows.len(), 5, "{rows:#?}");
    assert!(
        rows.iter()
            .all(|x| x.remedies == vec![Remedy::RepairBodies])
    );
    assert!(
        rows.iter()
            .all(|x| x.title.starts_with("Gaps between surfaces"))
    );
}
