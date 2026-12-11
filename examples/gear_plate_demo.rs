//! An assembly to try Spur Gears on the holes of a plate (spec
//! 6.2-design-calculators §3.4): a grounded 160 × 80 × 10 plate with two
//! Ø20 through holes on the X axis, `distance` apart (default 60 mm, the
//! default pair's centre distance; any other value puts the holes off it).
//!
//! `cargo run --example gear_plate_demo -- out.3dcadcraft [distance]`

use cadcraft3d::document::{AssemblyDocument, DocRef, DocumentData, Project};
use cadcraft3d::kernel::Transform3;
use cadcraft3d::part::{
    ExtrudeFeature, OriginPlane, PartDocument, ProfileRef, SketchOptions, SketchPlacement,
};
use cadcraft3d::sketch::Point2;

/// The plate: its top face at z = 0, the holes at (0, 0) and (`distance`, 0).
fn plate(distance: f64) -> Result<PartDocument, Box<dyn std::error::Error>> {
    let mut part = PartDocument::default();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = part.create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)?;
    let s = &mut part.sketches[i].sketch;
    let (x0, x1, y) = (-50.0, distance + 50.0, 40.0);
    let c = [
        s.add_point(Point2::new(x0, -y)),
        s.add_point(Point2::new(x1, -y)),
        s.add_point(Point2::new(x1, y)),
        s.add_point(Point2::new(x0, y)),
    ];
    for k in 0..4 {
        s.add_line_between(c[k], c[(k + 1) % 4])?;
    }
    s.add_circle(Point2::new(0.0, 0.0), 10.0)?;
    s.add_circle(Point2::new(distance, 0.0), 10.0)?;
    let regions = s.regions();
    let outer = regions
        .iter()
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .ok_or("no region")?;
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(outer, outer.interior_point())], 10.0);
    e.direction = cadcraft3d::part::ExtentDirection::Flipped;
    part.add_extrude(i, e)?;
    Ok(part)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args
        .next()
        .unwrap_or_else(|| "gear_plate_demo.3dcadcraft".into());
    let distance: f64 = args.next().map_or(Ok(60.0), |s| s.parse())?;
    let mut project = Project::new("Gear plate");
    let mut p = plate(distance)?;
    p.regenerate()?;
    let p = project.add_document("Plate", DocumentData::Part(p));
    let mut a = AssemblyDocument::default();
    a.place(DocRef::local(p), "Plate", Transform3::identity(), true);
    project.add_document("Assembly", DocumentData::Assembly(a));
    project.save(std::path::Path::new(&path))?;
    println!("saved {path}");
    Ok(())
}
