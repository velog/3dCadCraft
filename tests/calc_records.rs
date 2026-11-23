//! Saved calculations (spec 6.2-design-calculators §4c): records kept in the
//! document survive a save and a load, and a record whose component's input
//! changed reads as out of date.

use cadcraft3d::design::record::{
    CalcRecord, Owner, RecordState, ResultRow, Revision, Status, shaft_revision,
};
use cadcraft3d::design::shaft::ShaftDesign;
use cadcraft3d::design::shaft_calc::{Load, ShaftLoads, Support, SupportKind};
use cadcraft3d::design::{Element, ElementValue, Generator};
use cadcraft3d::document::{AssemblyDocument, DocumentData, Project};
use cadcraft3d::part::PartDocument;

fn loads(len: f64) -> ShaftLoads {
    ShaftLoads {
        supports: vec![
            Support {
                z: 10.0,
                kind: SupportKind::Fixed,
            },
            Support {
                z: len - 10.0,
                kind: SupportKind::Free,
            },
        ],
        loads: vec![Load::Radial {
            z: len / 2.0,
            force: 2000.0,
            angle: 0.0,
        }],
        ..ShaftLoads::default()
    }
}

#[test]
fn records_survive_save_and_load() {
    let design = ShaftDesign::starter();
    let l = loads(design.length());
    let g = Generator::Shaft {
        design: design.clone(),
        loads: Some(l.clone()),
    };
    let part = PartDocument {
        generator: Some(g.clone()),
        ..PartDocument::default()
    };
    let mut p = Project::new("Calc");
    let shaft = p.add_document("Shaft1", DocumentData::Part(part));
    let asm = p.add_document("Top", DocumentData::Assembly(AssemblyDocument::default()));
    let rev = shaft_revision(&design, &l, serde_json::to_value(&g).unwrap());
    assert!(!rev.results.is_empty() && !rev.graphs.is_empty());
    let mut key = Revision::new("Parallel Key", serde_json::json!({ "torque": 100.0 }));
    key.result(ResultRow::new("Shear (eq. 1)", "11.0 MPa, safety 7.27").status(Status::Ok));
    let calcs = &mut p.document_mut(asm).unwrap().calculations;
    let a = calcs.add(
        CalcRecord::new("design.shaft", "Shaft1", rev)
            .owned_by(Owner::occurrence(1))
            .owned_by(Owner::document(shaft)),
    );
    let b = calcs.add(CalcRecord::new("design.key", "Parallel Key", key));
    calcs.get_mut(b).unwrap().push_revision(Revision::new(
        "Parallel Key",
        serde_json::json!({ "torque": 120.0 }),
    ));
    let before = calcs.clone();

    let dir = std::env::temp_dir().join(format!("calc_records_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("calc.3dcadcraft");
    p.save(&path).unwrap();
    let q = Project::load(&path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let back = &q.document(asm).unwrap().calculations;
    assert_eq!(*back, before);
    assert_eq!(back.get(a).unwrap().owners.len(), 2);
    assert_eq!(back.get(b).unwrap().revisions.len(), 2);
    // A document without records writes nothing for them.
    assert!(q.document(shaft).unwrap().calculations.is_empty());
}

#[test]
fn a_record_is_out_of_date_when_the_component_changes() {
    let mut e = Element {
        command: "design.key".into(),
        values: vec![ElementValue {
            tab: 1,
            label: "Torque (N·m)".into(),
            num: Some(100.0),
            index: None,
            check: None,
        }],
        ..Element::default()
    };
    let now = |e: &Element| serde_json::to_value(e).unwrap();
    let rev = Revision::new("Parallel Key", now(&e));
    let rec = CalcRecord::new("design.key", "Key1", rev).owned_by(Owner::occurrence(3));
    assert_eq!(rec.state(Some(&now(&e))), RecordState::Ok);
    e.values[0].num = Some(150.0);
    assert_eq!(rec.state(Some(&now(&e))), RecordState::OutOfDate);
    assert_eq!(rec.state(None), RecordState::Missing);

    // The shaft: a changed section length makes its record out of date.
    let mut design = ShaftDesign::starter();
    let l = loads(design.length());
    let g = |d: &ShaftDesign| {
        serde_json::to_value(Generator::Shaft {
            design: d.clone(),
            loads: Some(l.clone()),
        })
        .unwrap()
    };
    let rec = CalcRecord::new(
        "design.shaft",
        "Shaft1",
        shaft_revision(&design, &l, g(&design)),
    )
    .owned_by(Owner::occurrence(1));
    assert_ne!(rec.state(Some(&g(&design))), RecordState::OutOfDate);
    design.sections[0].length += 5.0;
    assert_eq!(rec.state(Some(&g(&design))), RecordState::OutOfDate);
}
