//! A stack of plates with holes, to try picking in an assembly: the face nearest the eye
//! is what a Mate lights and takes, the faces behind it only through Select Other (rest
//! still, or press Right / Down), and the plates' edges stay pickable.
//!
//! `cargo run --example plate_stack -- out.3dcadcraft`

use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
use cadcraft3d::kernel::{Real, Transform3, Vector3};
use cadcraft3d::part::{
    ExtrudeFeature, OriginPlane, PartDocument, ProfileRef, SketchOptions, SketchPlacement,
};
use cadcraft3d::sketch::Point2;

/// A plate `w` × `d` × `t` with a hole of radius `r` in its middle.
fn plate(w: Real, d: Real, t: Real, r: Real) -> Result<PartDocument, Box<dyn std::error::Error>> {
    let mut part = PartDocument::default();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = part.create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)?;
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(w, d))?;
    sk.add_circle(Point2::new(w / 2.0, d / 2.0), r)?;
    let regions = part.sketches[i].sketch.regions();
    // The plate round the hole (not the disc inside it).
    let outer = regions
        .iter()
        .find(|r| !r.holes.is_empty())
        .ok_or("no plate region")?;
    part.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(outer, outer.interior_point())], t),
    )?;
    Ok(part)
}

fn at(x: Real, y: Real, z: Real) -> Transform3 {
    Transform3::new(Vector3::new(x, y, z), Vector3::zeros())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "plate_stack.3dcadcraft".into());
    let mut project = Project::new("Plate stack");
    let big = project.add_document("Plate", DocumentData::Part(plate(120.0, 80.0, 8.0, 6.0)?));
    let small = project.add_document("Cover", DocumentData::Part(plate(80.0, 60.0, 5.0, 6.0)?));
    let mut a = AssemblyDocument::default();
    a.place(DocRef::local(big), "Plate", at(0.0, 0.0, 0.0), true);
    a.place(DocRef::local(big), "Plate", at(0.0, 0.0, 10.0), false);
    a.place(DocRef::local(big), "Plate", at(0.0, 0.0, 20.0), false);
    a.place(DocRef::local(small), "Cover", at(20.0, 10.0, 30.0), false);
    project.add_document("Assembly", DocumentData::Assembly(a));
    project.save(std::path::Path::new(&path))?;
    println!("saved {path}");
    Ok(())
}
