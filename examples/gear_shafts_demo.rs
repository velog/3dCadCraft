//! An assembly to try Spur Gears on picked shafts (spec 6.2-design-calculators
//! §3.4, §3.4b): a grounded base plate with two parallel Ø20 shafts 63 mm apart
//! standing along Z, grounded.
//!
//! `cargo run --example gear_shafts_demo -- out.3dcadcraft`

use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
use cadcraft3d::kernel::{Transform3, Vector3};
use cadcraft3d::part::{
    ExtrudeFeature, OriginPlane, PartDocument, ProfileRef, SketchOptions, SketchPlacement,
};
use cadcraft3d::sketch::Point2;

fn shaft() -> Result<PartDocument, Box<dyn std::error::Error>> {
    let mut part = PartDocument::default();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = part.create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)?;
    part.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 10.0)?;
    let regions = part.sketches[i].sketch.regions();
    part.add_extrude(
        i,
        ExtrudeFeature::new(
            vec![ProfileRef::of(&regions[0], regions[0].interior_point())],
            80.0,
        ),
    )?;
    Ok(part)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "gear_shafts_demo.3dcadcraft".into());
    let mut project = Project::new("Gear shafts");
    let mut plate = PartDocument::with_box("Box1", [140.0, 60.0, 8.0])?;
    plate.regenerate()?;
    let plate = project.add_document("Plate", DocumentData::Part(plate));
    let mut s = shaft()?;
    s.regenerate()?;
    let s = project.add_document("Shaft", DocumentData::Part(s));
    let at = |x: f64, y: f64, z: f64| Transform3::new(Vector3::new(x, y, z), Vector3::zeros());
    let mut a = AssemblyDocument::default();
    a.place(DocRef::local(plate), "Plate", at(-40.0, -30.0, -8.0), true);
    a.place(DocRef::local(s), "Shaft", at(0.0, 0.0, 0.0), true);
    a.place(DocRef::local(s), "Shaft", at(63.0, 0.0, 0.0), true);
    project.add_document("Assembly", DocumentData::Assembly(a));
    project.save(std::path::Path::new(&path))?;
    println!("saved {path}");
    Ok(())
}
