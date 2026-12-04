//! Recognize Relationships (spec 7.7c): assemblies placed without relationships get Insert, Mate
//! and Flush where their parts touch, a minimal set per pair, and solving them moves nothing.

use cadcraft3d::assembly::recognize::{
    Options, Recognition, apply, keeps_places, recognize, recognize_among,
};
use cadcraft3d::assembly::tree::Linked;
use cadcraft3d::assembly::{ConstraintKind, GeomRef};
use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, DocumentId, Project};
use cadcraft3d::kernel::{Real, Transform3};
use cadcraft3d::part::primitive::add_primitive;
use cadcraft3d::part::{
    ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PartDocument, PlaneRef,
    PrimitiveFeature, PrimitiveKind, SketchPlacement,
};
use cadcraft3d::sketch::Point2;

fn xy() -> SketchPlacement {
    SketchPlacement::on_origin_plane(OriginPlane::XY)
}

fn on(face: &str) -> SketchPlacement {
    SketchPlacement {
        plane: PlaneRef::Face(face.into()),
        ..Default::default()
    }
}

fn p(x: Real, y: Real) -> Point2 {
    Point2::new(x, y)
}

/// A block `2a` × `2b` × `h` centred on the origin, its bottom at z = 0, with a hole of radius `r`
/// through it at the centre (none when `r` is 0).
fn block(a: Real, b: Real, h: Real, r: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, h);
    add_primitive(
        &mut part,
        PrimitiveKind::Box,
        xy(),
        &[p(0.0, 0.0), p(a, b)],
        f,
    )
    .unwrap();
    if r > 0.0 {
        let mut e = ExtrudeFeature::new(Vec::new(), h + 2.0);
        e.operation = Operation::Cut;
        e.direction = ExtentDirection::Flipped;
        add_primitive(
            &mut part,
            PrimitiveKind::Cylinder,
            on("Extrusion1:End"),
            &[p(0.0, 0.0), p(r, 0.0)],
            PrimitiveFeature::Extrude(e),
        )
        .unwrap();
    }
    part
}

/// A round pin of radius `r` from z = 0 to `h`.
fn pin(r: Real, h: Real) -> PartDocument {
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, h);
    add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        xy(),
        &[p(0.0, 0.0), p(r, 0.0)],
        f,
    )
    .unwrap();
    part
}

/// A bolt: a head of radius `rh` from z = 0 to `hh`, a shank of radius `r` from z = 0 down to `-l`.
fn bolt(rh: Real, hh: Real, r: Real, l: Real) -> PartDocument {
    let mut part = pin(rh, hh);
    let mut e = ExtrudeFeature::new(Vec::new(), l);
    e.operation = Operation::Join;
    add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        on("Extrusion1:Start"),
        &[p(0.0, 0.0), p(r, 0.0)],
        PrimitiveFeature::Extrude(e),
    )
    .unwrap();
    part
}

struct Built {
    project: Project,
    asm: AssemblyDocument,
    top: DocRef,
}

/// The parts placed at `(x, y, z)`, the first grounded when `ground`.
fn assembly(parts: Vec<(&str, PartDocument, [Real; 3])>, ground: bool) -> Built {
    let mut project = Project::new("t");
    let mut asm = AssemblyDocument::default();
    for (k, (name, part, [x, y, z])) in parts.into_iter().enumerate() {
        let id = project.add_document(name, DocumentData::Part(part));
        asm.place(
            DocRef::local(id),
            name,
            Transform3::translation(x, y, z),
            ground && k == 0,
        );
    }
    let top = DocRef::local(DocumentId::new_random());
    Built { project, asm, top }
}

fn found(b: &Built) -> Recognition {
    let r = recognize(
        &b.project,
        &Linked::new(),
        b.top,
        &b.asm,
        &Options::default(),
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    r
}

fn kinds(r: &Recognition) -> Vec<ConstraintKind> {
    r.proposals.iter().map(|p| p.constraint.kind).collect()
}

/// The proposals added to the assembly hold it where it stands.
fn holds(b: &Built, r: &Recognition) -> AssemblyDocument {
    let mut a = b.asm.clone();
    let ids = apply(&mut a, r, &[]);
    assert_eq!(ids.len(), r.proposals.len());
    keeps_places(&b.project, &Linked::new(), &a, 0.01).unwrap();
    a
}

#[test]
fn a_pin_in_a_plate_is_held_on_its_axis_and_flush_underneath() {
    // Plate 60 × 40 × 10 with a Ø8 hole; a Ø8 pin 30 long standing in it from the plate's bottom.
    let b = assembly(
        vec![
            ("Plate", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Pin", pin(4.0, 30.0), [0.0; 3]),
        ],
        true,
    );
    let r = found(&b);
    assert_eq!(
        kinds(&r),
        [ConstraintKind::Mate, ConstraintKind::Flush],
        "{r:?}"
    );
    assert!(matches!(r.proposals[0].constraint.a, GeomRef::Face { .. }));
    assert!(
        r.proposals[0].text.contains("Ø8"),
        "{}",
        r.proposals[0].text
    );
    // The turn about the axis stays free.
    assert_eq!(r.dof.len(), 1);
    assert_eq!(r.dof[0].1, 1, "{r:?}");
    assert_eq!(r.ground, None, "the plate is grounded already");
    holds(&b, &r);
}

#[test]
fn a_pin_standing_out_slides_in_its_hole() {
    let b = assembly(
        vec![
            ("Plate", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Pin", pin(4.0, 30.0), [0.0, 0.0, -7.0]),
        ],
        true,
    );
    let r = found(&b);
    assert_eq!(kinds(&r), [ConstraintKind::Mate], "{r:?}");
    assert_eq!(r.dof[0].1, 2, "a slide and a turn");
}

#[test]
fn a_bolt_and_two_plates_are_inserted() {
    // Two plates with Ø8 holes in line, the upper one 6 thick on the lower one 10 thick; a bolt
    // with a Ø14 head on the upper plate, its shank through both.
    let b = assembly(
        vec![
            ("Lower", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Upper", block(20.0, 20.0, 6.0, 4.0), [0.0, 0.0, 10.0]),
            ("Bolt", bolt(7.0, 5.0, 4.0, 16.0), [0.0, 0.0, 16.0]),
        ],
        true,
    );
    let r = found(&b);
    let between = |kind, x: u32, y: u32| {
        r.proposals
            .iter()
            .filter(|p| p.constraint.kind == kind && p.pair == [x, y])
            .count()
    };
    let (lower, upper, bolt) = (
        b.asm.occurrences[0].id,
        b.asm.occurrences[1].id,
        b.asm.occurrences[2].id,
    );
    assert_eq!(between(ConstraintKind::Insert, lower, upper), 1, "{r:?}");
    assert_eq!(between(ConstraintKind::Insert, upper, bolt), 1, "{r:?}");
    // The shank's rim in the hole's rim (Ø8), not the head's (Ø14).
    let bolt_insert = r
        .proposals
        .iter()
        .find(|p| p.pair == [upper, bolt])
        .unwrap();
    assert!(bolt_insert.text.ends_with("Ø8"), "{}", bolt_insert.text);
    // The shank also stands in the lower plate's hole and ends flush with it: both are left
    // out, the Insert already holds the bolt (no redundancy across pairs).
    assert_eq!(
        r.proposals.iter().filter(|p| p.pair[1] == bolt).count(),
        1,
        "{r:?}"
    );
    assert_eq!(r.dof, [(upper, 0), (bolt, 1)], "{r:?}");
    holds(&b, &r);
}

#[test]
fn stacked_blocks_flush_on_two_sides_are_fixed() {
    let b = assembly(
        vec![
            ("Base", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("Top", block(10.0, 10.0, 5.0, 0.0), [0.0, 0.0, 10.0]),
        ],
        false,
    );
    let r = found(&b);
    assert_eq!(
        r.ground,
        Some(b.asm.occurrences[0].id),
        "the first one is grounded"
    );
    let k = kinds(&r);
    assert_eq!(k[0], ConstraintKind::Mate, "{r:?}");
    assert!(k[1..].iter().all(|&x| x == ConstraintKind::Flush), "{r:?}");
    assert_eq!(k.len(), 3, "a Mate and two Flush: {r:?}");
    assert_eq!(r.dof[0].1, 0);
    let a = holds(&b, &r);
    assert!(a.occurrences[0].grounded);
}

#[test]
fn a_second_run_proposes_nothing_already_held() {
    let mut b = assembly(
        vec![
            ("Base", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("Top", block(10.0, 10.0, 5.0, 0.0), [0.0, 0.0, 10.0]),
        ],
        true,
    );
    let r = found(&b);
    b.asm = holds(&b, &r);
    let again = found(&b);
    assert!(again.proposals.is_empty(), "{again:?}");
    // Without one of the two Flush, only that freedom is proposed again.
    let last = b.asm.constraints.pop().unwrap();
    let again = found(&b);
    assert_eq!(again.proposals.len(), 1, "{again:?}");
    assert_eq!(again.proposals[0].constraint.kind, last.kind);
}

#[test]
fn only_the_selected_components_and_their_contacts() {
    // Base, a block on it and a block beside it; only the one on top is selected.
    let b = assembly(
        vec![
            ("Base", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("Top", block(10.0, 10.0, 5.0, 0.0), [0.0, 0.0, 10.0]),
            ("Side", block(5.0, 10.0, 10.0, 0.0), [15.0, 0.0, 0.0]),
        ],
        true,
    );
    let ids: Vec<u32> = b.asm.occurrences.iter().map(|o| o.id).collect();
    let all = found(&b);
    // Base with Side is among them.
    assert!(
        all.proposals
            .iter()
            .any(|p| p.pair.contains(&ids[0]) && p.pair.contains(&ids[2])),
        "{all:?}"
    );
    let r = recognize_among(
        &b.project,
        &Linked::new(),
        b.top,
        &b.asm,
        &Options::default(),
        &ids[1..2],
    );
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    assert!(
        r.proposals.iter().all(|p| p.pair.contains(&ids[1])),
        "{r:?}"
    );
    assert!(!r.proposals.is_empty());
    assert!(r.pairs < all.pairs, "Base with Side is left out: {r:?}");
    holds(&b, &r);
}

#[test]
fn blocks_apart_get_nothing() {
    let b = assembly(
        vec![
            ("A", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("B", block(10.0, 10.0, 10.0, 0.0), [0.0, 0.0, 10.5]),
        ],
        true,
    );
    let r = found(&b);
    assert!(r.proposals.is_empty(), "{r:?}");
    assert_eq!(r.pairs, 0);
}

#[test]
fn a_shaft_in_two_bearings_turns_and_slides() {
    // Two grounded bearing blocks with Ø20 bores, 60 apart; a Ø20 shaft 100 long through both.
    let mut b = assembly(
        vec![
            ("Bearing", block(15.0, 15.0, 10.0, 10.0), [0.0; 3]),
            ("Bearing", block(15.0, 15.0, 10.0, 10.0), [0.0, 0.0, 60.0]),
            ("Shaft", pin(10.0, 100.0), [0.0, 0.0, -20.0]),
        ],
        true,
    );
    b.asm.occurrences[1].grounded = true;
    let r = found(&b);
    // One axis Mate holds it; the second bearing's would be redundant.
    assert_eq!(kinds(&r), [ConstraintKind::Mate], "{r:?}");
    let shaft = b.asm.occurrences[2].id;
    assert_eq!(r.proposals[0].pair[1], shaft);
    assert_eq!(r.dof, [(shaft, 2)]);
    assert_eq!(r.pairs, 2);
    holds(&b, &r);
}

#[test]
fn a_step_assembly_is_recognized_after_import() {
    use cadcraft3d::assembly::import::step_project;
    use cadcraft3d::kernel::exact::{StepProduct, step_bodies, step_text};
    let mut plate = block(30.0, 20.0, 10.0, 4.0);
    let mut peg = pin(4.0, 30.0);
    plate.regenerate().unwrap();
    peg.regenerate().unwrap();
    let mut solids = plate.exact_bodies.0.clone();
    solids.extend(peg.exact_bodies.0.iter().cloned());
    let text = step_text(&solids, "Pair").unwrap();
    let mut read = step_bodies(&text, "Import1").unwrap();
    assert_eq!(read.bodies.len(), 2);
    let at = |z: Real| nalgebra::Matrix4::new_translation(&nalgebra::Vector3::new(0.0, 0.0, z));
    read.tree = vec![StepProduct {
        name: "Pair".into(),
        transform: nalgebra::Matrix4::identity(),
        bodies: Vec::new(),
        children: vec![
            StepProduct {
                name: "Plate".into(),
                transform: at(0.0),
                bodies: vec![0],
                children: Vec::new(),
            },
            StepProduct {
                name: "Pin".into(),
                transform: at(0.0),
                bodies: vec![1],
                children: Vec::new(),
            },
        ],
    }];
    let mut project = Project::new("x");
    let made = step_project(&read, &text, "pair.step", &mut project).unwrap();
    project.rebuild_unmeshed_parts();
    let ids: Vec<DocumentId> = project.documents().iter().map(|d| d.id).collect();
    for id in ids {
        if let Some(DocumentData::Part(p)) = project.document_mut(id).map(|d| &mut d.data) {
            p.regenerate().unwrap();
        }
    }
    let top = made.top.unwrap();
    let Some(DocumentData::Assembly(asm)) = project.document(top).map(|d| d.data.clone()) else {
        panic!("no assembly");
    };
    let b = Built {
        project,
        asm,
        top: DocRef::local(top),
    };
    let r = found(&b);
    assert_eq!(
        kinds(&r),
        [ConstraintKind::Mate, ConstraintKind::Flush],
        "{r:?}"
    );
    holds(&b, &r);
}

/// Inventor's `pair.iam`: a block 20 × 20 × 30 mated onto a plate 80 × 50 × 10.
#[test]
fn an_inventor_assembly_is_recognized_after_import() {
    if !cadcraft3d::part::inventor::AVAILABLE {
        return;
    }
    use cadcraft3d::assembly::import::step_project;
    use cadcraft3d::kernel::exact::step_bodies;
    let path =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/inventor/pair.iam");
    let bytes = std::fs::read(&path).unwrap();
    let text = cadcraft3d::part::inventor::step_text(&path, &bytes, None).unwrap();
    let read = step_bodies(&text, "Import1").unwrap();
    let mut project = Project::new("pair");
    let made = step_project(&read, &text, "pair.iam", &mut project).unwrap();
    let ids: Vec<DocumentId> = project.documents().iter().map(|d| d.id).collect();
    for id in ids {
        if let Some(DocumentData::Part(p)) = project.document_mut(id).map(|d| &mut d.data) {
            p.regenerate().unwrap();
        }
    }
    let top = made.top.unwrap();
    let Some(DocumentData::Assembly(asm)) = project.document(top).map(|d| d.data.clone()) else {
        panic!("no assembly");
    };
    let b = Built {
        project,
        asm,
        top: DocRef::local(top),
    };
    let r = found(&b);
    assert_eq!(r.pairs, 1, "{r:?}");
    assert_eq!(kinds(&r)[0], ConstraintKind::Mate, "{r:?}");
    holds(&b, &r);
}

/// Writes a sample assembly (no relationships, nothing grounded) to the file named by
/// `CADCRAFT3D_RECOGNIZE_OUT`, for a check in the app; nothing without it.
/// `CADCRAFT3D_RECOGNIZE_CASE`: `pin` (standing out of a plate), `blocks` (stacked, and one
/// beside), else a bolt through two plates.
#[test]
fn write_a_sample_for_the_app() {
    let Some(out) = std::env::var_os("CADCRAFT3D_RECOGNIZE_OUT") else {
        return;
    };
    let case = std::env::var("CADCRAFT3D_RECOGNIZE_CASE").unwrap_or_default();
    let parts = match case.as_str() {
        "pin" => vec![
            ("Plate", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Pin", pin(4.0, 30.0), [0.0, 0.0, -7.0]),
        ],
        "blocks" => vec![
            ("Base", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("Top", block(10.0, 10.0, 5.0, 0.0), [0.0, 0.0, 10.0]),
            ("Side", block(5.0, 10.0, 10.0, 0.0), [15.0, 0.0, 0.0]),
        ],
        "tangent" => vec![
            ("Plate", block(30.0, 20.0, 10.0, 0.0), [0.0; 3]),
            ("A", pin(5.0, 20.0), [0.0, 0.0, 10.0]),
            ("B", pin(5.0, 20.0), [10.0, 0.0, 10.0]),
            ("Roller", pin(5.0, 40.0), [0.0; 3]),
        ],
        _ => vec![
            ("Lower", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Upper", block(20.0, 20.0, 6.0, 4.0), [0.0, 0.0, 10.0]),
            ("Bolt", bolt(7.0, 5.0, 4.0, 16.0), [0.0, 0.0, 16.0]),
        ],
    };
    let roller = case == "tangent";
    let mut b = assembly(parts, false);
    if roller {
        b.asm.occurrences[3].transform = Transform3::new(
            cadcraft3d::kernel::Vector3::new(-20.0, -12.0, 15.0),
            cadcraft3d::kernel::Vector3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0),
        );
    }
    b.project
        .add_document("Assembly", DocumentData::Assembly(b.asm.clone()));
    b.project.save(std::path::Path::new(&out)).unwrap();
}

#[test]
fn a_roller_lying_on_a_plate_is_tangent_to_it() {
    // Plate 60 × 40 × 10; a Ø10 roller 40 long lying on it along x.
    let mut b = assembly(
        vec![
            ("Plate", block(30.0, 20.0, 10.0, 0.0), [0.0; 3]),
            ("Roller", pin(5.0, 40.0), [0.0; 3]),
        ],
        true,
    );
    b.asm.occurrences[1].transform = Transform3::new(
        cadcraft3d::kernel::Vector3::new(-20.0, 0.0, 15.0),
        cadcraft3d::kernel::Vector3::new(0.0, std::f64::consts::FRAC_PI_2, 0.0),
    );
    let r = found(&b);
    assert_eq!(kinds(&r), [ConstraintKind::Tangent], "{r:?}");
    // On the plate it still rolls, slides both ways and turns about the plate's normal.
    assert_eq!(r.dof[0].1, 4, "{r:?}");
    holds(&b, &r);
    // Off the plate's edge (its line beyond the plate) it is not tangent.
    b.asm.occurrences[1].transform.translation.vector.x = 40.0;
    assert!(found(&b).proposals.is_empty());
}

#[test]
fn equal_pins_side_by_side_are_tangent_only_where_it_holds_more() {
    // Two Ø10 pins standing on a plate, touching each other.
    let b = assembly(
        vec![
            ("Plate", block(30.0, 20.0, 10.0, 0.0), [0.0; 3]),
            ("A", pin(5.0, 20.0), [0.0, 0.0, 10.0]),
            ("B", pin(5.0, 20.0), [10.0, 0.0, 10.0]),
        ],
        true,
    );
    let ids: Vec<u32> = b.asm.occurrences.iter().map(|o| o.id).collect();
    let r = found(&b);
    let of_b: Vec<ConstraintKind> = r
        .proposals
        .iter()
        .filter(|p| p.pair[1] == ids[2])
        .map(|p| p.constraint.kind)
        .collect();
    // B: on the plate (Mate), beside A (Tangent); flush tops with A would hold nothing more.
    assert_eq!(
        of_b,
        [ConstraintKind::Mate, ConstraintKind::Tangent],
        "{r:?}"
    );
    assert!(
        !r.proposals
            .iter()
            .any(|p| p.constraint.kind == ConstraintKind::Flush && p.pair.contains(&ids[1])),
        "{r:?}"
    );
    let dof_b = r.dof.iter().find(|d| d.0 == ids[2]).unwrap().1;
    assert_eq!(dof_b, 2, "turns about its axis and rolls round A: {r:?}");
    holds(&b, &r);
}

/// A grid of 150 blocks side by side, a pin through each: 300 components.
fn grid() -> Built {
    let mut project = Project::new("grid");
    let block_id = project.add_document("Block", DocumentData::Part(block(10.0, 10.0, 10.0, 2.0)));
    let pin_id = project.add_document("Pin", DocumentData::Part(pin(2.0, 30.0)));
    let mut asm = AssemblyDocument::default();
    for i in 0..15 {
        for j in 0..10 {
            let (x, y) = (20.0 * i as Real, 20.0 * j as Real);
            let t = |z| Transform3::translation(x, y, z);
            asm.place(DocRef::local(block_id), "Block", t(0.0), i == 0 && j == 0);
            asm.place(DocRef::local(pin_id), "Pin", t(-10.0), false);
        }
    }
    let top = DocRef::local(DocumentId::new_random());
    Built { project, asm, top }
}

#[test]
fn a_grid_of_300_components_is_recognized() {
    let b = grid();
    let t = std::time::Instant::now();
    let r = found(&b);
    let ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "Find on 300 components: {ms:.0} ms, {} proposals, {} pairs",
        r.proposals.len(),
        r.pairs
    );
    // Every pin held in its block's hole; every component but the grounded one related.
    let pins: Vec<u32> = b
        .asm
        .occurrences
        .iter()
        .filter(|o| o.name.starts_with("Pin"))
        .map(|o| o.id)
        .collect();
    for p in &pins {
        assert!(
            r.proposals
                .iter()
                .any(|x| x.pair[1] == *p && x.text.contains(" in ")),
            "pin {p}: {r:?}"
        );
    }
    assert_eq!(r.dof.len(), 299);
}

/// `sets` bolted joints (lower plate, upper plate, bolt, nut) written as one STEP assembly and
/// imported: curved parts meshed as the importer meshes them, one document per product.
fn bolted_step(sets: usize) -> Built {
    use cadcraft3d::assembly::import::step_project;
    use cadcraft3d::kernel::exact::{StepProduct, step_bodies, step_text};
    let mut parts = [
        block(20.0, 20.0, 10.0, 4.0),
        block(20.0, 20.0, 6.0, 4.0),
        bolt(7.0, 5.0, 4.0, 21.0),
        block(7.0, 7.0, 5.0, 4.0),
    ];
    let mut solids = Vec::new();
    for p in &mut parts {
        p.regenerate().unwrap();
        solids.extend(p.exact_bodies.0.iter().cloned());
    }
    assert_eq!(solids.len(), 4);
    let text = step_text(&solids, "Bolted").unwrap();
    let mut read = step_bodies(&text, "Import1").unwrap();
    let at = |x: Real, y: Real, z: Real| {
        nalgebra::Matrix4::new_translation(&nalgebra::Vector3::new(x, y, z))
    };
    let mut children = Vec::new();
    for k in 0..sets {
        let (x, y) = (100.0 * (k % 10) as Real, 100.0 * (k / 10) as Real);
        for (b, (name, z)) in [
            ("Lower", 0.0),
            ("Upper", 10.0),
            ("Bolt", 16.0),
            ("Nut", -5.0),
        ]
        .into_iter()
        .enumerate()
        {
            children.push(StepProduct {
                name: format!("{name}{k}"),
                transform: at(x, y, z),
                bodies: vec![b],
                children: Vec::new(),
            });
        }
    }
    read.tree = vec![StepProduct {
        name: "Bolted".into(),
        transform: nalgebra::Matrix4::identity(),
        bodies: Vec::new(),
        children,
    }];
    let mut project = Project::new("bolted");
    let made = step_project(&read, &text, "bolted.step", &mut project).unwrap();
    project.rebuild_unmeshed_parts();
    let top = made.top.unwrap();
    let Some(DocumentData::Assembly(asm)) = project.document(top).map(|d| d.data.clone()) else {
        panic!("no assembly");
    };
    Built {
        project,
        asm,
        top: DocRef::local(top),
    }
}

#[test]
fn a_step_import_of_240_bolted_components_is_recognized() {
    let b = bolted_step(60);
    assert_eq!(b.asm.occurrences.len(), 240);
    let t = std::time::Instant::now();
    let r = found(&b);
    let ms = t.elapsed().as_secs_f64() * 1e3;
    eprintln!(
        "Find on 240 imported components: {ms:.0} ms, {} proposals, {} pairs",
        r.proposals.len(),
        r.pairs
    );
    // Every bolt inserted into its plate.
    let bolts = b
        .asm
        .occurrences
        .iter()
        .filter(|o| o.name.starts_with("Bolt"));
    for o in bolts {
        assert!(
            r.proposals
                .iter()
                .any(|p| p.pair[1] == o.id && p.constraint.kind == ConstraintKind::Insert),
            "{}: {r:?}",
            o.name
        );
    }
}

fn found_with(b: &Built, o: Options) -> Recognition {
    let r = recognize(&b.project, &Linked::new(), b.top, &b.asm, &o);
    assert!(r.warnings.is_empty(), "{:?}", r.warnings);
    r
}

fn joints() -> Options {
    Options {
        joints: true,
        ..Options::default()
    }
}

#[test]
fn joints_instead_a_bolt_turns_in_its_plates() {
    let b = assembly(
        vec![
            ("Lower", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Upper", block(20.0, 20.0, 6.0, 4.0), [0.0, 0.0, 10.0]),
            ("Bolt", bolt(7.0, 5.0, 4.0, 16.0), [0.0, 0.0, 16.0]),
        ],
        true,
    );
    let r = found_with(&b, joints());
    // One Rotational joint per pair (the Insert's rims), nothing more: each turns about the axis.
    assert_eq!(
        kinds(&r),
        [ConstraintKind::Rotational, ConstraintKind::Rotational],
        "{r:?}"
    );
    assert!(r.dof.iter().all(|d| d.1 == 1), "{r:?}");
    holds(&b, &r);
}

#[test]
fn joints_instead_a_pin_standing_out_is_cylindrical() {
    let b = assembly(
        vec![
            ("Plate", block(30.0, 20.0, 10.0, 4.0), [0.0; 3]),
            ("Pin", pin(4.0, 30.0), [0.0, 0.0, -7.0]),
        ],
        true,
    );
    let r = found_with(&b, joints());
    assert_eq!(kinds(&r), [ConstraintKind::Cylindrical], "{r:?}");
    assert_eq!(r.dof[0].1, 2);
    holds(&b, &r);
}

#[test]
fn joints_instead_blocks_that_only_touch_are_planar() {
    let b = assembly(
        vec![
            ("Base", block(10.0, 10.0, 10.0, 0.0), [0.0; 3]),
            ("Top", block(10.0, 10.0, 5.0, 0.0), [0.0, 0.0, 10.0]),
        ],
        true,
    );
    let r = found_with(&b, joints());
    // No Flush among joints: the block slides and turns on the base.
    assert_eq!(kinds(&r), [ConstraintKind::Planar], "{r:?}");
    assert_eq!(r.dof[0].1, 3);
    holds(&b, &r);
}
