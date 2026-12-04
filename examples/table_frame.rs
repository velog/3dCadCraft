//! A table to try Frame Analysis on: a skeleton box (1200 × 800 × 750) and a frame
//! subassembly of 40x40x3 SHS members on the four top edges and the four legs (the
//! vertical edges), steel S235.
//!
//! `cargo run --example table_frame -- table.3dcadcraft`

use cadcraft3d::assembly::frame::{self, Corners, InsertOptions, Layout, Orientation, Skeleton};
use cadcraft3d::assembly::frame_sub::{self, Target};
use cadcraft3d::assembly::relation::GeomRef;
use cadcraft3d::assembly::tree::Linked;
use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
use cadcraft3d::kernel::{Real, Transform3};
use cadcraft3d::part::frame::Library;
use cadcraft3d::part::{EdgeRef, PartDocument};

fn edge(hint: [Real; 3], f0: &str, f1: &str) -> Skeleton {
    Skeleton::Edge(GeomRef::Edge {
        occurrence: 1,
        sub: Vec::new(),
        edge: EdgeRef {
            faces: [format!("Box1:{f0}"), format!("Box1:{f1}")],
            hint,
        },
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "table_frame.3dcadcraft".into());
    let (x, y, z) = (1200.0, 800.0, 750.0);
    let mut p = Project::new("Table");
    let sk = PartDocument::with_box("Box1", [x, y, z])?;
    let sk = p.add_document("Skeleton", DocumentData::Part(sk));
    let mut a = AssemblyDocument::default();
    a.place(
        DocRef::local(sk),
        "Skeleton:1",
        Transform3::identity(),
        true,
    );
    let top = p.add_document("Table", DocumentData::Assembly(a));
    let linked = Linked::new();
    let (frame, doc) = frame_sub::new_frame_assembly(&mut p, top, "Frame0001")?;
    let t = Target {
        top,
        frame,
        doc,
        skeleton: "Skeleton0001",
    };
    let h = z / 2.0;
    let lines = [
        edge([x / 2.0, 0.0, z], "Front", "Top"),
        edge([x, y / 2.0, z], "Right", "Top"),
        edge([x / 2.0, y, z], "Back", "Top"),
        edge([0.0, y / 2.0, z], "Left", "Top"),
        edge([0.0, 0.0, h], "Front", "Left"),
        edge([x, 0.0, h], "Front", "Right"),
        edge([x, y, h], "Back", "Right"),
        edge([0.0, y, h], "Back", "Left"),
    ];
    let down: Vec<Skeleton> = lines
        .iter()
        .map(|s| frame_sub::skeleton_down(&mut p, &linked, t, s))
        .collect::<Result<_, _>>()?;
    let o = InsertOptions {
        family: "Square hollow section (EN 10219)".into(),
        size: "40x40x3".into(),
        material: Some("Steel S235".into()),
        orientation: Orientation::default(),
        corners: Corners::default(),
        layout: Layout::default(),
        appearance: None,
        appearance_to_part: false,
    };
    frame::insert(&mut p, &linked, doc, &down, &o, Library::builtin(), None)?;
    p.save(std::path::Path::new(&out))?;
    println!("{out}");
    Ok(())
}
