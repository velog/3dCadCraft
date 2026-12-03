//! Inventor files through File → Open / Import (spec 7.7a §6a): `.ipt` parts and `.iam`
//! assemblies restated as STEP and read by our STEP import. The expected numbers are those the
//! same models give through a STEP file of them (`tests/data/inventor/`: a 60 × 40 × 20 box; an
//! 80 × 50 × 20 block with a revolved boss Ø30 × 15, a Ø8 hole through it and four r5 rounds; a
//! loft from a 40 × 40 square to a Ø30 circle 40 mm above it; a plate 80 × 50 × 10 and a block
//! 20 × 20 × 30 mated onto it (`pair.iam`); `pair.iam` turned 90° about Z and moved 100 mm along
//! X, with the box 20 mm below the origin (`top.iam`)).

use std::path::{Path, PathBuf};

use cadcraft3d::assembly::import::{is_assembly, step_project};
use cadcraft3d::document::{DocRef, DocumentData, Project};
use cadcraft3d::kernel::Real;
use cadcraft3d::kernel::exact::{bounds, step_bodies};
use cadcraft3d::part::import::{ImportOp, SourceKind, source_text};
use cadcraft3d::part::inventor::notes;
use cadcraft3d::part::{BodyOp, BodyOpFeature, PartDocument};

/// Whether this build reads Inventor files (feature `inventor` of the core, on by default).
fn on() -> bool {
    cadcraft3d::part::inventor::AVAILABLE
}

fn data(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/inventor")
        .join(name)
}

fn text_of(name: &str) -> String {
    let p = data(name);
    let bytes = std::fs::read(&p).unwrap();
    source_text(&p, &bytes, 1.0).unwrap()
}

/// The part an Import of `name` makes: its solids' volumes and face counts.
fn imported(name: &str) -> (PartDocument, Vec<(Real, usize)>) {
    let text = text_of(name);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        name,
        text.as_str(),
    ))))
    .unwrap();
    let r = step_bodies(&text, "Import1").unwrap();
    let solids = r
        .bodies
        .iter()
        .map(|b| {
            (
                b.solid.volume_at(1e-3).unwrap(),
                cadcraft3d::kernel::exact::surface_ops::face_count(&b.solid),
            )
        })
        .collect();
    (p, solids)
}

#[test]
fn inventor_extensions_are_import_files() {
    assert_eq!(
        SourceKind::of(Path::new("a.IPT")),
        Some(SourceKind::Inventor)
    );
    assert_eq!(
        SourceKind::of(Path::new("a.iam")),
        Some(SourceKind::Inventor)
    );
}

#[test]
fn a_box_part_is_its_stored_body() {
    if !on() {
        return;
    }
    let (p, solids) = imported("box.ipt");
    assert_eq!(solids.len(), 1);
    let (v, faces) = solids[0];
    assert_eq!(faces, 6);
    assert!((v - 48000.0).abs() < 0.05, "{v}");
    assert_eq!(p.exact_bodies.0.len(), 1);
    assert!(!p.exact_bodies.0[0].is_open(), "a closed solid");
    assert!(notes(&text_of("box.ipt")).is_empty());
}

#[test]
fn hole_fillets_and_a_revolved_boss_keep_their_faces() {
    if !on() {
        return;
    }
    let (_, solids) = imported("features.ipt");
    assert_eq!(solids.len(), 1);
    let (v, faces) = solids[0];
    // 7 planes and 6 cylinders (the hole, the boss, the four rounds), as through STEP.
    assert_eq!(faces, 13);
    assert!((v - 89168.4).abs() < 0.5, "{v}");
}

#[test]
fn a_loft_brings_its_spline_faces() {
    if !on() {
        return;
    }
    let (_, solids) = imported("loft.ipt");
    assert_eq!(solids.len(), 1);
    let (v, faces) = solids[0];
    assert_eq!(faces, 6);
    // Through STEP: 45162.0.
    assert!((v - 45162.0).abs() < 0.0005 * 45162.0, "{v}");
}

fn occurrence_places(
    p: &Project,
    top: cadcraft3d::document::DocumentId,
) -> Vec<(String, [Real; 3])> {
    let Some(DocumentData::Assembly(a)) = p.document(top).map(|d| &d.data) else {
        panic!("no assembly");
    };
    a.occurrences
        .iter()
        .map(|o| {
            let t = o.transform.translation.vector;
            (o.name.clone(), [t.x, t.y, t.z])
        })
        .collect()
}

#[test]
fn an_assembly_brings_its_tree_and_placements() {
    if !on() {
        return;
    }
    let text = text_of("pair.iam");
    assert!(notes(&text).is_empty(), "{:?}", notes(&text));
    let r = step_bodies(&text, "Import1").unwrap();
    assert!(is_assembly(&r));
    assert_eq!(r.bodies.len(), 2);
    let v: Real = r
        .bodies
        .iter()
        .map(|b| b.solid.volume_at(1e-3).unwrap())
        .sum();
    assert!((v - 52000.0).abs() < 0.05, "{v}");
    let mut p = Project::new("pair");
    let out = step_project(&r, &text, "pair.iam", &mut p).unwrap();
    assert_eq!((out.parts, out.assemblies, out.occurrences), (2, 1, 2));
    let places = occurrence_places(&p, out.top.unwrap());
    let block = places.iter().find(|(n, _)| n.starts_with("block")).unwrap();
    // The Mate's solved place: on the plate's top.
    assert!((block.1[2] - 10.0).abs() < 1e-9, "{places:?}");
}

#[test]
fn a_subassembly_is_its_own_document() {
    if !on() {
        return;
    }
    let text = text_of("top.iam");
    let r = step_bodies(&text, "Import1").unwrap();
    assert_eq!(r.bodies.len(), 3);
    let mut p = Project::new("top");
    let out = step_project(&r, &text, "top.iam", &mut p).unwrap();
    // plate, block, box; top and pair.
    assert_eq!((out.parts, out.assemblies, out.occurrences), (3, 2, 4));
    let places = occurrence_places(&p, out.top.unwrap());
    let pair = places.iter().find(|(n, _)| n.starts_with("pair")).unwrap();
    let boxed = places.iter().find(|(n, _)| n.starts_with("box")).unwrap();
    assert!((pair.1[0] - 100.0).abs() < 1e-9, "{places:?}");
    assert!((boxed.1[2] + 20.0).abs() < 1e-9, "{places:?}");
    // Every body of the tree, placed: the block turned with its subassembly.
    let world: Vec<_> = r.bodies.iter().filter_map(|b| bounds(&b.solid)).collect();
    assert!(
        // (The boxes are padded a little.)
        world.iter().any(|(lo, hi)| (lo.x - 80.0).abs() < 1.0
            && (hi.x - 100.0).abs() < 1.0
            && (hi.y - 20.0).abs() < 1.0
            && (hi.z - 40.0).abs() < 1.0),
        "{world:?}"
    );
}

#[test]
fn not_an_inventor_file_is_an_error_not_a_panic() {
    if !on() {
        return;
    }
    assert!(source_text(Path::new("x.ipt"), b"not an inventor file", 1.0).is_err());
    assert!(source_text(Path::new("x.iam"), b"", 1.0).is_err());
    let mut junk = std::fs::read(data("box.ipt")).unwrap();
    for (k, b) in junk.iter_mut().enumerate().skip(2048) {
        if k % 7 == 0 {
            *b ^= 0x5a;
        }
    }
    // A damaged file is an error or a note, never a crash.
    let _ = source_text(Path::new("damaged.ipt"), &junk, 1.0);
}

#[test]
fn a_part_brings_its_properties_and_colour() {
    if !on() {
        return;
    }
    use cadcraft3d::document::iprops::{IProperties, PropValue};
    let text = text_of("props.ipt");
    let mut props = IProperties::default();
    let n = cadcraft3d::part::inventor::apply_top(&text, &mut props);
    assert!(n >= 20, "{n}: {props:?}");
    let std = |k: &str| props.standard.get(k).map(String::as_str);
    assert_eq!(std("part_number"), Some("PN-100"));
    assert_eq!(std("description"), Some("Test plate"));
    assert_eq!(std("revision"), Some("B"));
    assert_eq!(std("title"), Some("Probe plate"));
    assert_eq!(std("author"), Some("Tester"));
    assert_eq!(std("company"), Some("Probe Co"));
    assert_eq!(std("designer"), Some("Designer D"));
    assert_eq!(std("engineer"), Some("Engineer E"));
    assert_eq!(std("project"), Some("Probe"));
    assert_eq!(std("stock_number"), Some("SN-7"));
    assert_eq!(std("vendor"), Some("Vendor V"));
    assert_eq!(std("cost_center"), Some("CC-1"));
    assert_eq!(std("authority"), Some("Authority A"));
    assert_eq!(std("web_link"), Some("https://example.org/p"));
    assert_eq!(std("checked_by"), Some("Checker C"));
    let custom = |k: &str| {
        props
            .custom
            .iter()
            .find(|c| c.name == k)
            .map(|c| c.value.clone())
    };
    assert_eq!(custom("Finish"), Some(PropValue::Text("Anodised".into())));
    assert_eq!(custom("Weight class"), Some(PropValue::Number(3.5)));
    assert_eq!(custom("Painted"), Some(PropValue::YesNo(true)));
    let r = step_bodies(&text, "Import1").unwrap();
    assert_eq!(r.bodies.len(), 1);
    let c = r.bodies[0].color.unwrap();
    // The part's appearance (a blue of diffuse 76, 76, 250).
    let want = [76.0 / 255.0, 76.0 / 255.0, 250.0 / 255.0];
    assert!((0..3).all(|k| (c[k] - want[k]).abs() < 0.01), "{c:?}");
    // Its top face has a red of its own: it comes in as that face's colour.
    assert!(
        !notes(&text)
            .iter()
            .any(|n| n.contains("appearance of their own")),
        "{:?}",
        notes(&text)
    );
    let faces = &r.bodies[0].face_colors;
    assert_eq!(faces.len(), 1, "{faces:?}");
    let (p, _) = imported("props.ipt");
    assert_eq!(p.looks.faces.len(), 1, "{:?}", p.looks.faces);
    // The top (z = 10 mm).
    assert!(
        (p.looks.faces[0].hint[2] - 10.0).abs() < 1e-6,
        "{:?}",
        p.looks.faces
    );
}

/// The material and face colours of `mat.ipt` (a 30 × 20 × 10 box of Aluminum 6061, its top face
/// green) and the occurrences of `vis.iam` (three of it: the first grounded, the second hidden,
/// the third suppressed).
#[test]
fn a_part_brings_its_material_and_face_colour() {
    if !on() {
        return;
    }
    use cadcraft3d::document::iprops::{IProperties, PropValue};
    let text = text_of("mat.ipt");
    let mut props = IProperties::default();
    cadcraft3d::part::inventor::apply_top(&text, &mut props);
    let material = props.custom.iter().find(|c| c.name == "Material");
    assert_eq!(
        material.map(|c| c.value.clone()),
        Some(PropValue::Text("Aluminum 6061".into()))
    );
    let (mut p, solids) = imported("mat.ipt");
    assert_eq!(solids.len(), 1);
    assert!((solids[0].0 - 6000.0).abs() < 1e-3, "{solids:?}");
    let m = cadcraft3d::part::inventor::apply_material(
        &mut p,
        &props,
        cadcraft3d::materials::builtin(),
    );
    assert_eq!(m.as_deref(), Some("Aluminium 6061-T6"));
    assert_eq!(p.material.as_deref(), Some("Aluminium 6061-T6"));
    // The green top face (diffuse 76, 250, 76) is a face appearance of the part.
    assert_eq!(p.looks.faces.len(), 1, "{:?}", p.looks.faces);
    let f = &p.looks.faces[0];
    assert!((f.hint[2] - 10.0).abs() < 1e-6, "{f:?}");
    // Diffuse 76, 250, 76 (the asset stores it to a hundredth: 77 after rounding is as good).
    let a = p
        .looks
        .appearances
        .iter()
        .find(|a| a.name == f.appearance)
        .unwrap();
    let want = [76, 250, 76];
    assert!(
        (0..3).all(|k| (i32::from(a.color[k]) - want[k]).abs() <= 2),
        "{a:?}"
    );
}

#[test]
fn hidden_and_suppressed_occurrences_come_in_so() {
    if !on() {
        return;
    }
    let text = text_of("vis.iam");
    let r = step_bodies(&text, "Import1").unwrap();
    let mut p = Project::new("vis");
    let out = step_project(&r, &text, "vis.iam", &mut p).unwrap();
    cadcraft3d::part::inventor::apply(&text, &mut p, &out.documents);
    let Some(DocumentData::Assembly(a)) = p.document(out.top.unwrap()).map(|d| &d.data) else {
        panic!("no assembly");
    };
    let flags: Vec<(bool, bool, bool)> = a
        .occurrences
        .iter()
        .map(|o| (o.grounded, o.visible, o.suppressed))
        .collect();
    assert_eq!(
        flags,
        vec![
            (true, true, false),
            (false, false, false),
            (false, true, true)
        ]
    );
    // The part: its material from the library, its green face kept in the assembly's copy.
    let Some(DocumentData::Part(part)) = out
        .documents
        .iter()
        .find(|(_, n)| n == "mat")
        .and_then(|(id, _)| p.document(*id))
        .map(|d| &d.data)
    else {
        panic!("no part");
    };
    assert_eq!(part.material.as_deref(), Some("Aluminium 6061-T6"));
    assert_eq!(part.looks.faces.len(), 1, "{:?}", part.looks.faces);
}

#[test]
fn a_part_hidden_inside_a_subassembly_comes_in_hidden() {
    if !on() {
        return;
    }
    // nest.iam: nsub (two boxes) and a box; the top's view hides nsub's second box.
    let text = text_of("nest.iam");
    let r = step_bodies(&text, "Import1").unwrap();
    let mut p = Project::new("nest");
    let out = step_project(&r, &text, "nest.iam", &mut p).unwrap();
    cadcraft3d::part::inventor::apply(&text, &mut p, &out.documents);
    let top = DocRef::local(out.top.unwrap());
    let Some(DocumentData::Assembly(a)) = p.document(top.document).map(|d| &d.data) else {
        panic!("no assembly");
    };
    let holder = a
        .occurrences
        .iter()
        .find(|o| !o.hidden_inside.is_empty())
        .expect("the subassembly's occurrence hides a part");
    let DocumentData::Assembly(sub) = &p.document(holder.component.document).unwrap().data else {
        panic!("not a subassembly");
    };
    assert_eq!(holder.hidden_inside, vec![vec![sub.occurrences[1].id]]);
    // The subassembly itself still shows both; the top shows two of the three boxes.
    assert!(sub.occurrences.iter().all(|o| o.visible));
    let linked = cadcraft3d::assembly::tree::Linked::new();
    let shown = cadcraft3d::assembly::tree::leaves(&p, &linked, top, a);
    assert_eq!(
        shown.len(),
        2,
        "{:?}",
        shown.iter().map(|l| &l.path).collect::<Vec<_>>()
    );
}

#[test]
fn occurrences_keep_inventors_grounded_and_visible_flags() {
    if !on() {
        return;
    }
    let text = text_of("flags.iam");
    let r = step_bodies(&text, "Import1").unwrap();
    let mut p = Project::new("flags");
    let out = step_project(&r, &text, "flags.iam", &mut p).unwrap();
    cadcraft3d::part::inventor::apply(&text, &mut p, &out.documents);
    let Some(DocumentData::Assembly(a)) = p.document(out.top.unwrap()).map(|d| &d.data) else {
        panic!("no assembly");
    };
    let flags: Vec<(bool, bool)> = a
        .occurrences
        .iter()
        .map(|o| (o.grounded, o.visible))
        .collect();
    // The first free, the second grounded, the third hidden (in the active view representation).
    assert_eq!(flags, vec![(false, true), (true, true), (false, false)]);
    // The part's properties reach its document.
    let part = out
        .documents
        .iter()
        .find(|(_, n)| n == "props")
        .and_then(|(id, _)| p.document(*id))
        .unwrap();
    assert_eq!(
        part.properties
            .standard
            .get("part_number")
            .map(String::as_str),
        Some("PN-100")
    );
}
