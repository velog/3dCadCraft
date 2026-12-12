//! Old project files keep opening (`docs/FILE_FORMAT.md` §7): every file in
//! `tests/compat/r<N>/` was saved by the build of format revision N and must
//! load, regenerate and give the same bodies (volume, faces, features,
//! sketches) as recorded in `tests/compat/expected.json` when it was added.
//!
//! Rules: never edit or delete a fixture or its expected values to make a
//! change pass — a failure means old files break, so add a migration
//! (`document::format::load_with`) instead. When `FORMAT_REVISION` is
//! bumped, add files using the new things under `r<new>/` and record them:
//! `CADCRAFT_WRITE_COMPAT=1 cargo test --test compat` (writes only entries
//! that are missing, never changes existing ones).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cadcraft3d::document::{DocumentData, Project};
use cadcraft3d::kernel::{Point3, Real, TessellationOptions};
use cadcraft3d::part::blend::edge_ref;
use cadcraft3d::part::{
    BlendFeature, EdgeRef, ExtrudeFeature, OriginPlane, PartDocument, ProfileRef, SketchOptions,
    SketchPlacement, VariableRadius,
};
use cadcraft3d::sketch::{PatternDirection, Point2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Expect {
    volume: Real,
    faces: usize,
    features: usize,
    sketches: usize,
    exact: bool,
}

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/compat")
}

fn volume(part: &PartDocument) -> Real {
    let opts = TessellationOptions::default();
    part.body
        .solids()
        .map(|(sid, _)| {
            let m = part.body.tessellate_solid(sid, &opts).unwrap();
            m.faces
                .triangles
                .iter()
                .map(|t| {
                    let [p, q, s] = t.map(|i| m.faces.positions[i as usize].coords);
                    p.dot(&q.cross(&s)) / 6.0
                })
                .sum::<Real>()
        })
        .sum()
}

fn measure(path: &Path) -> Result<Expect, String> {
    let mut project = Project::load(path).map_err(|e| e.to_string())?;
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Part(_)))
        .map(|d| d.id)
        .ok_or("no part")?;
    let Some(DocumentData::Part(part)) = project.document_mut(id).map(|d| &mut d.data) else {
        return Err("no part".into());
    };
    part.regenerate().map_err(|e| e.to_string())?;
    if !part.feature_health.is_empty() {
        return Err(format!("sick features: {:?}", part.feature_health));
    }
    Ok(Expect {
        volume: volume(part),
        faces: part.body.faces().count(),
        features: part.features.len(),
        sketches: part.sketches.len(),
        exact: part.exact,
    })
}

/// Revision 1 extras: the fillet types and sets, a pattern whose count and
/// spacing follow user parameters.
fn features_r1() -> PartDocument {
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let edges = |part: &PartDocument, keep: &dyn Fn([Real; 3]) -> bool| -> Vec<EdgeRef> {
        part.body
            .edges()
            .filter_map(|(e, _)| edge_ref(&part.body, e))
            .filter(|r| keep(r.hint))
            .collect()
    };
    // Variable radius on the front top edge (y = 0, z = 20).
    let front = edges(&part, &|h| h[1].abs() < 1e-6 && (h[2] - 20.0).abs() < 1e-6);
    part.add_blend(BlendFeature::variable_fillet(
        vec![VariableRadius {
            edge: front[0].clone(),
            start: [0.0, 0.0, 20.0],
            points: vec![[0.0, 1.0], [0.5, 3.0], [1.0, 2.0]],
        }],
        true,
    ))
    .unwrap();
    // Chord width on the back top edge (y = 40, z = 20).
    let back = edges(&part, &|h| {
        (h[1] - 40.0).abs() < 1e-6 && (h[2] - 20.0).abs() < 1e-6
    });
    part.add_blend(BlendFeature::chord_fillet(back, 2.0))
        .unwrap();
    // Two edge sets on the vertical edges at x = 60.
    let right = edges(&part, &|h| {
        (h[0] - 60.0).abs() < 1e-6 && h[2] > 1.0 && h[2] < 19.0
    });
    let mut sets = BlendFeature::fillet(vec![right[0].clone()], 2.0);
    sets.sets.push(cadcraft3d::part::FilletSet {
        edges: vec![right[1].clone()],
        radius: 4.0,
    });
    part.add_blend(sets).unwrap();
    // A sketch pattern driven by user parameters (count and spacing).
    let n = part.add_user_parameter(cadcraft3d::part::expr::Unit::Ul);
    part.set_parameter_expr(&n, "4").unwrap();
    let w = part.add_user_parameter(cadcraft3d::part::expr::Unit::Mm);
    part.set_parameter_expr(&w, "9 mm").unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    let a = sk.add_fixed_point(Point2::new(80.0, -10.0));
    let b = sk.add_fixed_point(Point2::new(90.0, -10.0));
    let axis = sk.add_line_between(a, b).unwrap();
    let c = sk.add_circle(Point2::new(80.0, 0.0), 2.0).unwrap();
    sk.rectangular_pattern(
        &[c],
        PatternDirection {
            line: axis,
            flip: false,
            count: 3,
            spacing: 10.0,
            fitted: false,
        },
        None,
    )
    .unwrap();
    let (pid, p) = sk.patterns().next().unwrap();
    let dim = *p
        .constraints
        .iter()
        .find(|&&k| sk.constraint(k).and_then(|x| x.value()).is_some())
        .unwrap();
    sk.dim_param_mut(dim).unwrap().expr = Some(w.clone());
    sk.set_pattern_count_exprs(pid, [Some(n.clone()), None])
        .unwrap();
    part.regenerate().unwrap();
    // A plain extrusion of the box-sized profile elsewhere, so the file
    // also has an extrude with a sketch.
    let j = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
        .unwrap();
    part.sketches[j]
        .sketch
        .add_rectangle_two_point(Point2::new(-30.0, 0.0), Point2::new(-10.0, 10.0))
        .unwrap();
    let r = part.sketches[j].sketch.regions();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 5.0);
    ex.operation = cadcraft3d::part::Operation::NewSolid;
    part.add_extrude(j, ex).unwrap();
    let _ = Point3::origin();
    part
}

/// Revision 2: a partial chamfer (15 of the 60 mm top front edge).
fn partial_r2() -> PartDocument {
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let front: Vec<EdgeRef> = part
        .body
        .edges()
        .filter_map(|(e, _)| edge_ref(&part.body, e))
        .filter(|r| r.hint[1].abs() < 1e-6 && (r.hint[2] - 20.0).abs() < 1e-6)
        .collect();
    let mut def = BlendFeature::chamfer(front, 2.0);
    def.partial = Some(cadcraft3d::part::PartialChamfer {
        start: [0.0, 0.0, 20.0],
        to_start: 10.0,
        length: 15.0,
    });
    part.add_blend(def).unwrap();
    part
}

/// Revision 3: a shell (top removed, 3 thick) and a fillet r2 on the outer
/// vertical edges after it.
fn shell_r3() -> PartDocument {
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let top = part.body.find_face("Box1:Top").unwrap();
    let mut def = cadcraft3d::part::ShellFeature::new(3.0);
    def.remove
        .push(cadcraft3d::part::shell::face_ref(&part.body, top, None).unwrap());
    part.add_shell(def).unwrap();
    let corner = |x: Real, w: Real| x.abs() < 1e-6 || (x - w).abs() < 1e-6;
    let vertical: Vec<EdgeRef> = part
        .body
        .edges()
        .filter_map(|(e, _)| edge_ref(&part.body, e))
        .filter(|r| corner(r.hint[0], 60.0) && corner(r.hint[1], 40.0))
        .filter(|r| r.hint[2] > 1e-6 && r.hint[2] < 20.0 - 1e-6)
        .collect();
    part.add_blend(BlendFeature::fillet(vertical, 2.0)).unwrap();
    part
}

/// Revision 4: Face Draft, fixed edges (front at its bottom, back at its
/// top), pull from the XY plane, 4°.
fn draft_r4() -> PartDocument {
    use cadcraft3d::part::{DraftFeature, PlaneRef, PullRef};
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let mut def = DraftFeature::new(4f64.to_radians());
    def.pull = Some(PullRef::Plane(PlaneRef::Origin(
        cadcraft3d::part::OriginPlane::XY,
    )));
    for (name, at) in [
        ("Box1:Front", [30.0, 0.0, 1.0]),
        ("Box1:Back", [30.0, 40.0, 19.0]),
    ] {
        let f = part.body.find_face(name).unwrap();
        def.faces.push(
            cadcraft3d::part::shell::face_ref(&part.body, f, Some(Point3::from(at))).unwrap(),
        );
    }
    part.add_draft(def).unwrap();
    part
}

/// Revision 5: Rectangular Pattern of a hole, Circular Pattern of a boss,
/// Mirror of the solid as a new solid.
fn pattern_r5() -> PartDocument {
    use cadcraft3d::part::{
        Extent, ExtentDirection, LineRef, Operation, PatternFeature, PatternKind, PlaneRef, PullRef,
    };
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 10.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    // A hole r 3 at (10, 10) through, a boss r 2 × 3 at (30, 10) on top.
    for (at, r, cut) in [((10.0, 10.0), 3.0, true), ((30.0, 10.0), 2.0, false)] {
        let j = part
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
            .unwrap();
        let c = part.sketches[j]
            .sketch
            .plane
            .project(&Point3::new(at.0, at.1, 10.0));
        part.sketches[j].sketch.add_circle(c, r).unwrap();
        let rg = part.sketches[j].sketch.regions();
        let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 3.0);
        if cut {
            ex.operation = Operation::Cut;
            ex.extent = Extent::ThroughAll;
            ex.direction = ExtentDirection::Flipped;
        } else {
            ex.operation = Operation::Join;
        }
        part.add_extrude(j, ex).unwrap();
    }
    let mut rect = PatternFeature::rectangular();
    rect.features = vec!["Extrusion1".into()];
    if let PatternKind::Rectangular { first, .. } = &mut rect.kind {
        first.dir = Some(PullRef::Line(LineRef::Origin(0)));
        first.count = 3;
        first.spacing = 20.0;
    }
    part.add_pattern(rect).unwrap();
    let mut circ = PatternFeature::circular();
    circ.features = vec!["Extrusion2".into()];
    if let PatternKind::Circular {
        axis,
        count,
        angle,
        fitted,
        ..
    } = &mut circ.kind
    {
        (*axis, *count, *angle, *fitted) = (Some(LineRef::Origin(2)), 3, 15f64.to_radians(), false);
    }
    part.add_pattern(circ).unwrap();
    let mut m = PatternFeature::mirror();
    m.solid_mode = true;
    m.operation = Operation::NewSolid;
    m.kind = PatternKind::Mirror {
        plane: Some(PlaneRef::Origin(OriginPlane::YZ)),
    };
    part.add_pattern(m).unwrap();
    part
}
/// Revision 6: Hole (two counterbored M6 clearance holes, a tapped M8 hole)
/// and a cosmetic Thread in the tapped hole's wall.
fn hole_r6() -> PartDocument {
    use cadcraft3d::part::hole::HoleCenter;
    use cadcraft3d::part::standards::{self, Standards};
    use cadcraft3d::part::{FastenerFit, HoleFeature, HoleSpec, ThreadFeature, ThreadSpec};
    let t = Standards::builtin();
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let add = |part: &mut PartDocument, spec: HoleSpec, at: &[Point3]| {
        let (i, ids) = part.create_hole_sketch("Box1:Top", at).unwrap();
        let mut def = HoleFeature::new(spec);
        def.sketch = part.sketches[i].id.clone();
        def.centers = ids.into_iter().map(HoleCenter::Point).collect();
        part.add_hole(def).unwrap();
    };
    let mut cb = HoleSpec::clearance(&t, "ISO 273", "M6", FastenerFit::Normal).unwrap();
    assert!(cb.counterbore_from(&t, "Socket Head Cap Screw ISO 4762", "M6"));
    add(
        &mut part,
        cb,
        &[Point3::new(10.0, 10.0, 20.0), Point3::new(50.0, 10.0, 20.0)],
    );
    let m8 = ThreadSpec::from_table(&t, standards::ISO_METRIC, "M8", true).unwrap();
    add(
        &mut part,
        HoleSpec::tapped(m8.clone(), 15.0),
        &[Point3::new(30.0, 25.0, 20.0)],
    );
    let wall = part.body.find_face("Hole2:Bore:1").unwrap();
    let face =
        cadcraft3d::part::shell::face_ref(&part.body, wall, Some(Point3::new(30.0, 28.3, 19.0)))
            .unwrap();
    part.add_thread(ThreadFeature::new(face, m8))
        .map_err(|e| e.to_string())
        .unwrap();
    part
}

/// Revision 10: a hole with an Angle Y drill point at a Center Point
/// dimensioned to a projected box edge, and a Flat W hole.
fn hole_r10() -> PartDocument {
    use cadcraft3d::part::hole::HoleCenter;
    use cadcraft3d::part::{DrillPoint, HoleFeature, HoleSpec};
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let (i, ids) = part
        .create_hole_sketch("Box1:Top", &[Point3::new(15.0, 12.0, 20.0)])
        .unwrap();
    let line = part.project_segment(i, "Box1:V001", "Box1:V101").unwrap();
    part.sketches[i]
        .sketch
        .add_constraint(cadcraft3d::sketch::Constraint::PointLineDistance {
            point: ids[0],
            line,
            value: 12.0,
        })
        .unwrap();
    let mut s = HoleSpec::simple(8.0, 12.0);
    s.drill_point = DrillPoint::AngleY;
    let mut def = HoleFeature::new(s);
    def.sketch = part.sketches[i].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    part.add_hole(def).unwrap();
    let (j, ids) = part
        .create_hole_sketch("Box1:Top", &[Point3::new(45.0, 25.0, 20.0)])
        .unwrap();
    let mut s = HoleSpec::simple(5.0, 8.0);
    s.drill_point = DrillPoint::FlatW;
    let mut def = HoleFeature::new(s);
    def.sketch = part.sketches[j].id.clone();
    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
    part.add_hole(def).unwrap();
    part
}

/// Revision 7: End of Part and suppressed features. Box, two through
/// holes, a pattern of the first; the second hole suppressed, the marker
/// above the pattern (built: the box and the first hole).
fn history_r7() -> PartDocument {
    use cadcraft3d::part::{
        Extent, ExtentDirection, LineRef, Operation, PatternFeature, PatternKind, PullRef,
    };
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 10.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    for (x, y) in [(10.0, 10.0), (40.0, 30.0)] {
        let j = part
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
            .unwrap();
        let c = part.sketches[j]
            .sketch
            .plane
            .project(&Point3::new(x, y, 10.0));
        part.sketches[j].sketch.add_circle(c, 3.0).unwrap();
        let rg = part.sketches[j].sketch.regions();
        let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 1.0);
        ex.operation = Operation::Cut;
        ex.extent = Extent::ThroughAll;
        ex.direction = ExtentDirection::Flipped;
        part.add_extrude(j, ex).unwrap();
    }
    let mut rect = PatternFeature::rectangular();
    rect.features = vec!["Extrusion1".into()];
    if let PatternKind::Rectangular { first, .. } = &mut rect.kind {
        first.dir = Some(PullRef::Line(LineRef::Origin(0)));
        first.count = 3;
        first.spacing = 15.0;
    }
    part.add_pattern(rect).unwrap();
    part.suppress_feature(2).unwrap();
    part.set_eop(3).unwrap();
    part
}
/// Revision 12: a Sweep (a circle along an arc on XZ) and a Loft (a square
/// to a smaller square) joined to it.
/// Revision 14: a Coil (closed ends, left hand) beside a plate with a Web
/// across it (To Next) and a boss.
/// Revision 18: a true / false and a text parameter, a size chosen by
/// `if()` on them, and a boss suppressed by a condition (Suppress if).
fn logic_r18() -> PartDocument {
    use cadcraft3d::part::expr::Unit;
    use cadcraft3d::part::{Operation, ProfileRef};
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let heavy = part.add_user_parameter(Unit::Bool);
    part.set_parameter_expr(&heavy, "false").unwrap();
    let mat = part.add_user_parameter(Unit::Text);
    part.set_parameter_expr(&mat, "\"Al\"").unwrap();
    let w = part.add_user_parameter(Unit::Mm);
    part.set_parameter_expr(
        &w,
        &format!("if({heavy} or {mat} == \"Steel\", 40 mm, 25 mm)"),
    )
    .unwrap();
    part.set_feature_field(0, "width", &w).unwrap();
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let j = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &o)
        .unwrap();
    let c = part.sketches[j]
        .sketch
        .plane
        .project(&Point3::new(20.0, 12.0, 20.0));
    part.sketches[j].sketch.add_circle(c, 5.0).unwrap();
    let rg = part.sketches[j].sketch.regions();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&rg[0], rg[0].interior_point())], 10.0);
    ex.operation = Operation::Join;
    part.add_extrude(j, ex).unwrap();
    let k = part.last_inserted();
    part.set_suppress_if(k, Some(&format!("not {heavy}")))
        .unwrap();
    part.regenerate().unwrap();
    part
}
/// Revision 19: a sheet metal part — a 100 × 60 Face, 2 mm (the default
/// rule), with a 25 mm Flange on its front edge.
fn sheet_r19() -> PartDocument {
    use cadcraft3d::part::sheet_metal::SheetFlangeFeature;
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    p.add_sheet_face(i, prof, false).unwrap();
    let (body, edge) = p.sheet_edge_at(Point3::new(50.0, 0.0, 2.0)).unwrap();
    p.add_sheet_flange(SheetFlangeFeature::new(&body, vec![edge], 25.0))
        .unwrap();
    p
}

/// Revision 22: a 120 × 80 tray (four flanges) whose front-right corner is an
/// Overlap Corner Seam.
fn sheet_r22() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{SeamType, SheetFlangeFeature, SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(120.0, 80.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
        .unwrap();
    let mut edges = Vec::new();
    let mut body = String::new();
    for at in [(60.0, 0.0), (120.0, 40.0), (60.0, 80.0), (0.0, 40.0)] {
        let (b, e) = p.sheet_edge_at(Point3::new(at.0, at.1, 2.0)).unwrap();
        body = b;
        edges.push(e);
    }
    p.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 20.0))
        .unwrap();
    let c = p
        .sheet_corner_near(Point3::new(120.0, 0.0, 15.0), 100.0)
        .unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::CornerSeam {
        body: c.body,
        a: c.a,
        b: c.b,
        seam: SeamType::Overlap,
        gap: None,
        ratio: 1.0,
    }))
    .unwrap();
    p
}

/// Revision 37: the surface commands. A 40 × 30 × 20 box whose top is
/// replaced by a work plane 25 up (Replace Face); a Ruled Surface (Normal)
/// on its bottom front edge; two walls beside it stitched into one surface;
/// a Boundary Patch of a circle.
fn surfaces_r37() -> PartDocument {
    use cadcraft3d::part::surface_op::{
        PatchOp, ReplaceFaceOp, ReplaceWith, RuledKind, RuledOp, StitchOp, SurfEdge,
    };
    use cadcraft3d::part::{
        BodyOp, BodyOpFeature, ExtrudeFeature, FaceRef, OpenProfile, OriginPlane, Output, PlaneRef,
        ProfileRef, WorkDef, WorkFeature, WorkPlaneDef,
    };
    use cadcraft3d::sketch::Point2;
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 25.0,
        })))
        .unwrap();
    p.add_body_op(BodyOpFeature::new(BodyOp::ReplaceFace(ReplaceFaceOp {
        faces: vec![FaceRef {
            face: "Box1:Top".into(),
            hint: [20.0, 15.0, 20.0],
        }],
        new: ReplaceWith::Plane(PlaneRef::Work(wp)),
    })))
    .unwrap();
    p.add_body_op(BodyOpFeature::new(BodyOp::Ruled(RuledOp {
        kind: RuledKind::Normal,
        edges: vec![SurfEdge {
            face: "Box1:Front".into(),
            hint: [20.0, 0.0, 0.0],
        }],
        distance: 5.0,
        flip: false,
        vector: None,
        angle: 0.0,
        alternate: false,
    })))
    .unwrap();
    let mut walls = Vec::new();
    for (a, b) in [((60.0, 0.0), (80.0, 0.0)), ((80.0, 0.0), (80.0, 20.0))] {
        let i = p
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        let l = p.sketches[i]
            .sketch
            .add_line(Point2::new(a.0, a.1), Point2::new(b.0, b.1));
        let mut f = ExtrudeFeature::new(Vec::new(), 10.0);
        f.output = Output::Surface;
        f.open = Some(OpenProfile {
            curves: vec![l],
            flip: false,
            match_shape: false,
        });
        walls.push(p.add_extrude(i, f).unwrap());
    }
    p.add_body_op(BodyOpFeature::new(BodyOp::Stitch(StitchOp {
        surfaces: walls,
        tolerance: 0.001,
        keep_surface: false,
    })))
    .unwrap();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_circle(Point2::new(-30.0, 10.0), 5.0)
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let id = p.sketches[i].id.clone();
    p.add_body_op(BodyOpFeature::new(BodyOp::Patch(PatchOp {
        guides: Vec::new(),
        edges: Vec::new(),
        sketch: Some(id),
        profile: Some(ProfileRef::of(&r[0], r[0].interior_point())),
        solid: false,
        tangent: None,
        smooth: false,
    })))
    .unwrap();
    p
}

/// Revision 56: Lofted Flange — a 60 × 40 rectangle (z = 0) to a Ø30 circle
/// on a work plane 50 above, Press Brake (facets no wider than 15 mm).
fn lofted_flange_r56() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{FacetControl, RipSide, SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, PlaneRef, WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(-30.0, -20.0), Point2::new(30.0, 20.0))
        .unwrap();
    let s1 = p.sketches[i].id.clone();
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 50.0,
        })))
        .unwrap();
    let j = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &o,
        )
        .unwrap();
    let sk = &mut p.sketches[j].sketch;
    let c = sk.add_point(Point2::new(0.0, 0.0));
    let (a, b) = (
        sk.add_point(Point2::new(15.0, 0.0)),
        sk.add_point(Point2::new(-15.0, 0.0)),
    );
    sk.add_arc(c, a, b).unwrap();
    let c2 = sk.add_point(Point2::new(0.0, 0.0));
    sk.add_arc(c2, b, a).unwrap();
    let s2 = p.sketches[j].id.clone();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::LoftedFlange {
        sketch1: s1,
        sketch2: s2,
        press_brake: true,
        facet: FacetControl::FacetDistance(15.0),
        side: RipSide::Default,
        radius: None,
    }))
    .unwrap();
    p
}

/// Revision 55: Contour Roll — an L profile (30..50 along X, then 40 up)
/// rolled 120° about the Z axis drawn in the same sketch.
fn contour_roll_r55() -> PartDocument {
    use cadcraft3d::part::OriginPlane;
    use cadcraft3d::part::extrude::entity_key;
    use cadcraft3d::part::sheet_metal::{RipSide, RollMethod, SheetOp, SheetOpFeature};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let q: Vec<_> = [(30.0, 0.0), (50.0, 0.0), (50.0, 40.0)]
        .iter()
        .map(|&(x, y)| sk.add_point(Point2::new(x, y)))
        .collect();
    sk.add_line_between(q[0], q[1]).unwrap();
    sk.add_line_between(q[1], q[2]).unwrap();
    let (a, b) = (
        sk.add_point(Point2::new(0.0, -10.0)),
        sk.add_point(Point2::new(0.0, 60.0)),
    );
    let axis = entity_key(sk.add_line_between(a, b).unwrap());
    let sketch = p.sketches[i].id.clone();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::ContourRoll {
        sketch,
        axis,
        angle: 120f64.to_radians(),
        side: RipSide::Default,
        direction: RipSide::Default,
        unroll: RollMethod::CentroidCylinder,
        radius: None,
    }))
    .unwrap();
    p
}

/// Revision 53: Flange Width Extents Between and Height Extents To — a
/// 100 × 60 Face, a flange on its y = 0 edge between work planes x = 20 and
/// x = 70, up to a work plane z = 30.
fn flange_between_r53() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{FlangeRef, FlangeWidth, SheetFlangeFeature};
    use cadcraft3d::part::{OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
        .unwrap();
    let mut plane = |base: OriginPlane, d: f64| {
        p.add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(base),
            distance: d,
        })))
        .unwrap()
    };
    let (a, b, z) = (
        plane(OriginPlane::YZ, 20.0),
        plane(OriginPlane::YZ, 70.0),
        plane(OriginPlane::XY, 30.0),
    );
    let (body, e) = p.sheet_edge_at(Point3::new(50.0, 0.0, 2.0)).unwrap();
    let mut fl = SheetFlangeFeature::new(&body, vec![e], 10.0);
    fl.extents = FlangeWidth::Between;
    fl.from = Some(FlangeRef::Plane(PlaneRef::Work(a)));
    fl.to = Some(FlangeRef::Plane(PlaneRef::Work(b)));
    fl.height_to = Some(FlangeRef::Plane(PlaneRef::Work(z)));
    p.add_sheet_flange(fl).unwrap();
    p
}

/// Revision 52: sheet metal Cut To Next, Flipped — a U channel (base
/// 100 × 60, walls 40 high on its long edges) cut from a work plane between
/// the walls through the farther wall.
fn cut_to_next_r52() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{
        CutDirection, CutExtent, SheetFlangeFeature, SheetOp, SheetOpFeature,
    };
    use cadcraft3d::part::{OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
        .unwrap();
    let mut edges = Vec::new();
    let mut body = String::new();
    for y in [0.0, 60.0] {
        let (b, e) = p.sheet_edge_at(Point3::new(50.0, y, 2.0)).unwrap();
        body = b;
        edges.push(e);
    }
    p.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 40.0))
        .unwrap();
    // The XZ plane's normal is -Y: the plane y = 25.
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XZ),
            distance: -25.0,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &o,
        )
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(40.0, 15.0), Point2::new(60.0, 25.0))
        .unwrap();
    let sid = p.sketches[i].id.clone();
    let r = p.sketches[i].sketch.regions();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Cut {
        sketch: sid,
        profiles: vec![ProfileRef::of(&r[0], r[0].interior_point())],
        extent: CutExtent::ToNext,
        depth: 0.0,
        across: false,
        direction: Some(CutDirection::Flipped),
        to: None,
    }))
    .unwrap();
    p
}

/// Revision 50: Rip — a closed rounded tube (100 × 60, corner radius 5,
/// wall 2, height 80) converted to sheet metal and ripped across its front
/// face from the middle of its top edge, so it unfolds.
fn rip_r50() -> PartDocument {
    use cadcraft3d::part::ExtrudeFeature;
    use cadcraft3d::part::sheet_metal::{
        RipSide, RipType, SheetConvertFeature, SheetOp, SheetOpFeature,
    };
    use cadcraft3d::part::shell::FaceRef;
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    for (x0, y0, x1, y1, r) in [(0.0, 0.0, 100.0, 60.0, 5.0), (2.0, 2.0, 98.0, 58.0, 3.0)] {
        let mut pt = |x: f64, y: f64| sk.add_point(Point2::new(x, y));
        let q = [
            pt(x0 + r, y0),
            pt(x1 - r, y0),
            pt(x1, y0 + r),
            pt(x1, y1 - r),
            pt(x1 - r, y1),
            pt(x0 + r, y1),
            pt(x0, y1 - r),
            pt(x0, y0 + r),
        ];
        let c = [
            pt(x1 - r, y0 + r),
            pt(x1 - r, y1 - r),
            pt(x0 + r, y1 - r),
            pt(x0 + r, y0 + r),
        ];
        for k in 0..4 {
            sk.add_line_between(q[2 * k], q[2 * k + 1]).unwrap();
            sk.add_arc(c[k], q[2 * k + 1], q[(2 * k + 2) % 8]).unwrap();
        }
    }
    let regions = sk.regions();
    let ring = regions
        .iter()
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(ring, ring.interior_point())], 80.0),
    )
    .unwrap();
    let body = p.exact_bodies.0[0].name.clone().unwrap();
    // The planar faces at y = 60 (the base) and y = 0 (ripped).
    let face_at = |p: &PartDocument, y: f64| {
        p.body
            .faces()
            .find_map(|(_, f)| match p.body.surface(f.surface) {
                Some(cadcraft3d::kernel::Surface::Plane(pl))
                    if pl.normal.y.abs() > 1.0 - 1e-9 && (pl.origin.y - y).abs() < 1e-9 =>
                {
                    f.name.clone()
                }
                _ => None,
            })
            .unwrap()
    };
    let base = face_at(&p, 60.0);
    p.add_sheet_convert(SheetConvertFeature {
        id: String::new(),
        name: String::new(),
        body: body.clone(),
        face: FaceRef {
            face: base,
            hint: [50.0, 60.0, 40.0],
        },
        bends: Vec::new(),
        recognize: true,
    })
    .unwrap();
    let front = face_at(&p, 0.0);
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Rip {
        body,
        face: FaceRef {
            face: front,
            hint: [50.0, 0.0, 40.0],
        },
        rip_type: RipType::SinglePoint,
        points: vec![[50.0, 0.0, 80.0]],
        gap: None,
        side: RipSide::Default,
    }))
    .unwrap();
    p
}

/// Revision 48: Unfold of a chosen bend — a 100 × 60 Face with flanges on
/// its right and left edges, the right one's bend unfolded (the base stays).
fn unfold_r48() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{SheetFlangeFeature, SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_sheet_face(i, vec![ProfileRef::of(&r[0], r[0].interior_point())], false)
        .unwrap();
    let mut edges = Vec::new();
    let mut body = String::new();
    for x in [100.0, 0.0] {
        let (b, e) = p.sheet_edge_at(Point3::new(x, 30.0, 2.0)).unwrap();
        body = b;
        edges.push(e);
    }
    p.add_sheet_flange(SheetFlangeFeature::new(&body, edges, 30.0))
        .unwrap();
    let (_, tag) = p.sheet_bend_at(Point3::new(99.0, 30.0, 3.0)).unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Unfold {
        body,
        bends: vec![tag],
        stationary: None,
    }))
    .unwrap();
    p
}

/// Revision 46: Convert to Sheet Metal of an imported sheet — a 100 × 60 Face
/// with a flange, written to STEP, imported into an empty part and converted
/// with its round bend found (`recognize`).
fn recognize_r46() -> PartDocument {
    use cadcraft3d::part::import::ImportOp;
    use cadcraft3d::part::sheet_metal::{SheetConvertFeature, SheetFlangeFeature};
    use cadcraft3d::part::shell::FaceRef;
    use cadcraft3d::part::{BodyOp, BodyOpFeature, OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut src = PartDocument::default();
    src.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = src
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    src.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = src.sketches[i].sketch.regions();
    let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    src.add_sheet_face(i, prof, false).unwrap();
    let (body, edge) = src.sheet_edge_at(Point3::new(100.0, 30.0, 2.0)).unwrap();
    src.add_sheet_flange(SheetFlangeFeature::new(&body, vec![edge], 30.0))
        .unwrap();
    let text = cadcraft3d::kernel::exact::step_text(&src.exact_bodies.0, "Sheet").unwrap();
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "sheet.step",
        text.as_str(),
    ))))
    .unwrap();
    let name = p
        .body
        .faces()
        .find_map(|(_, f)| {
            let Some(cadcraft3d::kernel::Surface::Plane(pl)) = p.body.surface(f.surface) else {
                return None;
            };
            (pl.normal.z.abs() > 1.0 - 1e-9 && pl.origin.z.abs() < 1e-6)
                .then(|| f.name.clone())
                .flatten()
        })
        .unwrap();
    let body = p.exact_bodies.0[0].name.clone().unwrap();
    p.add_sheet_convert(SheetConvertFeature {
        id: String::new(),
        name: String::new(),
        body,
        face: FaceRef {
            face: name,
            hint: [30.0, 30.0, 0.0],
        },
        bends: Vec::new(),
        recognize: true,
    })
    .unwrap();
    p
}

/// Revision 45: Bend — a 100 × 50 Face, a wall Face in the plane x = 120
/// joined to it by a Bend, and a third Face 20 above, left of the first, not
/// joined (a Double Bend case for the GUI).
fn bend_r45() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, PlaneRef, ProfileRef, WorkDef, WorkFeature, WorkPlaneDef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let face = |p: &mut PartDocument, plane: OriginPlane, d: f64, a: (f64, f64), b: (f64, f64)| {
        let placement = if d == 0.0 {
            SketchPlacement::on_origin_plane(plane)
        } else {
            let wp = p
                .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                    base: PlaneRef::Origin(plane),
                    distance: d,
                })))
                .unwrap();
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            }
        };
        let i = p.create_sketch(placement, &o).unwrap();
        p.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(a.0, a.1), Point2::new(b.0, b.1))
            .unwrap();
        let r = p.sketches[i].sketch.regions();
        let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
        p.add_sheet_face(i, prof, false).unwrap();
    };
    face(&mut p, OriginPlane::XY, 0.0, (0.0, 0.0), (100.0, 50.0));
    face(&mut p, OriginPlane::YZ, 120.0, (0.0, 10.0), (50.0, 60.0));
    face(&mut p, OriginPlane::XY, 20.0, (-80.0, 0.0), (-20.0, 50.0));
    let (body, edge1) = p.sheet_edge_at(Point3::new(100.0, 25.0, 2.0)).unwrap();
    let (other, edge2) = p.sheet_edge_at(Point3::new(120.0, 25.0, 10.0)).unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Bend {
        body,
        edge1,
        other,
        edge2,
        double: Default::default(),
        flip_fixed: false,
        radius: None,
        aligned: false,
    }))
    .unwrap();
    p
}

/// Revision 43: hem types — a 100 × 60 Face with a Double hem on its right
/// edge and a Teardrop hem on its left edge.
fn hems_r43() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{HemType, SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    p.add_sheet_face(i, prof, false).unwrap();
    let (body, edge) = p.sheet_edge_at(Point3::new(100.0, 30.0, 2.0)).unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Hem {
        body: body.clone(),
        edges: vec![edge],
        length: 12.0,
        gap: Some(1.0),
        flip: false,
        hem_type: Some(HemType::Double),
        radius: None,
        angle: None,
    }))
    .unwrap();
    let (body, edge) = p.sheet_edge_at(Point3::new(0.0, 30.0, 2.0)).unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Hem {
        body,
        edges: vec![edge],
        length: 0.0,
        gap: None,
        flip: false,
        hem_type: Some(HemType::Teardrop),
        radius: Some(1.5),
        angle: Some(250f64.to_radians()),
    }))
    .unwrap();
    p
}

/// Revision 41: two parallel surface walls and a Loft (Output Surface) bridging their top edges.
fn loft_edges_r41() -> PartDocument {
    use cadcraft3d::part::surface_op::SurfEdge;
    use cadcraft3d::part::{
        ExtrudeFeature, LoftFeature, LoftSection, OpenProfile, OriginPlane, Output,
    };
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let mut names = Vec::new();
    for y in [0.0, 10.0] {
        let i = p
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        let l = p.sketches[i]
            .sketch
            .add_line(Point2::new(0.0, y), Point2::new(20.0, y));
        let mut f = ExtrudeFeature::new(Vec::new(), 10.0);
        f.open = Some(OpenProfile {
            curves: vec![l],
            flip: false,
            match_shape: false,
        });
        f.output = Output::Surface;
        names.push(p.add_extrude(i, f).unwrap());
    }
    let side = |p: &PartDocument, y: f64| {
        p.body
            .faces()
            .filter_map(|(_, f)| f.name.clone())
            .find(|n| n.starts_with(&format!("{}:", names[usize::from(y > 5.0)])))
            .map(|face| SurfEdge {
                face,
                hint: [10.0, y, 10.0],
            })
            .unwrap()
    };
    let mut def = LoftFeature::new(vec![
        LoftSection::Edges(vec![side(&p, 0.0)]),
        LoftSection::Edges(vec![side(&p, 10.0)]),
    ]);
    def.output = Output::Surface;
    p.add_loft(def).unwrap();
    p
}

/// Revision 54: an ASCII STL of a 10 × 20 × 30 box imported as a mesh body (Import of a mesh).
fn mesh_r54() -> PartDocument {
    use cadcraft3d::part::import::{ImportOp, mesh_text};
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let c = |i: usize| {
        [
            if i & 1 != 0 { 10.0 } else { 0.0 },
            if i & 2 != 0 { 20.0 } else { 0.0 },
            if i & 4 != 0 { 30.0 } else { 0.0 },
        ]
    };
    let quads = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut stl = String::from("solid Block\n");
    for q in quads {
        for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] {
            stl += "facet normal 0 0 0\nouter loop\n";
            for k in t {
                let p: [f64; 3] = c(k);
                stl += &format!("vertex {} {} {}\n", p[0], p[1], p[2]);
            }
            stl += "endloop\nendfacet\n";
        }
    }
    stl += "endsolid Block\n";
    let text = mesh_text(stl.as_bytes(), "block.stl", 1.0).unwrap();
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "block.stl",
        text,
    ))))
    .unwrap();
    p
}

/// Revision 42: a 40 × 30 × 20 box written to STEP and imported into an empty part (Import),
/// then a 3 mm fillet on an imported edge.
fn import_r42() -> PartDocument {
    use cadcraft3d::part::blend::{BlendFeature, edge_ref};
    use cadcraft3d::part::import::ImportOp;
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let mut src = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    src.regenerate().unwrap();
    let text = cadcraft3d::kernel::exact::step_text(&src.exact_bodies.0, "Box").unwrap();
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "box.step",
        text.as_str(),
    ))))
    .unwrap();
    let edge = p
        .body
        .edges()
        .find_map(|(e, _)| edge_ref(&p.body, e))
        .unwrap();
    p.add_blend(BlendFeature::fillet(vec![edge], 3.0)).unwrap();
    p
}

/// Revision 44: a cross-part reference (a face of another component 10 mm
/// up, copied into the part) and a Ø8 × 5 cylinder extruded from a sketch on
/// it.
/// Revision 47: a sketch projecting another component's circular edge (a
/// cross-part reference copy, Ø12 at the origin), extruded 4.
fn context_curve_r47() -> PartDocument {
    use cadcraft3d::document::DocumentId;
    use cadcraft3d::kernel::Vector3;
    use cadcraft3d::part::context::{ContextCurve, ContextGeom, ContextRef, ContextSource};
    use cadcraft3d::part::{EdgeRef, OriginPlane};
    let mut p = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.project_context_edge(
        i,
        ContextRef {
            id: String::new(),
            source: ContextSource {
                vertex: None,
                assembly: DocumentId::new_random(),
                target: vec![2],
                path: vec![1],
                face: "Extrusion1:End".into(),
                edge: Some(EdgeRef {
                    faces: ["Extrusion1:End".into(), "Extrusion1:Side:1v1:0".into()],
                    hint: [6.0, 0.0, 40.0],
                }),
                hint: [6.0, 0.0, 40.0],
                label: "Tube:1 edge".into(),
            },
            geom: ContextGeom::Curve {
                curve: ContextCurve::Circle {
                    center: Point3::origin(),
                    normal: Vector3::z(),
                    radius: 6.0,
                },
            },
        },
        false,
    )
    .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 4.0),
    )
    .unwrap();
    p
}

/// Revision 51: a sketch projecting another component's free-form edge (a
/// closed spline through 8 points, the cross-part copy), extruded 3.
fn context_spline_r51() -> PartDocument {
    use cadcraft3d::document::DocumentId;
    use cadcraft3d::part::context::{ContextCurve, ContextGeom, ContextRef, ContextSource};
    use cadcraft3d::part::{EdgeRef, OriginPlane};
    let mut p = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let points = (0..8)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / 8.0;
            Point3::new(30.0 * a.cos(), 18.0 * a.sin(), 0.0)
        })
        .collect();
    p.project_context_edge(
        i,
        ContextRef {
            id: String::new(),
            source: ContextSource {
                vertex: None,
                assembly: DocumentId::new_random(),
                target: vec![2],
                path: vec![1],
                face: "Extrusion1:End".into(),
                edge: Some(EdgeRef {
                    faces: ["Extrusion1:End".into(), "Extrusion1:Side:1".into()],
                    hint: [30.0, 0.0, 10.0],
                }),
                hint: [30.0, 0.0, 10.0],
                label: "Cam:1 edge".into(),
            },
            geom: ContextGeom::Curve {
                curve: ContextCurve::Spline {
                    points,
                    closed: true,
                },
            },
        },
        false,
    )
    .unwrap();
    let r = p.sketches[i].sketch.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 3.0),
    )
    .unwrap();
    p
}

fn context_r44() -> PartDocument {
    use cadcraft3d::document::DocumentId;
    use cadcraft3d::kernel::{Plane, Vector3};
    use cadcraft3d::part::PlaneRef;
    use cadcraft3d::part::context::{ContextGeom, ContextRef, ContextSource};
    let mut p = PartDocument::default();
    let id = p.add_context(ContextRef {
        id: String::new(),
        source: ContextSource {
            vertex: None,
            assembly: DocumentId::new_random(),
            target: vec![2],
            path: vec![1],
            face: "Box1:Top".into(),
            edge: None,
            hint: [5.0, 5.0, 10.0],
            label: "Base:1 face".into(),
        },
        geom: ContextGeom::Plane {
            plane: Plane::new(Point3::new(0.0, 0.0, 10.0), Vector3::z(), Vector3::x()).unwrap(),
        },
    });
    let placement = SketchPlacement {
        plane: PlaneRef::Context(id),
        ..Default::default()
    };
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p.create_sketch(placement, &o).unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_circle(Point2::new(0.0, 0.0), 4.0).unwrap();
    let r = sk.regions();
    p.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 5.0),
    )
    .unwrap();
    p
}

/// Revision 40: a 40 × 30 × 20 box and a 10 mm block beside it; Copy Object of the box's top
/// face (Surface) and of the block (Multiple Solids).
fn copy_object_r40() -> PartDocument {
    use cadcraft3d::part::copy_object::{CopyObjectOp, CopyOutput, CopySelect};
    use cadcraft3d::part::shell::FaceRef;
    use cadcraft3d::part::{BodyOp, BodyOpFeature, ExtrudeFeature, OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(60.0, 0.0), Point2::new(70.0, 10.0))
        .unwrap();
    let profiles: Vec<ProfileRef> = sk
        .regions()
        .iter()
        .map(|r| ProfileRef::of(r, r.interior_point()))
        .collect();
    p.add_extrude(i, ExtrudeFeature::new(profiles, 10.0))
        .unwrap();
    p.add_body_op(BodyOpFeature::new(BodyOp::CopyObject(CopyObjectOp {
        select: CopySelect::Face,
        faces: vec![FaceRef {
            face: "Box1:Top".into(),
            hint: [20.0, 15.0, 20.0],
        }],
        output: CopyOutput::Surface,
        ..Default::default()
    })))
    .unwrap();
    p.add_body_op(BodyOpFeature::new(BodyOp::CopyObject(CopyObjectOp {
        select: CopySelect::Body,
        bodies: vec!["Extrusion1".into()],
        output: CopyOutput::MultipleSolids,
        ..Default::default()
    })))
    .unwrap();
    p
}

/// Revision 35: a 40 × 30 × 20 box and a 10 mm block beside it (two
/// bodies); Move Bodies turns the block 90° about Z, then moves it 5 up.
fn move_bodies_r35() -> PartDocument {
    use cadcraft3d::part::body_op::{MoveBodiesOp, MoveStep};
    use cadcraft3d::part::{
        BodyOp, BodyOpFeature, ExtrudeFeature, LineRef, OriginPlane, ProfileRef,
    };
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(60.0, 0.0), Point2::new(70.0, 10.0))
        .unwrap();
    let profiles: Vec<ProfileRef> = sk
        .regions()
        .iter()
        .map(|r| ProfileRef::of(r, r.interior_point()))
        .collect();
    p.add_extrude(i, ExtrudeFeature::new(profiles, 10.0))
        .unwrap();
    let mut m = MoveBodiesOp::new();
    m.bodies = vec!["Extrusion1".into()];
    m.steps = vec![
        MoveStep::RotateAboutLine {
            axis: LineRef::Origin(2),
            flip: false,
            angle: std::f64::consts::FRAC_PI_2,
        },
        MoveStep::FreeDrag {
            x: 0.0,
            y: 0.0,
            z: 5.0,
        },
    ];
    p.add_body_op(BodyOpFeature::new(BodyOp::MoveBodies(m)))
        .unwrap();
    p
}

/// Revision 34: an 80 × 60 × 20 box with a fillet r 5 on the top front
/// edge, then Delete Face of the round with Heal (the box comes back), then
/// Delete Face of the top without Heal (the box opens into a surface).
fn delete_face_r34() -> PartDocument {
    use cadcraft3d::part::body_op::{DeleteFaceOp, DeleteSelect};
    use cadcraft3d::part::{BlendFeature, BodyOp, BodyOpFeature, EdgeRef, FaceRef};
    let mut p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    p.add_blend(BlendFeature::fillet(
        vec![EdgeRef {
            faces: ["Box1:Top".into(), "Box1:Front".into()],
            hint: [40.0, 0.0, 20.0],
        }],
        5.0,
    ))
    .unwrap();
    let round: Vec<FaceRef> = p
        .body
        .faces()
        .filter(|(_, f)| f.name.as_deref().is_some_and(|n| n.starts_with("Fillet1")))
        .filter_map(|(id, _)| cadcraft3d::part::shell::face_ref(&p.body, id, None))
        .collect();
    let mut d = DeleteFaceOp::new();
    d.faces = round;
    d.heal = true;
    p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(d)))
        .unwrap();
    let mut d = DeleteFaceOp::new();
    d.select = DeleteSelect::Faces;
    d.faces = vec![FaceRef {
        face: "Box1:Top".into(),
        hint: [40.0, 30.0, 20.0],
    }];
    p.add_body_op(BodyOpFeature::new(BodyOp::DeleteFace(d)))
        .unwrap();
    p
}

/// Revision 31: a 40 × 30 × 20 box whose top face is thickened by 5 mm
/// (Thicken/Offset, `Feature::BodyOp`).
fn thicken_r31() -> PartDocument {
    use cadcraft3d::part::{BodyOp, BodyOpFeature, FaceRef, ThickenOp};
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let mut t = ThickenOp::new();
    t.faces = vec![FaceRef {
        face: "Box1:Top".into(),
        hint: [20.0, 15.0, 20.0],
    }];
    t.distance = 5.0;
    p.add_body_op(BodyOpFeature::new(BodyOp::Thicken(t)))
        .unwrap();
    p
}

/// Revision 30: a 100 × 60 Face with a Corner Round (R10 at two corners)
/// and a Corner Chamfer (Distance and Angle) at a third.
fn sheet_r30() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{
        ChamferMethod, CornerEdge, CornerSet, SheetOp, SheetOpFeature,
    };
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    p.add_sheet_face(i, prof, false).unwrap();
    // The corner edge from (x, y, 0) up through the sheet.
    let corner = |p: &PartDocument, x: f64, y: f64| -> CornerEdge {
        let at = Point3::new(x, y, 0.0);
        for (e, ed) in p.body.edges() {
            let a = p.body.vertex(ed.start).unwrap().point;
            let b = p.body.vertex(ed.end).unwrap().point;
            let (lo, hi) = if a.z < b.z { (a, b) } else { (b, a) };
            if (lo - at).norm() > 1e-6 || (hi.x - x).abs() > 1e-6 || (hi.y - y).abs() > 1e-6 {
                continue;
            }
            let mut f: Vec<String> = p
                .body
                .edge_faces(e)
                .into_iter()
                .filter_map(|f| p.body.face(f)?.name.clone())
                .collect();
            f.sort();
            let m = lo + (hi - lo) * 0.5;
            return CornerEdge {
                faces: [f[0].clone(), f[1].clone()],
                hint: [m.x, m.y, m.z],
            };
        }
        panic!("no corner at ({x}, {y})");
    };
    let (c00, c10, c11) = (
        corner(&p, 0.0, 0.0),
        corner(&p, 100.0, 0.0),
        corner(&p, 100.0, 60.0),
    );
    p.add_sheet_op(SheetOpFeature::new(SheetOp::CornerRound {
        body: "Face1".into(),
        sets: vec![CornerSet {
            corners: vec![c00, c10],
            radius: 10.0,
        }],
    }))
    .unwrap();
    let edge = Some(c11.faces[0].clone());
    p.add_sheet_op(SheetOpFeature::new(SheetOp::CornerChamfer {
        body: "Face1".into(),
        corners: vec![c11],
        method: ChamferMethod::DistanceAngle,
        distance: 8.0,
        angle: 40f64.to_radians(),
        distance2: 0.0,
        flip: false,
        edge,
    }))
    .unwrap();
    p
}

/// Revision 21: a 100 × 60 Face with a Hem on its right edge, a Cut (a
/// circle) and a Fold along x = 70.
fn sheet_r21() -> PartDocument {
    use cadcraft3d::part::sheet_metal::{FoldLocation, SheetOp, SheetOpFeature};
    use cadcraft3d::part::{OriginPlane, ProfileRef};
    use cadcraft3d::sketch::Point2;
    let mut p = PartDocument::default();
    p.make_sheet_metal(None);
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    p.add_sheet_face(i, prof, false).unwrap();
    let (body, edge) = p.sheet_edge_at(Point3::new(100.0, 30.0, 2.0)).unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Hem {
        body: body.clone(),
        edges: vec![edge],
        length: 8.0,
        gap: None,
        flip: false,
        hem_type: None,
        radius: None,
        angle: None,
    }))
    .unwrap();
    let j = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    p.sketches[j]
        .sketch
        .add_circle(Point2::new(30.0, 30.0), 6.0)
        .unwrap();
    let line = p.sketches[j]
        .sketch
        .add_line(Point2::new(70.0, -5.0), Point2::new(70.0, 65.0));
    let r = p.sketches[j].sketch.regions();
    let circle = r
        .iter()
        .min_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap();
    let sid = p.sketches[j].id.clone();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Cut {
        extent: Default::default(),
        depth: 0.0,
        across: false,
        direction: None,
        to: None,
        sketch: sid.clone(),
        profiles: vec![ProfileRef::of(circle, circle.interior_point())],
    }))
    .unwrap();
    p.add_sheet_op(SheetOpFeature::new(SheetOp::Fold {
        body,
        sketch: sid,
        line: cadcraft3d::part::extrude::entity_key(line),
        angle: std::f64::consts::FRAC_PI_2,
        radius: None,
        location: FoldLocation::Centerline,
        flip: false,
        flip_side: false,
    }))
    .unwrap();
    p
}

/// Revision 20: a 100 × 60 × 40 box converted to sheet metal (Top fixed,
/// its front and back edges bent), Square corner reliefs, and a Flange
/// 20 wide centred on the front wall's foot.
fn sheet_r20() -> PartDocument {
    use cadcraft3d::part::EdgeRef;
    use cadcraft3d::part::sheet_metal::{
        CornerRelief, FlangeWidth, SheetConvertFeature, SheetFlangeFeature, SheetMetalDefaults,
    };
    use cadcraft3d::part::shell::FaceRef;
    let mut p = PartDocument::with_box("Box1", [100.0, 60.0, 40.0]).unwrap();
    p.make_sheet_metal(Some(SheetMetalDefaults {
        corner_shape: CornerRelief::Square,
        ..Default::default()
    }));
    let e = |a: &str, b: &str, hint: [f64; 3]| EdgeRef {
        faces: [a.into(), b.into()],
        hint,
    };
    p.add_sheet_convert(SheetConvertFeature {
        id: String::new(),
        name: String::new(),
        body: "Box1".into(),
        face: FaceRef {
            face: "Box1:Top".into(),
            hint: [50.0, 30.0, 40.0],
        },
        bends: vec![
            e("Box1:Top", "Box1:Front", [50.0, 0.0, 40.0]),
            e("Box1:Top", "Box1:Back", [50.0, 60.0, 40.0]),
        ],
        recognize: false,
    })
    .unwrap();
    let (body, edge) = p.sheet_edge_at(Point3::new(50.0, 1.0, 0.0)).unwrap();
    let mut fl = SheetFlangeFeature::new(&body, vec![edge], 15.0);
    fl.extents = FlangeWidth::Width;
    fl.width = 20.0;
    fl.centered = true;
    p.add_sheet_flange(fl).unwrap();
    p
}

/// Revision 17: user parameters in cm, in and rad (`Unit::Cm` / `In` / `Rad`)
/// driving the box (length 6 cm, width 1 in + 5 mm).
fn units_r17() -> PartDocument {
    use cadcraft3d::part::expr::Unit;
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let a = part.add_user_parameter(Unit::Cm);
    part.set_parameter_expr(&a, "6").unwrap();
    let b = part.add_user_parameter(Unit::In);
    part.set_parameter_expr(&b, "1 + 5 mm").unwrap();
    let c = part.add_user_parameter(Unit::Rad);
    part.set_parameter_expr(&c, "PI / 4").unwrap();
    part.set_feature_field(0, "length", &a).unwrap();
    part.set_feature_field(0, "width", &b).unwrap();
    part.regenerate().unwrap();
    part
}
/// Revision 16: a work point and a work axis projected into a sketch
/// (`LinkSource::Work`), a boss extruded from a circle on the point.
fn project_work_r16() -> PartDocument {
    use cadcraft3d::part::{WorkAxisDef, WorkDef, WorkFeature, WorkPointDef};
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    let pt = part
        .add_work(WorkFeature::new(WorkDef::Point(WorkPointDef::Fixed {
            x: 10.0,
            y: 5.0,
            z: 0.0,
        })))
        .unwrap();
    let ax = part
        .add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::Fixed {
            origin: [0.0, -5.0, 0.0],
            dir: [1.0, 0.0, 0.0],
        })))
        .unwrap();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let l = part.project_work(i, &pt).unwrap();
    part.project_work(i, &ax).unwrap();
    let c = part.sketches[i].links[l].points[0];
    let sk = &mut part.sketches[i].sketch;
    sk.add_circle_at(c, 3.0).unwrap();
    let r = sk.regions();
    let pr = ProfileRef::of(&r[0], r[0].interior_point());
    part.add_extrude(i, ExtrudeFeature::new(vec![pr], 4.0))
        .unwrap();
    part
}

/// Revision 15: a ring revolved around a work axis (`AxisRef::Work`).
fn revolve_work_r15() -> PartDocument {
    use cadcraft3d::part::{AxisRef, RevolveFeature, WorkAxisDef, WorkDef, WorkFeature};
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    part.add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::Fixed {
        origin: [5.0, 0.0, 0.0],
        dir: [0.0, 0.0, 1.0],
    })))
    .unwrap();
    let axis = part.features[0].id().to_owned();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(10.0, 0.0), Point2::new(20.0, 5.0))
        .unwrap();
    let r = sk.regions();
    let pr = ProfileRef::of(&r[0], r[0].interior_point());
    part.add_revolve(i, RevolveFeature::new(vec![pr], AxisRef::Work(axis)))
        .unwrap();
    part
}

fn coil_rib_r14() -> PartDocument {
    use cadcraft3d::part::work::LineRef;
    use cadcraft3d::part::{
        CoilAxis, CoilFeature, Operation, PlaneRef, RibFeature, WorkDef, WorkFeature, WorkPlaneDef,
    };
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::default();
    // A plate 40 × 30 × 4 with a 2 mm rim 6 high (an open tray).
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    part.sketches[k]
        .sketch
        .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(40.0, 30.0))
        .unwrap();
    let r = part.sketches[k].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    part.add_extrude(k, ExtrudeFeature::new(pr, 10.0)).unwrap();
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 10.0,
        })))
        .unwrap();
    let on = SketchPlacement {
        plane: PlaneRef::Work(wp),
        ..Default::default()
    };
    let k = part.create_sketch(on.clone(), &o).unwrap();
    part.sketches[k]
        .sketch
        .add_rectangle_two_point(Point2::new(2.0, 2.0), Point2::new(38.0, 28.0))
        .unwrap();
    let r = part.sketches[k].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    let mut cut = ExtrudeFeature::new(pr, 6.0);
    cut.operation = Operation::Cut;
    cut.direction = cadcraft3d::part::ExtentDirection::Flipped;
    part.add_extrude(k, cut).unwrap();
    let k = part.create_sketch(on, &o).unwrap();
    let l = part.sketches[k]
        .sketch
        .add_line(Point2::new(2.0, 15.0), Point2::new(38.0, 15.0));
    let c = part.sketches[k].sketch.add_point(Point2::new(20.0, 15.0));
    let mut web = RibFeature::new(vec![l], 2.0);
    web.boss.centers = vec![c];
    part.add_rib(k, web).unwrap();
    // A spring beside it.
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    part.sketches[k]
        .sketch
        .add_circle(Point2::new(-20.0, 1.0), 1.0)
        .unwrap();
    let r = part.sketches[k].sketch.regions();
    let pr = vec![ProfileRef::of(&r[0], r[0].interior_point())];
    let mut coil = CoilFeature::new(pr, CoilAxis::Line(LineRef::Origin(2)));
    coil.axis = CoilAxis::Line(LineRef::Origin(2));
    (coil.pitch, coil.revolutions, coil.left_hand) = (5.0, 2.5, true);
    coil.start.closed = true;
    coil.end.closed = true;
    part.add_coil(k, coil).unwrap();
    part
}

fn sweep_loft_r12() -> PartDocument {
    use cadcraft3d::part::{
        LoftFeature, LoftSection, Operation, PathRef, PlaneRef, SweepFeature, WorkDef, WorkFeature,
        WorkPlaneDef,
    };
    let mut part = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let a = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    part.sketches[a]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 4.0)
        .unwrap();
    let b = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &o)
        .unwrap();
    {
        let s = &mut part.sketches[b].sketch;
        let c = s.add_point(Point2::new(30.0, 0.0));
        let t = s.add_point(Point2::new(30.0, 30.0));
        let z = s.add_point(Point2::new(0.0, 0.0));
        s.add_arc(c, t, z).unwrap();
    }
    let r = part.sketches[a].sketch.regions();
    let path = PathRef::Sketch {
        sketch: part.sketches[b].id.clone(),
        curves: part.sketches[b]
            .sketch
            .entities()
            .map(|(id, _)| id)
            .collect(),
    };
    let def = SweepFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], path);
    part.add_sweep(a, def).unwrap();
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: -20.0,
        })))
        .unwrap();
    let c = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    part.sketches[c]
        .sketch
        .add_rectangle_two_point(Point2::new(-10.0, -10.0), Point2::new(10.0, 10.0))
        .unwrap();
    let d = part
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &o,
        )
        .unwrap();
    part.sketches[d]
        .sketch
        .add_rectangle_two_point(Point2::new(-5.0, -5.0), Point2::new(5.0, 5.0))
        .unwrap();
    let sec = |part: &PartDocument, k: usize| {
        let r = part.sketches[k].sketch.regions();
        LoftSection::Profile {
            sketch: part.sketches[k].id.clone(),
            profile: ProfileRef::of(&r[0], r[0].interior_point()),
        }
    };
    let mut loft = LoftFeature::new(vec![sec(&part, c), sec(&part, d)]);
    loft.operation = Operation::Join;
    part.add_loft(loft).unwrap();
    part
}

/// Revision 8: work features on curved faces and a UCS: a cylinder, a
/// tangent work plane parallel to YZ, an axis through the cylinder face, a
/// UCS lifted to the top with a boss sketched on its XY plane.
fn work_r8() -> PartDocument {
    use cadcraft3d::kernel::Surface;
    use cadcraft3d::part::{UcsDef, WorkAxisDef, WorkDef, WorkFeature, WorkPlaneDef};
    let mut part = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_circle(Point2::new(0.0, 0.0), 10.0).unwrap();
    let r = sk.regions();
    part.add_extrude(
        i,
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 20.0),
    )
    .unwrap();
    let face = part
        .body
        .faces()
        .find(|(_, f)| matches!(part.body.surface(f.surface), Some(Surface::Cylinder(_))))
        .and_then(|(_, f)| f.name.clone())
        .unwrap();
    part.add_work(WorkFeature::new(WorkDef::Plane(
        WorkPlaneDef::TangentParallel {
            face: face.clone(),
            base: cadcraft3d::part::PlaneRef::Origin(OriginPlane::YZ),
            other: false,
        },
    )))
    .unwrap();
    part.add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::RevolvedFace {
        face,
    })))
    .unwrap();
    part.add_work(WorkFeature::new(WorkDef::Ucs(UcsDef::Offsets {
        x: 0.0,
        y: 0.0,
        z: 20.0,
        rx: 0.0,
        ry: 0.0,
        rz: 0.3,
    })))
    .unwrap();
    let j = part
        .create_sketch(
            SketchPlacement {
                plane: cadcraft3d::part::PlaneRef::Work("UCS1:XY".into()),
                ..Default::default()
            },
            &o,
        )
        .unwrap();
    let sk = &mut part.sketches[j].sketch;
    sk.add_rectangle_two_point(Point2::new(-3.0, -2.0), Point2::new(3.0, 2.0))
        .unwrap();
    let r = sk.regions();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 5.0);
    ex.operation = cadcraft3d::part::Operation::Join;
    part.add_extrude(j, ex).unwrap();
    part
}

/// Revision 9: Face Draft Symmetric about a work plane, Parting Line from
/// a sketch (Asymmetric), Shell Center with Rounded Corners.
fn draft_r9() -> PartDocument {
    use cadcraft3d::part::{
        DraftExtent, DraftFeature, DraftType, PartingTool, PlaneRef, PullRef, ShellCorners,
        ShellDirection, ShellFeature, WorkDef, WorkFeature, WorkPlaneDef,
    };
    let mut part = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap();
    let wp = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 10.0,
        })))
        .unwrap();
    let face = |part: &PartDocument, name: &str, at: [f64; 3]| {
        let f = part.body.find_face(name).unwrap();
        cadcraft3d::part::shell::face_ref(&part.body, f, Some(Point3::from(at))).unwrap()
    };
    let mut d = DraftFeature::new(3f64.to_radians());
    d.draft_type = DraftType::FixedPlane;
    d.plane = Some(PlaneRef::Work(wp));
    d.extent = DraftExtent::Symmetric;
    d.faces.push(face(&part, "Box1:Front", [30.0, 0.0, 15.0]));
    d.faces.push(face(&part, "Box1:Back", [30.0, 40.0, 15.0]));
    part.add_draft(d).unwrap();
    let j = part
        .create_sketch(
            SketchPlacement::on_origin_plane(OriginPlane::YZ),
            &SketchOptions::default(),
        )
        .unwrap();
    {
        let sk = &mut part.sketches[j].sketch;
        let a = sk.add_point(Point2::new(-5.0, 6.0));
        let b = sk.add_point(Point2::new(45.0, 6.0));
        sk.add_line_between(a, b).unwrap();
    }
    let mut d = DraftFeature::new(2f64.to_radians());
    d.set_type(DraftType::PartingLine);
    d.pull = Some(PullRef::Plane(PlaneRef::Origin(OriginPlane::XY)));
    d.parting = Some(PartingTool::Sketch(part.sketches[j].id.clone()));
    d.extent = DraftExtent::Asymmetric;
    d.angle2 = 4f64.to_radians();
    d.faces.push(face(&part, "Box1:Left", [0.0, 20.0, 10.0]));
    d.faces.push(face(&part, "Box1:Right", [60.0, 20.0, 10.0]));
    part.add_draft(d).unwrap();
    let mut s = ShellFeature::new(2.0);
    s.direction = ShellDirection::Center;
    s.corners = ShellCorners::Rounded;
    s.remove.push(face(&part, "Box1:Top", [30.0, 20.0, 20.0]));
    part.add_shell(s).unwrap();
    part
}

/// Revision 11: Extrude / Revolve options from Inventor 2027 — primitives,
/// To an inclined work plane, an open profile (Match Shape), Revolve To a
/// plane through the axis with Minimum Solution.
/// Revision 13: Combine (Join, Keep Toolbody: the tool stays hidden) and
/// Split (Split Face of the top, Split Solid by an origin plane).
fn combine_split_r13() -> PartDocument {
    use cadcraft3d::part::{CombineFeature, PlaneRef, SplitFeature, SplitMethod, SplitToolRef};
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let i = part
        .create_sketch(
            cadcraft3d::part::SketchPlacement::on_origin_plane(OriginPlane::XY),
            &cadcraft3d::part::SketchOptions {
                auto_project_origin: false,
                ..Default::default()
            },
        )
        .unwrap();
    let sk = &mut part.sketches[i].sketch;
    sk.add_rectangle_two_point(
        cadcraft3d::sketch::Point2::new(30.0, 10.0),
        cadcraft3d::sketch::Point2::new(60.0, 20.0),
    )
    .unwrap();
    let r = sk.regions();
    let pr = vec![cadcraft3d::part::ProfileRef::of(
        &r[0],
        r[0].interior_point(),
    )];
    let tool = part
        .add_extrude(i, cadcraft3d::part::ExtrudeFeature::new(pr, 10.0))
        .unwrap();
    let mut c = CombineFeature::new();
    c.base = "Box1".into();
    c.tools = vec![tool];
    c.keep_tools = true;
    part.add_combine(c).unwrap();
    let mut s = SplitFeature::new(SplitMethod::SplitFace);
    s.all_faces = true;
    s.solid = "Box1".into();
    let wp = part
        .add_work(cadcraft3d::part::WorkFeature::new(
            cadcraft3d::part::WorkDef::Plane(cadcraft3d::part::WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::YZ),
                distance: 20.0,
            }),
        ))
        .unwrap();
    s.tool = Some(SplitToolRef::Plane(PlaneRef::Work(wp)));
    part.add_split(s).unwrap();
    let mut s = SplitFeature::new(SplitMethod::SplitSolid);
    let wp = part
        .add_work(cadcraft3d::part::WorkFeature::new(
            cadcraft3d::part::WorkDef::Plane(cadcraft3d::part::WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: 5.0,
            }),
        ))
        .unwrap();
    s.tool = Some(SplitToolRef::Plane(PlaneRef::Work(wp)));
    s.solid = "Box1".into();
    part.add_split(s).unwrap();
    part
}

fn extrude_options_r11() -> PartDocument {
    use cadcraft3d::part::primitive::add_primitive;
    use cadcraft3d::part::{
        AxisRef, Extent, LineRef, OpenProfile, Operation, PlaneRef, PrimitiveFeature,
        PrimitiveKind, RevolveExtent, RevolveFeature, TargetRef, WorkDef, WorkFeature,
        WorkPlaneDef,
    };
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let xy = || SketchPlacement::on_origin_plane(OriginPlane::XY);
    let mut part = PartDocument::default();
    let f = PrimitiveFeature::extrude(&part, 40.0);
    add_primitive(
        &mut part,
        PrimitiveKind::Box,
        xy(),
        &[Point2::new(40.0, 30.0), Point2::new(80.0, 60.0)],
        f,
    )
    .unwrap();
    let tilted = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Angle {
            base: PlaneRef::Origin(OriginPlane::XY),
            axis: LineRef::Origin(1),
            angle: 0.3,
        })))
        .unwrap();
    let top = part
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 40.0,
        })))
        .unwrap();
    let mut e = ExtrudeFeature::new(Vec::new(), 1.0);
    e.extent = Extent::To(TargetRef::Plane(PlaneRef::Work(tilted)));
    e.operation = Operation::Cut;
    add_primitive(
        &mut part,
        PrimitiveKind::Cylinder,
        SketchPlacement {
            plane: PlaneRef::Work(top),
            ..Default::default()
        },
        &[Point2::new(40.0, 30.0), Point2::new(48.0, 30.0)],
        PrimitiveFeature::Extrude(e),
    )
    .unwrap();
    // An open line across the block: cut one side off, through all.
    let i = part.create_sketch(xy(), &opts).unwrap();
    let l = part.sketches[i]
        .sketch
        .add_line(Point2::new(70.0, -5.0), Point2::new(70.0, 65.0));
    let mut cut = ExtrudeFeature::new(Vec::new(), 1.0);
    cut.open = Some(OpenProfile {
        curves: vec![l],
        flip: true,
        match_shape: true,
    });
    cut.extent = Extent::ThroughAll;
    cut.operation = Operation::Cut;
    part.add_extrude(i, cut).unwrap();
    // A ring beside it, revolved To the YZ plane (the nearer half).
    let j = part.create_sketch(xy(), &opts).unwrap();
    let sk = &mut part.sketches[j].sketch;
    sk.add_rectangle_two_point(Point2::new(100.0, 0.0), Point2::new(110.0, 10.0))
        .unwrap();
    let rg = sk.regions();
    let mut r = RevolveFeature::new(
        vec![ProfileRef::of(&rg[0], rg[0].interior_point())],
        AxisRef::Origin(1),
    );
    r.extent = RevolveExtent::To;
    r.to = Some(TargetRef::Plane(PlaneRef::Origin(OriginPlane::YZ)));
    r.minimum = true;
    r.operation = Operation::NewSolid;
    part.add_revolve(j, r).unwrap();
    part
}

/// Revision 23: a project with a box part and a drawing of it (a base view and
/// a projected view on an A3 sheet, a second A4 portrait sheet).
fn drawing_r23_project() -> Project {
    use cadcraft3d::document::DocRef;
    use cadcraft3d::drawing::{
        DrawingDocument, Orientation, SheetSize, ViewOrientation, ViewStyle,
    };
    let mut project = Project::new("DrawingR23");
    let part = project.add_document(
        "Part1",
        DocumentData::Part(PartDocument::with_box("Box1", [40.0, 20.0, 10.0]).unwrap()),
    );
    let mut d = DrawingDocument::default();
    let b = d
        .add_base_view(
            DocRef::local(part),
            ViewOrientation::Front,
            [120.0, 180.0],
            2.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.add_projected_view(b, [120.0, 80.0]).unwrap();
    d.new_sheet();
    d.sheets[1].size = SheetSize::A4;
    d.sheets[1].orientation = Orientation::Portrait;
    d.active_sheet = 0;
    project.add_document("Drawing1", DocumentData::Drawing(d));
    project
}

fn drawing_r23_bytes() -> Vec<u8> {
    let dir = std::env::temp_dir().join(format!("cadcraft-r23-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("drawing_r23.3dcadcraft");
    drawing_r23_project().save(&f).unwrap();
    let bytes = std::fs::read(&f).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    bytes
}

/// The revision 23 drawing reads back with its sheets and views.
#[test]
fn drawing_r23_reads() {
    let f = root().join("r23/drawing_r23.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    assert_eq!(d.sheets.len(), 2);
    assert_eq!(d.sheets[0].views.len(), 2);
    assert_eq!(d.sheets[1].dims(), (210.0, 297.0));
    assert_eq!(d.references().len(), 1);
    project.validate().unwrap();
}

/// Revision 25: an assembly of a plate and three blocks, its drawing with an
/// assembly base view, a parts list (a sort, a cell override, a custom row)
/// and a balloon.
fn drawing_r25_project() -> Project {
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::drawing::parts::{Balloon, CustomRow, PartsList, SortBy};
    use cadcraft3d::drawing::{AnnotationKind, DrawingDocument, ViewOrientation, ViewStyle};
    use cadcraft3d::kernel::Transform3;
    let mut project = Project::new("DrawingR25");
    let plate = project.add_document(
        "Plate",
        DocumentData::Part(PartDocument::with_box("Box1", [80.0, 50.0, 12.0]).unwrap()),
    );
    let block = project.add_document(
        "Block",
        DocumentData::Part(PartDocument::with_box("Box1", [10.0, 10.0, 30.0]).unwrap()),
    );
    let mut asm = AssemblyDocument::default();
    asm.place(DocRef::local(plate), "Plate", Transform3::identity(), true);
    for k in 0..3 {
        let t = Transform3::translation(10.0 + 25.0 * f64::from(k), 20.0, 12.0);
        asm.place(DocRef::local(block), "Block", t, false);
    }
    let a = project.add_document("Assembly1", DocumentData::Assembly(asm));
    let mut d = DrawingDocument::default();
    let v = d
        .add_base_view(
            DocRef::local(a),
            ViewOrientation::Front,
            [120.0, 180.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    let mut pl = PartsList::new(v, [405.0, 287.0]);
    pl.sort = Some(SortBy {
        column: "part_number".into(),
        ascending: true,
        renumber: true,
    });
    pl.set_override("Plate", "description", Some("Base plate".into()));
    pl.custom_rows.push(CustomRow {
        cells: [("description".to_owned(), "Grease".to_owned())].into(),
    });
    d.add_annotation(AnnotationKind::PartsList(pl));
    d.add_annotation(AnnotationKind::Balloon(Balloon {
        view: v,
        edge: "o2/Box1:E000-100".into(),
        along: 0.5,
        at: [-40.0, 40.0],
        shape: Default::default(),
        bom: Default::default(),
        text: None,
    }));
    project.add_document("Drawing1", DocumentData::Drawing(d));
    project
}

/// Revision 26: the four-flange tray of revision 22, its drawing with an
/// isometric folded view, a flat pattern view and a bend note on each bend.
fn drawing_r26_project() -> Project {
    use cadcraft3d::document::DocRef;
    use cadcraft3d::drawing::hlr::flat_lines;
    use cadcraft3d::drawing::{
        AnnotationKind, DrawingDocument, SheetView, ViewOrientation, ViewStyle,
    };
    let mut project = Project::new("DrawingR26");
    let part = sheet_r22();
    let lines = flat_lines(&part, &ViewOrientation::Top.frame(), None).unwrap();
    let id = project.add_document("Tray", DocumentData::Part(part));
    let mut d = DrawingDocument::default();
    d.add_base_view(
        DocRef::local(id),
        ViewOrientation::IsoTopRight,
        [110.0, 190.0],
        1.0,
        ViewStyle::HiddenShown,
    )
    .unwrap();
    let flat = d
        .add_base_view(
            DocRef::local(id),
            ViewOrientation::Top,
            [280.0, 160.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.sheets[0].views[1].sheet_metal = SheetView::Flat;
    for b in &lines.bends {
        d.add_annotation(AnnotationKind::BendNote {
            view: flat,
            bend: b.middle(),
            offset: [0.0, 0.0],
        });
    }
    project.add_document("Drawing1", DocumentData::Drawing(d));
    project
}

/// Revision 27: a box with a base view in a custom orientation (turned with
/// the ViewCube) and a projected view of it.
fn drawing_r27_project() -> Project {
    use cadcraft3d::document::DocRef;
    use cadcraft3d::drawing::{DrawingDocument, ViewOrientation, ViewStyle};
    let mut project = Project::new("DrawingR27");
    let id = project.add_document(
        "Block",
        DocumentData::Part(PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).unwrap()),
    );
    let mut d = DrawingDocument::default();
    let s = 0.5f64.sqrt();
    let v = d
        .add_base_view(
            DocRef::local(id),
            ViewOrientation::Custom {
                toward: [s, -s, 0.0],
                up: [0.0, 0.0, 1.0],
            },
            [120.0, 180.0],
            1.0,
            ViewStyle::HiddenShown,
        )
        .unwrap();
    d.add_projected_view(v, [240.0, 180.0]).unwrap();
    project.add_document("Drawing1", DocumentData::Drawing(d));
    project
}

/// Revision 28: the revision 26 tray drawing with a bend table of its flat
/// pattern view (alphabetic IDs, a reversed bend, the K-factor column).
fn drawing_r28_project() -> Project {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::bend_table::{BendTable, column};
    let mut project = drawing_r26_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let flat = d.sheets[0].views[1].id;
        let mut bt = BendTable::new(flat, [20.0, 80.0]);
        bt.alpha = true;
        bt.reversed = vec![1];
        bt.columns.push(column("bend_kfactor"));
        d.add_annotation(AnnotationKind::BendTable(bt));
    }
    project
}

fn drawing_r29_project() -> Project {
    use cadcraft3d::drawing::dimset::{DimSet, SetDir, SetKind};
    use cadcraft3d::drawing::dimtext::{DimFormat, TolMethod};
    use cadcraft3d::drawing::{AnnotationKind, DimKind, Dimension, PointRef, PointRole};
    let mut project = drawing_r28_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let v = d.sheets[0].views[1].id;
        let p = |edge: &str, role| PointRef {
            view: v,
            edge: edge.into(),
            role,
            other: None,
        };
        d.add_annotation(AnnotationKind::DimSet(DimSet {
            kind: SetKind::Ordinate,
            dir: SetDir::Vertical,
            points: vec![
                p("E1", PointRole::Start),
                p("E2", PointRole::End),
                p("E3", PointRole::Center),
            ],
            origin: 1,
            at: [60.0, 0.0],
        }));
        d.add_annotation(AnnotationKind::Dimension(Dimension {
            shift: 0.0,
            c: None,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
            dim: DimKind::Horizontal,
            a: p("E1", PointRole::Start),
            b: Some(p("E1", PointRole::End)),
            text: [0.0, -40.0],
            precision: 2,
            format: DimFormat {
                tol: TolMethod::FitsStacked,
                hole: "H7".into(),
                shaft: "g6".into(),
                ..Default::default()
            },
        }));
    }
    project
}

fn drawing_r32_project() -> Project {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::hole_table::{HoleScope, HoleTable};
    let mut project = drawing_r29_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let v = d.sheets[0].views[0].id;
        let mut ht = HoleTable::new(
            v,
            [-40.0, -25.0],
            [250.0, 280.0],
            HoleScope::Holes(vec!["Hole1:1".into(), "Hole1:2".into()]),
        );
        ht.tags = false;
        d.add_annotation(AnnotationKind::HoleTable(ht));
    }
    project
}

fn drawing_r33_project() -> Project {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::chamfer_note::ChamferNote;
    let mut project = drawing_r32_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let v = d.sheets[0].views[0].id;
        let mut n = ChamferNote::new(v, "E1", "E2", [30.0, 20.0]);
        n.format = Some("<DISTANCE1> X <DISTANCE2>".into());
        d.add_annotation(AnnotationKind::ChamferNote(n));
    }
    project
}

fn drawing_r36_project() -> Project {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::revision::{RevisionCloud, RevisionTable, RevisionTag, TagShape};
    use cadcraft3d::drawing::table::GeneralTable;
    let mut project = drawing_r33_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let v = d.sheets[0].views[0].id;
        let t = GeneralTable::from_csv(
            [20.0, 150.0],
            "NAME,QTY
Bolt,4
Nut,4
",
            true,
        )
        .unwrap();
        d.add_annotation(AnnotationKind::Table(t));
        let mut rt = RevisionTable {
            numeric: false,
            start: "A".into(),
            keep: Some(3),
            ..Default::default()
        }
        .place([250.0, 200.0], "2026-10-28");
        rt.add_revision("2026-10-29");
        rt.rows[1].description = "Hole moved".into();
        d.add_annotation(AnnotationKind::RevisionTable(rt));
        d.add_annotation(AnnotationKind::RevisionTag(RevisionTag {
            view: Some(v),
            at: [30.0, 20.0],
            tip: Some([10.0, 5.0]),
            rev: "B".into(),
            shape: TagShape::Hexagon,
        }));
        d.add_annotation(AnnotationKind::RevisionCloud(RevisionCloud {
            view: Some(v),
            pts: vec![[0.0, 0.0], [30.0, 0.0], [30.0, 20.0]],
            arc: 6.0,
        }));
    }
    project
}

fn drawing_r38_project() -> Project {
    use cadcraft3d::drawing::annot::ArrowSide;
    use cadcraft3d::drawing::{AnnotationKind, DimKind, Dimension, PointRef, PointRole};
    let mut project = drawing_r36_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let v = d.sheets[0].views[0].id;
        let p = |e: &str| PointRef {
            view: v,
            edge: e.into(),
            role: PointRole::Start,
            other: None,
        };
        d.add_annotation(AnnotationKind::Dimension(Dimension {
            dim: DimKind::Angle,
            a: p("E1"),
            b: Some(p("E2")),
            text: [15.0, 15.0],
            precision: 2,
            format: Default::default(),
            shift: 0.0,
            c: None,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
        }));
        d.add_annotation(AnnotationKind::Dimension(Dimension {
            dim: DimKind::Horizontal,
            a: p("E1"),
            b: Some(PointRef {
                role: PointRole::End,
                ..p("E1")
            }),
            text: [0.0, -30.0],
            precision: 2,
            format: Default::default(),
            shift: 12.5,
            c: None,
            arrows: [ArrowSide::Outside, ArrowSide::Auto],
            radial: Default::default(),
            hide_ext: [false; 2],
        }));
    }
    project
}

fn drawing_r39_project() -> Project {
    use cadcraft3d::drawing::ViewKind;
    let mut project = drawing_r38_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let b = d.sheets[0].views[0].id;
        d.add_section_view_line(
            b,
            &[[-20.0, -25.0], [-20.0, 0.0], [0.0, 0.0], [0.0, 25.0]],
            [250.0, 160.0],
        )
        .unwrap();
        assert!(
            d.sheets[0]
                .views
                .iter()
                .any(|v| matches!(&v.kind, ViewKind::Section { mid, .. } if mid.len() == 2))
        );
    }
    project
}

/// Revision 58: a frame member Between Points — from the vertex of the
/// box's top front edge at x = 0 to the back edge's vertex at x = 400 (the
/// top's diagonal, 500 long).
fn between_r58_project() -> Project {
    use cadcraft3d::assembly::frame::{
        InsertOptions, Skeleton, insert, skeleton_line, straight_edges,
    };
    use cadcraft3d::assembly::relation::GeomRef;
    use cadcraft3d::assembly::tree::Linked;
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::Transform3;
    use cadcraft3d::part::frame::Library;
    let sk = PartDocument::with_box("Box1", [400.0, 300.0, 200.0]).unwrap();
    let edge = |at: [f64; 3]| {
        let e = straight_edges(&sk, None)
            .into_iter()
            .find(|e| (0..3).all(|k| (e.hint[k] - at[k]).abs() < 1e-6))
            .unwrap();
        Skeleton::Edge(GeomRef::Edge {
            occurrence: 1,
            sub: Vec::new(),
            edge: e,
        })
    };
    let (front, back) = (edge([200.0, 0.0, 200.0]), edge([200.0, 300.0, 200.0]));
    let mut p = Project::new("BetweenR58");
    let skd = p.add_document("Skeleton", DocumentData::Part(sk.clone()));
    let mut a = AssemblyDocument::default();
    a.place(
        DocRef::local(skd),
        "Skeleton:1",
        Transform3::identity(),
        true,
    );
    let lf = skeleton_line(&p, &Linked::new(), &a, &front).unwrap();
    let lb = skeleton_line(&p, &Linked::new(), &a, &back).unwrap();
    let aid = p.add_document("Frame", DocumentData::Assembly(a));
    let s = Skeleton::Between {
        from: Box::new(front),
        from_end: u8::from(lf.1.x < lf.0.x),
        to: Box::new(back),
        to_end: u8::from(lb.1.x > lb.0.x),
    };
    let o = InsertOptions {
        family: "Square hollow section (EN 10219)".into(),
        size: "40x40x3".into(),
        material: Some("Steel S235".into()),
        orientation: Default::default(),
        corners: Default::default(),
        layout: Default::default(),
        appearance: None,
        appearance_to_part: false,
    };
    insert(
        &mut p,
        &Linked::new(),
        aid,
        &[s],
        &o,
        Library::builtin(),
        None,
    )
    .unwrap();
    p
}

/// Revision 72: Merge Frame Members — a line, a tangent arc and a line of one
/// sketch as one bent member (300 + a quarter of radius 150 long).
fn chain_r72_project() -> Project {
    use cadcraft3d::assembly::frame::{InsertOptions, Skeleton, insert};
    use cadcraft3d::assembly::tree::Linked;
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::Transform3;
    use cadcraft3d::part::frame::Library;
    use cadcraft3d::part::{OriginPlane, SketchOptions, SketchPlacement};
    use cadcraft3d::sketch::Point2;
    let mut sk = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = sk
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let s = &mut sk.sketches[i].sketch;
    let a = s.add_point(Point2::new(0.0, 200.0));
    let b = s.add_point(Point2::new(0.0, 0.0));
    let c = s.add_point(Point2::new(150.0, 0.0));
    let d = s.add_point(Point2::new(150.0, -150.0));
    let e = s.add_point(Point2::new(250.0, -150.0));
    let curves = [
        s.add_line_between(a, b).unwrap(),
        s.add_arc(c, b, d).unwrap(),
        s.add_line_between(d, e).unwrap(),
    ];
    let sketch = sk.sketches[i].id.clone();
    let mut p = Project::new("ChainR72");
    let skd = p.add_document("Skeleton", DocumentData::Part(sk));
    let mut asm = AssemblyDocument::default();
    asm.place(
        DocRef::local(skd),
        "Skeleton:1",
        Transform3::identity(),
        true,
    );
    let aid = p.add_document("Frame", DocumentData::Assembly(asm));
    let chain = Skeleton::Chain(
        curves
            .iter()
            .map(|&line| Skeleton::SketchLine {
                occurrence: 1,
                sub: Vec::new(),
                sketch: sketch.clone(),
                line,
            })
            .collect(),
    );
    let o = InsertOptions {
        family: "Square hollow section (EN 10219)".into(),
        size: "40x40x3".into(),
        material: Some("Steel S235".into()),
        orientation: Default::default(),
        corners: Default::default(),
        layout: Default::default(),
        appearance: None,
        appearance_to_part: false,
    };
    insert(
        &mut p,
        &Linked::new(),
        aid,
        &[chain],
        &o,
        Library::builtin(),
        None,
    )
    .unwrap();
    p
}

/// The revision 72 frame reads back and needs no rebuild: one member along
/// the three curves.
#[test]
fn chain_r72_reads() {
    use cadcraft3d::assembly::frame::solve;
    use cadcraft3d::assembly::tree::Linked;
    let f = root().join("r72/chain_r72.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let mut project = Project::load(&f).unwrap();
    let aid = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Assembly(_)))
        .unwrap()
        .id;
    let done = solve(&mut project, &Linked::new(), aid).unwrap();
    assert!(done.sick.is_empty(), "{:?}", done.sick);
    assert_eq!(done.moved, 0);
}

/// The revision 58 frame reads back: its member runs 500 between the points.
#[test]
fn between_r58_reads() {
    use cadcraft3d::assembly::frame::{length_of, solve};
    use cadcraft3d::assembly::tree::Linked;
    let f = root().join("r58/between_r58.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let mut project = Project::load(&f).unwrap();
    let aid = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Assembly(_)))
        .unwrap()
        .id;
    assert_eq!(solve(&mut project, &Linked::new(), aid).unwrap().moved, 0);
    let len = project
        .documents()
        .iter()
        .filter_map(|d| match &d.data {
            DocumentData::Part(p) if d.name.starts_with("SHS") => length_of(p),
            _ => None,
        })
        .next()
        .unwrap();
    assert!((len - 500.0).abs() < 1e-6, "{len}");
}

/// Revision 60: a break out of the base view whose depth follows a line
/// sketched in the section view (`BreakOutDepth::ToSketch`).
fn drawing_r60_project() -> Project {
    use cadcraft3d::drawing::{BreakOut, BreakOutDepth};
    let mut project = drawing_r39_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let (b, other) = (d.sheets[0].views[0].id, d.sheets[0].views[1].id);
        let out = BreakOut {
            profile: vec![vec![
                [-10.0, -10.0],
                [10.0, -10.0],
                [10.0, 10.0],
                [-10.0, 10.0],
            ]],
            depth: BreakOutDepth::ToSketch {
                view: other,
                line: [[-30.0, 8.0], [30.0, 2.0]],
                sketch: None,
            },
            section_all: false,
            sketch: None,
            suppressed: false,
        };
        assert_eq!(d.add_break_out(b, out), Some(0));
    }
    project
}

/// Revision 65: a Draft View with a sketch, a sketch of the base view and
/// one on the sheet (spec 4.12).
fn drawing_r65_project() -> Project {
    use cadcraft3d::drawing::view_sketch::ViewSketch;
    use cadcraft3d::sketch::Point2;
    let line = |a: [f64; 2], b: [f64; 2]| {
        let mut s = ViewSketch::default();
        let p = s.0.add_point(Point2::new(a[0], a[1]));
        let q = s.0.add_point(Point2::new(b[0], b[1]));
        s.0.add_line_between(p, q).unwrap();
        s
    };
    let mut project = drawing_r39_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let base = d.sheets[0].views[0].id;
        let draft = d
            .add_draft_view([330.0, 230.0], 0.5, Some("DRAFT".into()), true)
            .unwrap();
        d.add_sketch(Some(draft), line([0.0, 0.0], [80.0, 40.0]))
            .unwrap();
        d.add_sketch(Some(base), line([-20.0, -20.0], [20.0, 20.0]))
            .unwrap();
        d.add_sketch(None, line([20.0, 20.0], [120.0, 20.0]))
            .unwrap();
    }
    project
}

fn drawing_r67_project() -> Project {
    use cadcraft3d::drawing::resources::{Definition, PlacedSymbol};
    use cadcraft3d::drawing::view_sketch::ViewSketch;
    use cadcraft3d::sketch::Point2;
    let mut sketch = ViewSketch::default();
    let p = sketch.0.add_point(Point2::new(0.0, 0.0));
    let q = sketch.0.add_point(Point2::new(20.0, 10.0));
    sketch.0.add_line_between(p, q).unwrap();
    let mut def = Definition::new("Mark", sketch, Vec::new());
    def.insertion = Some([0.0, 0.0]);
    def.connections = vec![[20.0, 10.0]];
    let mut project = drawing_r65_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        d.add_symbol(def).unwrap();
        d.add_annotation(cadcraft3d::drawing::AnnotationKind::Symbol(PlacedSymbol {
            name: "Mark".into(),
            at: [60.0, 60.0],
            scale: 2.0,
            rotate: 0.5,
            fixed: true,
            leader: vec![[30.0, 30.0]],
            leader_hidden: false,
            prompts: Vec::new(),
        }))
        .unwrap();
    }
    project
}

/// The revision 67 drawing reads back with its symbol and instance.
fn drawing_r69_project() -> Project {
    use cadcraft3d::drawing::annot::{Dimension, PointRef, PointRole};
    use cadcraft3d::drawing::{AnnotationKind, DimKind};
    let mut project = drawing_r67_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    let p = |edge: &str, role, other: Option<&str>| PointRef {
        view: 1,
        edge: edge.into(),
        role,
        other: other.map(Into::into),
    };
    let dim = |dim, a, b, c| {
        AnnotationKind::Dimension(Dimension {
            dim,
            a,
            b,
            c,
            text: [0.0, 40.0],
            precision: 2,
            format: Default::default(),
            shift: 0.0,
            arrows: Default::default(),
            radial: Default::default(),
            hide_ext: [false; 2],
        })
    };
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        for k in [
            dim(
                DimKind::AngleThree,
                p("E1", PointRole::Mid, None),
                Some(p("E2", PointRole::Quadrant(1), None)),
                Some(p("E3", PointRole::Tangent(true), None)),
            ),
            dim(
                DimKind::ArcLength,
                p("E4", PointRole::Center, None),
                None,
                None,
            ),
            dim(
                DimKind::ArcAngle,
                p("E4", PointRole::Center, None),
                None,
                None,
            ),
            dim(
                DimKind::LinearDiameter,
                p("E5", PointRole::Intersection, Some("E6")),
                Some(p("E7", PointRole::Start, None)),
                None,
            ),
        ] {
            d.add_annotation(k).unwrap();
        }
    }
    project
}

fn drawing_r70_project() -> Project {
    use cadcraft3d::drawing::fields;
    use cadcraft3d::drawing::resources::Definition;
    use cadcraft3d::drawing::view_sketch::{DrawingText, TextAnchor, ViewSketch};
    let mut project = drawing_r69_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    let text = DrawingText {
        at: [0.0, 0.0],
        height: 3.5,
        anchor: TextAnchor::Left,
        angle: 0.0,
        pieces: fields::parse("<Parameter: d0> <Physical: Mass>"),
    };
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        d.add_title_block(Definition::new("Block", ViewSketch::default(), vec![text]))
            .unwrap();
    }
    project
}

#[test]
fn drawing_r70_reads() {
    use cadcraft3d::drawing::fields::{Field, PhysicalField, Piece};
    let f = root().join("r70/drawing_r70.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let pieces = &d.resources.title_blocks[0].texts[0].pieces;
    assert!(pieces.contains(&Piece::Field(Field::Parameter("d0".into()))));
    assert!(pieces.contains(&Piece::Field(Field::Physical(PhysicalField::Mass))));
}

#[test]
fn drawing_r69_reads() {
    use cadcraft3d::drawing::annot::PointRole;
    use cadcraft3d::drawing::{AnnotationKind, DimKind};
    let f = root().join("r69/drawing_r69.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let dims: Vec<_> = d.sheets[0]
        .annotations
        .iter()
        .filter_map(|a| match &a.kind {
            AnnotationKind::Dimension(x) => Some(x.clone()),
            _ => None,
        })
        .collect();
    let of = |k| dims.iter().find(|x| x.dim == k).expect("the dimension");
    let three = of(DimKind::AngleThree);
    assert_eq!(three.a.role, PointRole::Mid);
    assert_eq!(three.b.as_ref().unwrap().role, PointRole::Quadrant(1));
    assert_eq!(three.c.as_ref().unwrap().role, PointRole::Tangent(true));
    of(DimKind::ArcLength);
    of(DimKind::ArcAngle);
    let across = of(DimKind::LinearDiameter);
    assert_eq!(across.a.role, PointRole::Intersection);
    assert_eq!(across.a.other.as_deref(), Some("E6"));
}

#[test]
fn drawing_r67_reads() {
    let f = root().join("r67/drawing_r67.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    assert_eq!(d.resources.symbols.len(), 1);
    assert_eq!(d.resources.symbols[0].insertion, Some([0.0, 0.0]));
    let placed = d.sheets[0].annotations.iter().find_map(|a| match &a.kind {
        cadcraft3d::drawing::AnnotationKind::Symbol(s) => Some(s.clone()),
        _ => None,
    });
    let s = placed.expect("the symbol");
    assert_eq!((s.scale, s.rotate, s.fixed), (2.0, 0.5, true));
    assert_eq!(s.leader, vec![[30.0, 30.0]]);
}

/// The revision 65 drawing reads back with its Draft View and sketches.
#[test]
fn drawing_r65_reads() {
    use cadcraft3d::drawing::ViewKind;
    let f = root().join("r65/drawing_r65.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let s = &d.sheets[0];
    let draft = s
        .views
        .iter()
        .find(|v| v.kind == ViewKind::Draft)
        .expect("draft view");
    assert_eq!(draft.identifier, "DRAFT");
    assert_eq!(draft.sketches.len(), 1);
    assert_eq!(s.views[0].sketches.len(), 1);
    assert_eq!(s.sketches.len(), 1);
    assert_eq!(s.sketches[0].name, "Sketch1");
    assert_eq!(d.next_sketch_id, 4);
}

/// The revision 60 drawing reads back with its To Sketch break out.
#[test]
fn drawing_r60_reads() {
    use cadcraft3d::drawing::BreakOutDepth;
    let f = root().join("r60/drawing_r60.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let b = &d.sheets[0].views[0].break_outs[0];
    assert!(matches!(
        b.depth,
        BreakOutDepth::ToSketch { line, .. } if line == [[-30.0, 8.0], [30.0, 2.0]]
    ));
}

/// Revision 59: a Freeform Plane 40 × 20 on XY (4 × 4 faces) with its middle point 10 up.
fn freeform_r59() -> PartDocument {
    use cadcraft3d::part::freeform::FreeformOp;
    use cadcraft3d::part::{BodyOp, BodyOpFeature, PlaneRef};
    let mut p = PartDocument::default();
    let mut op = FreeformOp::plane(PlaneRef::Origin(OriginPlane::XY), 40.0, 20.0);
    op.set_offset(2, 2, [0.0, 0.0, 10.0]);
    p.add_body_op(BodyOpFeature::new(BodyOp::Freeform(op)))
        .unwrap();
    p
}

/// The revision 59 Freeform reads back: its sheet rises in the middle, below the pulled point.
#[test]
fn freeform_r59_reads() {
    let f = root().join("r59/freeform_r59.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let mut p = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Part(p) => Some(p.clone()),
            _ => None,
        })
        .unwrap();
    p.regenerate().unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let zmax = p
        .exact_bodies
        .0
        .iter()
        .find(|s| s.name.as_deref() == Some("Freeform1"))
        .unwrap()
        .triangles()
        .unwrap()
        .into_iter()
        .flatten()
        .map(|q| q.z)
        .fold(f64::MIN, f64::max);
    assert!(zmax > 2.0 && zmax < 10.0, "{zmax}");
}

/// A font of one glyph with straight and curved sides, a hole, for revision 63.
struct R63Font;

impl cadcraft3d::sketch::text::GlyphSource for R63Font {
    fn glyph(&self, _: char) -> Option<(f64, cadcraft3d::sketch::text::Glyph)> {
        use cadcraft3d::sketch::text::TextSeg::{Cubic, Line};
        let outer = vec![
            Line([[0.0, 0.0], [0.8, 0.0]]),
            Cubic([[0.8, 0.0], [1.0, 0.3], [1.0, 0.7], [0.8, 1.0]]),
            Line([[0.8, 1.0], [0.0, 1.0]]),
            Line([[0.0, 1.0], [0.0, 0.0]]),
        ];
        let hole = vec![
            Line([[0.2, 0.2], [0.2, 0.8]]),
            Line([[0.2, 0.8], [0.6, 0.8]]),
            Line([[0.6, 0.8], [0.6, 0.2]]),
            Line([[0.6, 0.2], [0.2, 0.2]]),
        ];
        Some((1.1, vec![outer, hole]))
    }
}

/// Revision 63: a text extruded from a plate's top; the outlines are in the file, no font needed.
fn text_r63() -> PartDocument {
    use cadcraft3d::part::{ExtrudeFeature, ProfileRef, SketchOptions, SketchPlacement};
    use cadcraft3d::sketch::text::TextSpec;
    let mut part = PartDocument::with_box("Box1", [100.0, 60.0, 20.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let plane = part.sketches[i].sketch.plane.clone();
    let at = plane.project(&nalgebra::Point3::new(10.0, 40.0, 20.0));
    part.sketches[i]
        .sketch
        .add_text(at, 0.0, TextSpec::new("AA", "Fixture Font", 10.0), &R63Font)
        .unwrap();
    let r: Vec<ProfileRef> = part.sketches[i]
        .sketch
        .regions()
        .iter()
        .map(|r| ProfileRef::of(r, r.interior_point()))
        .collect();
    let mut ex = ExtrudeFeature::new(r, 2.0);
    ex.operation = cadcraft3d::part::Operation::Join;
    part.add_extrude(i, ex).unwrap();
    part
}

/// Revision 67: a work axis on another component's edge and a work point on its vertex.
fn work_context_r68() -> PartDocument {
    use cadcraft3d::document::DocumentId;
    use cadcraft3d::kernel::Point3;
    use cadcraft3d::part::context::{ContextCurve, ContextGeom, ContextRef, ContextSource};
    use cadcraft3d::part::{LineRef, PointRef, WorkAxisDef, WorkDef, WorkFeature, WorkPointDef};
    let mut part = PartDocument::with_box("Box1", [20.0, 20.0, 10.0]).unwrap();
    let source = |vertex: Option<&str>| ContextSource {
        vertex: vertex.map(str::to_owned),
        assembly: DocumentId::new_random(),
        target: vec![2],
        path: vec![1],
        face: "Box1:Top".into(),
        edge: None,
        hint: [0.0, 0.0, 30.0],
        label: "Base:1".into(),
    };
    let line = part.add_context(ContextRef {
        id: String::new(),
        source: source(None),
        geom: ContextGeom::Curve {
            curve: ContextCurve::Line {
                a: Point3::new(0.0, 0.0, 30.0),
                b: Point3::new(50.0, 0.0, 30.0),
            },
        },
    });
    let point = part.add_context(ContextRef {
        id: String::new(),
        source: source(Some("Box1:V101")),
        geom: ContextGeom::Point {
            point: Point3::new(50.0, 40.0, 30.0),
        },
    });
    part.add_work(WorkFeature::new(WorkDef::Axis(WorkAxisDef::OnLine {
        line: LineRef::Context(line),
    })))
    .unwrap();
    part.add_work(WorkFeature::new(WorkDef::Point(WorkPointDef::OnPoint {
        point: PointRef::Context(point),
    })))
    .unwrap();
    part
}

/// Revision 71: a box revolved about its own vertical edge (a quarter
/// ring joined), a hole copied by a Sketch Driven Pattern and by a pattern
/// along an arc (one copy suppressed), and a Ø6 tube swept along a 3D
/// sketch with a bend.
fn part_completion_r71() -> PartDocument {
    use cadcraft3d::part::sketch3d::Sketch3d;
    use cadcraft3d::part::{
        AxisRef, Extent, ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PathRef,
        PatternFeature, PatternKind, ProfileRef, RevolveExtent, RevolveFeature, SketchOptions,
        SketchPlacement, SweepFeature,
    };
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    // The vertical edge at x = 40, y = 0.
    let b = &part.body;
    let edge = b
        .edges()
        .find_map(|(id, e)| {
            let d = b.edge_direction(id)?.normalize();
            let (p, q) = (b.vertex(e.start)?.point, b.vertex(e.end)?.point);
            let on = |p: &Point3| (p.x - 40.0).abs() < 1e-9 && p.y.abs() < 1e-9;
            (d.z.abs() > 0.999 && on(&p) && on(&q)).then(|| e.name.clone())?
        })
        .unwrap();
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts)
        .unwrap();
    part.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(40.0, 0.0), Point2::new(50.0, 20.0))
        .unwrap();
    let r = part.sketches[i].sketch.regions();
    let mut rv = RevolveFeature::new(
        vec![ProfileRef::of(&r[0], r[0].interior_point())],
        AxisRef::Edge(edge),
    );
    rv.extent = RevolveExtent::Angle;
    rv.angle = std::f64::consts::FRAC_PI_2;
    rv.operation = Operation::NewSolid;
    part.add_revolve(i, rv).unwrap();
    // A through hole r 3 at (10, 10) from the top.
    let j = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let pl = part.sketches[j].sketch.plane.clone();
    let at = |x: Real, y: Real| pl.project(&Point3::new(x, y, 20.0));
    part.sketches[j]
        .sketch
        .add_circle(at(10.0, 10.0), 3.0)
        .unwrap();
    let r = part.sketches[j].sketch.regions();
    let mut ex = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 1.0);
    ex.operation = Operation::Cut;
    ex.extent = Extent::ThroughAll;
    ex.direction = ExtentDirection::Flipped;
    part.add_extrude(j, ex).unwrap();
    let hole = part.features.last().unwrap().id().to_owned();
    // Sketch Driven: centre points at (10, 10) (the original) and (30, 20).
    let k = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    for (x, y) in [(10.0, 10.0), (30.0, 20.0)] {
        let q = part.sketches[k]
            .sketch
            .plane
            .project(&Point3::new(x, y, 20.0));
        part.sketches[k].sketch.add_center_point(q);
    }
    let mut p = PatternFeature::sketch_driven();
    p.features = vec![hole.clone()];
    p.kind = PatternKind::Sketch {
        sketch: Some(part.sketches[k].id.clone()),
        base: None,
    };
    part.add_pattern(p).unwrap();
    // Along a line of the top face, 3 instances 8 mm apart, the third off.
    let m = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let pl = part.sketches[m].sketch.plane.clone();
    let line = part.sketches[m].sketch.add_line(
        pl.project(&Point3::new(10.0, 10.0, 20.0)),
        pl.project(&Point3::new(10.0, 28.0, 20.0)),
    );
    let mut p = PatternFeature::rectangular();
    p.features = vec![hole];
    if let PatternKind::Rectangular { first, .. } = &mut p.kind {
        first.path = Some(PathRef::Sketch {
            sketch: part.sketches[m].id.clone(),
            curves: vec![line],
        });
        first.count = 3;
        first.spacing = 8.0;
    }
    p.suppressed = vec![3];
    part.add_pattern(p).unwrap();
    // A tube along a 3D sketch: (0, -20, 0) → (0, -20, 40) → (30, -20, 40), bend r 8.
    let mut s3 = Sketch3d::new("Sketch3D1", "3D Sketch1");
    let a = s3.add_point(Point3::new(0.0, -20.0, 0.0), false);
    let b = s3.add_point(Point3::new(0.0, -20.0, 40.0), false);
    let c = s3.add_point(Point3::new(30.0, -20.0, 40.0), false);
    s3.add_line(a, b).unwrap();
    s3.add_line(b, c).unwrap();
    s3.add_bend(b, 8.0).unwrap();
    part.sketches3d.push(s3);
    let n = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts)
        .unwrap();
    part.sketches[n]
        .sketch
        .add_circle(Point2::new(0.0, -20.0), 3.0)
        .unwrap();
    let r = part.sketches[n].sketch.regions();
    let mut sw = SweepFeature::new(
        vec![ProfileRef::of(&r[0], r[0].interior_point())],
        PathRef::Sketch3d {
            sketch: "Sketch3D1".into(),
        },
    );
    sw.operation = Operation::NewSolid;
    part.add_sweep(n, sw).unwrap();
    part
}

/// Revision 73: slots on a 40 × 30 × 20 box — a round-ended one through all
/// with a counterbore, and a sharp-cornered blind one turned 90°.
fn slot_r73() -> PartDocument {
    use cadcraft3d::part::hole::{HoleCenter, SlotCorners};
    use cadcraft3d::part::{HoleFeature, HoleSpec, SeatType, Termination};
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let (i, ids) = part
        .create_hole_sketch(
            "Box1:Top",
            &[Point3::new(20.0, 8.0, 20.0), Point3::new(20.0, 22.0, 20.0)],
        )
        .unwrap();
    let sketch = part.sketches[i].id.clone();
    let mut s = HoleSpec::slot(6.0, 20.0);
    s.seat = SeatType::Counterbore;
    s.seat_diameter = 10.0;
    s.seat_depth = 3.0;
    let mut def = HoleFeature::new(s);
    def.sketch = sketch.clone();
    def.centers = vec![HoleCenter::Point(ids[0])];
    part.add_hole(def).unwrap();
    let mut s = HoleSpec::slot(4.0, 12.0);
    s.termination = Termination::Distance;
    s.depth = 6.0;
    let sl = s.slot.as_mut().unwrap();
    sl.corners = SlotCorners::Sharp;
    sl.rotation = std::f64::consts::FRAC_PI_2;
    let mut def = HoleFeature::new(s);
    def.sketch = sketch;
    def.centers = vec![HoleCenter::Point(ids[1])];
    part.add_hole(def).unwrap();
    part
}

/// Revision 74: a 40 × 30 × 20 box with a Ø10 bore through its top and a
/// simplified model state (`BodyOp::Simplify`, every hole removed) active.
fn simplify_r74() -> PartDocument {
    use cadcraft3d::part::simplify::{Removal, SimplifySpec};
    use cadcraft3d::part::{Extent, ExtentDirection, Operation};
    let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let j = part
        .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
        .unwrap();
    let plane = part.sketches[j].sketch.plane.clone();
    let c = plane.project(&Point3::new(20.0, 15.0, 20.0));
    part.sketches[j].sketch.add_circle(c, 5.0).unwrap();
    let rg = part.sketches[j].sketch.regions();
    let hole: Vec<ProfileRef> = rg
        .iter()
        .filter(|r| r.area() < 100.0)
        .map(|r| ProfileRef::of(r, r.interior_point()))
        .collect();
    let mut cut = ExtrudeFeature::new(hole, 1.0);
    cut.operation = Operation::Cut;
    cut.extent = Extent::ThroughAll;
    cut.direction = ExtentDirection::Flipped;
    part.add_extrude(j, cut).unwrap();
    let spec = SimplifySpec {
        holes: Removal::all(),
        ..Default::default()
    };
    part.add_simplified_variant(spec, None).unwrap();
    part
}

#[test]
fn simplify_r74_reads() {
    use cadcraft3d::part::{BodyOp, Feature};
    let f = root().join("r74/simplify_r74.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let part = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Part(p) => Some(p.clone()),
            _ => None,
        })
        .expect("a part");
    assert!(part.features.iter().any(|f| matches!(
        f,
        Feature::BodyOp(b) if matches!(b.op, BodyOp::Simplify(_))
    )));
    assert_eq!(part.variants.list.len(), 2);
}

#[test]
fn slot_r73_reads() {
    use cadcraft3d::part::Feature;
    let f = root().join("r73/slot_r73.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let part = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Part(p) => Some(p.clone()),
            _ => None,
        })
        .expect("a part");
    let slots = part
        .features
        .iter()
        .filter(|f| matches!(f, Feature::Hole(h) if h.is_slot()))
        .count();
    assert_eq!(slots, 2);
}

#[test]
fn part_completion_r71_reads() {
    use cadcraft3d::part::{AxisRef, Feature, PathRef, PatternKind};
    let f = root().join("r71/part_r71.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let part = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Part(p) => Some(p.clone()),
            _ => None,
        })
        .expect("a part");
    assert!(
        part.features
            .iter()
            .any(|f| matches!(f, Feature::Revolve(r) if matches!(r.axis, AxisRef::Edge(_))))
    );
    assert!(
        part.features.iter().any(
            |f| matches!(f, Feature::Pattern(p) if matches!(p.kind, PatternKind::Sketch { .. }))
        )
    );
    assert!(
        part.features
            .iter()
            .any(|f| matches!(f, Feature::Pattern(p) if p.suppressed == [3]))
    );
    assert!(
        part.features
            .iter()
            .any(|f| matches!(f, Feature::Sweep(s) if matches!(s.path, PathRef::Sketch3d { .. })))
    );
    assert_eq!(part.sketches3d.len(), 1);
    assert_eq!(part.sketches3d[0].bends.len(), 1);
}

/// Revision 64: a wall with a thread boss, a snap fit hook, a rest and a grill, then a rule fillet.
fn plastic_r64() -> PartDocument {
    use cadcraft3d::part::plastic::boss::BossOp;
    use cadcraft3d::part::plastic::grill::GrillOp;
    use cadcraft3d::part::plastic::rest::RestOp;
    use cadcraft3d::part::plastic::rule_fillet::{FilletRule, RuleFilletOp, RuleRow};
    use cadcraft3d::part::plastic::snap_fit::SnapFitOp;
    use cadcraft3d::part::work::WorkPlaneDef;
    use cadcraft3d::part::{
        BodyOp, BodyOpFeature, OriginPlane, PlaneRef, SketchOptions, SketchPlacement, WorkDef,
        WorkFeature,
    };
    use nalgebra::Point2;
    let mut part = PartDocument::with_box("Box1", [100.0, 60.0, 3.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let sketch_at = |part: &mut PartDocument, z: f64| {
        let wp = part
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: z,
            })))
            .unwrap();
        part.create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &opts,
        )
        .unwrap()
    };
    let i = sketch_at(&mut part, 20.0);
    part.sketches[i]
        .sketch
        .add_center_point(Point2::new(80.0, 15.0));
    let op = BossOp::new(part.sketches[i].id.clone());
    let boss = part
        .add_body_op(BodyOpFeature::new(BodyOp::Boss(op)))
        .unwrap();
    let i = sketch_at(&mut part, 3.0);
    part.sketches[i]
        .sketch
        .add_center_point(Point2::new(80.0, 45.0));
    let mut op = SnapFitOp::new(part.sketches[i].id.clone());
    op.extend = false;
    part.add_body_op(BodyOpFeature::new(BodyOp::SnapFit(op)))
        .unwrap();
    let i = sketch_at(&mut part, 8.0);
    part.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(40.0, 20.0), Point2::new(60.0, 40.0))
        .unwrap();
    let op = RestOp::new(part.sketches[i].id.clone(), 1.0);
    part.add_body_op(BodyOpFeature::new(BodyOp::Rest(op)))
        .unwrap();
    let i = sketch_at(&mut part, -5.0);
    part.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(5.0, 10.0), Point2::new(30.0, 50.0))
        .unwrap();
    let op = GrillOp::new(part.sketches[i].id.clone());
    part.add_body_op(BodyOpFeature::new(BodyOp::Grill(op)))
        .unwrap();
    part.add_body_op(BodyOpFeature::new(BodyOp::RuleFillet(RuleFilletOp {
        rows: vec![RuleRow::features(vec![boss], FilletRule::AgainstPart, 0.5)],
        exclude_faces: Vec::new(),
        remove_merged: false,
    })))
    .unwrap();
    part
}

/// Revision 62: a plate with a pad embossed from its top and a pocket engraved into it.
fn emboss_r62() -> PartDocument {
    use cadcraft3d::part::emboss::{EmbossKind, EmbossOp};
    use cadcraft3d::part::{BodyOp, BodyOpFeature, SketchOptions, SketchPlacement};
    let mut part = PartDocument::with_box("Box1", [100.0, 60.0, 20.0]).unwrap();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    for (a, b, style) in [
        ((10.0, 10.0), (40.0, 30.0), EmbossKind::EmbossFromFace),
        ((60.0, 10.0), (90.0, 30.0), EmbossKind::EngraveFromFace),
    ] {
        let i = part
            .create_sketch(SketchPlacement::on_face("Box1:Top"), &opts)
            .unwrap();
        let plane = part.sketches[i].sketch.plane.clone();
        let p = |(x, y): (f64, f64)| plane.project(&nalgebra::Point3::new(x, y, 20.0));
        part.sketches[i]
            .sketch
            .add_rectangle_two_point(p(a), p(b))
            .unwrap();
        let mut op = EmbossOp::new(part.sketches[i].id.clone(), 2.0);
        op.style = style;
        part.add_body_op(BodyOpFeature::new(BodyOp::Emboss(op)))
            .unwrap();
    }
    part
}

/// Revision 61: a chamfered hex bolt and a nut as one `BodyOp::Axial` each
/// (the numbers written out: a library table may change).
fn axial_r61() -> PartDocument {
    use cadcraft3d::part::axial::{AxialCone, AxialOp, AxialRun, AxialShape};
    use cadcraft3d::part::{BodyOp, BodyOpFeature};
    let (r, c, s, k, l) = (4.0, 0.8, 13.0, 5.3, 30.0);
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    part.add_body_op(BodyOpFeature::new(BodyOp::Axial(AxialOp {
        runs: vec![
            AxialRun::turned(
                &[
                    (r - c, -l, ""),
                    (r, -l + c, "EndChamfer"),
                    (r, 0.0, "Shank"),
                ],
                Some("Seat"),
            ),
            AxialRun {
                shape: AxialShape::Hexagon {
                    across: s,
                    z0: 0.0,
                    z1: k,
                    role: "Flat".to_owned(),
                    sides: 6,
                    start_cone: None,
                    end_cone: Some(AxialCone {
                        radius: 0.475 * s,
                        slope: 30f64.to_radians().tan(),
                        role: "HeadChamfer".to_owned(),
                    }),
                },
                after: Some("Top".to_owned()),
            },
        ],
        first_cap: Some("End".to_owned()),
        closed: false,
        holes: Vec::new(),
        tee: None,
        bend: None,
        rolling: Vec::new(),
    })))
    .unwrap();
    part
}

/// Revision 57: a frame member mitred at both ends, one `BodyOp::Prism`
/// (an SHS 40x40x3, 400 long on its axis, ends at 45°).
fn prism_r57() -> PartDocument {
    use cadcraft3d::kernel::Vector3;
    use cadcraft3d::part::frame::{EndCut, Library};
    let s = Library::builtin()
        .find("Square hollow section (EN 10219)", "40x40x3")
        .unwrap()
        .clone();
    let cuts = [
        EndCut {
            point: Point3::origin(),
            normal: Vector3::new(1.0, 0.0, -1.0).normalize(),
        },
        EndCut {
            point: Point3::new(0.0, 0.0, 400.0),
            normal: Vector3::new(1.0, 0.0, 1.0).normalize(),
        },
    ];
    s.member_part_cut(400.0, [41.0, 41.0], &cuts, &[], Some("Steel S235"))
        .unwrap()
}

/// Revision 49: a frame Notch. A flat bar 40x5 up the Y axis ends on the
/// axis of an RHS 100x50x4 along X and is notched by it (Basic Profile,
/// offset 5). Returns the project and the bar's occurrence.
fn notch_r49_project() -> (Project, u32) {
    use cadcraft3d::assembly::frame::{InsertOptions, Skeleton, Treatment, add_treatments, insert};
    use cadcraft3d::assembly::tree::Linked;
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::Transform3;
    use cadcraft3d::part::frame::Library;
    let mut sk = PartDocument::default();
    let o = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let i = sk
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
        .unwrap();
    let s = &mut sk.sketches[i].sketch;
    let up = s.add_line(Point2::new(0.0, 0.0), Point2::new(0.0, 400.0));
    let across = s.add_line(Point2::new(-300.0, 400.0), Point2::new(300.0, 400.0));
    let sid = sk.sketches[i].id.clone();
    let mut p = Project::new("NotchR49");
    let skd = p.add_document("Skeleton", DocumentData::Part(sk));
    let mut a = AssemblyDocument::default();
    a.place(
        DocRef::local(skd),
        "Skeleton:1",
        Transform3::identity(),
        true,
    );
    let aid = p.add_document("Frame", DocumentData::Assembly(a));
    let line = |line| Skeleton::SketchLine {
        occurrence: 1,
        sub: Vec::new(),
        sketch: sid.clone(),
        line,
    };
    let mut opts = InsertOptions {
        family: "Flat bar (EN 10058)".into(),
        size: "40x5".into(),
        material: Some("Steel S235".into()),
        orientation: Default::default(),
        corners: Default::default(),
        layout: Default::default(),
        appearance: None,
        appearance_to_part: false,
    };
    let linked = Linked::new();
    let (fid, bar) = insert(
        &mut p,
        &linked,
        aid,
        &[line(up)],
        &opts,
        Library::builtin(),
        None,
    )
    .unwrap();
    opts.family = "Rectangular hollow section (EN 10219)".into();
    opts.size = "100x50x4".into();
    let (_, rhs) = insert(
        &mut p,
        &linked,
        aid,
        &[line(across)],
        &opts,
        Library::builtin(),
        Some(fid),
    )
    .unwrap();
    let t = Treatment::Notch {
        notched: bar[0],
        by: rhs[0],
        offset: 5.0,
    };
    add_treatments(&mut p, &linked, aid, vec![t]).unwrap();
    (p, bar[0])
}

/// The revision 49 frame reads back with its notch, and the bar is 30 mm
/// short of the RHS axis (25 half width + 5 offset) when solved again.
#[test]
fn notch_r49_reads() {
    use cadcraft3d::assembly::frame::{Treatment, solve};
    use cadcraft3d::assembly::tree::Linked;
    let f = root().join("r49/notch_r49.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let mut project = Project::load(&f).unwrap();
    let (aid, bar, t) = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Assembly(a) => {
                let t = a.frames.first()?.treatments.first()?.clone();
                let Treatment::Notch { notched, .. } = t else {
                    return None;
                };
                Some((d.id, notched, t))
            }
            _ => None,
        })
        .expect("a frame with a notch");
    assert!(matches!(t, Treatment::Notch { offset, .. } if (offset - 5.0).abs() < 1e-12));
    // Rebuilding from scratch: the member must be cut again.
    if let Some(DocumentData::Assembly(a)) = project.document_mut(aid).map(|d| &mut d.data) {
        for m in &mut a.frames[0].members {
            m.built = None;
        }
    }
    solve(&mut project, &Linked::new(), aid).unwrap();
    let doc = match project.document(aid).map(|d| &d.data) {
        Some(DocumentData::Assembly(a)) => a.find(bar).unwrap().component.document,
        _ => panic!("no assembly"),
    };
    let Some(DocumentData::Part(part)) = project.document(doc).map(|d| &d.data) else {
        panic!("no bar");
    };
    let v = volume(part);
    assert!((v - 200.0 * 370.0).abs() < 1e-3 * 200.0 * 370.0, "{v}");
}

/// Revision 66: a bolted connection (`AssemblyDocument::bolts`) and its hole
/// (`BodyOp::BoltHole` in the assembly's tools part, the first part of the
/// file so the volume check reads it): an M8 x 35 hex bolt, two washers and
/// a nut through two 10 mm plates.
/// Revision 75: a Component Pattern at Placements (spec 3.7a): a block
/// copied from the first plate's centre onto two other plates' centres.
fn pattern_placements_r75() -> Project {
    use cadcraft3d::assembly::pattern::{Anchor, Layout, Lookup};
    use cadcraft3d::assembly::relation::{GeomRef, OriginItem};
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::Transform3;
    let mut p = Project::new("PatternPlacementsR75");
    let plate = p.add_document(
        "Plate",
        DocumentData::Part(PartDocument::with_box("Box1", [40.0, 40.0, 5.0]).unwrap()),
    );
    let block = p.add_document(
        "Block",
        DocumentData::Part(PartDocument::with_box("Box1", [5.0, 5.0, 10.0]).unwrap()),
    );
    let mut a = AssemblyDocument::default();
    let plates: Vec<u32> = [(0.0, 0.0), (60.0, 0.0), (0.0, 60.0)]
        .iter()
        .map(|&(x, y)| {
            a.place(
                DocRef::local(plate),
                "Plate",
                Transform3::translation(x, y, 0.0),
                true,
            )
        })
        .collect();
    let b = a.place(
        DocRef::local(block),
        "Block",
        Transform3::translation(0.0, 0.0, 5.0),
        false,
    );
    let o = |occurrence: u32, item: OriginItem| GeomRef::Origin {
        occurrence,
        sub: Vec::new(),
        item,
    };
    let at = |k: usize| Anchor {
        plane: Some(o(plates[k], OriginItem::XyPlane)),
        point: o(plates[k], OriginItem::Center),
        orient: None,
    };
    let layout = Layout::Placements {
        reference: at(0),
        places: vec![at(1), at(2)],
    };
    let local = |r: &GeomRef| match r {
        GeomRef::Origin { item, .. } => Ok(item.geom()),
        _ => Err("origin only".to_owned()),
    };
    a.add_pattern(vec![b], layout, &Lookup::geometry(&local))
        .unwrap();
    p.add_document("Assembly1", DocumentData::Assembly(a));
    p
}

/// The revision 75 pattern reads back with its places and copies.
#[test]
fn pattern_placements_r75_reads() {
    use cadcraft3d::assembly::pattern::Layout;
    let f = root().join("r75/pattern_placements_r75.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let a = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Assembly(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(a.patterns.len(), 1);
    let p = &a.patterns[0];
    assert!(matches!(&p.layout, Layout::Placements { places, .. } if places.len() == 2));
    assert_eq!(p.elements.len(), 2);
    let copy = a.find(p.elements[1].occurrences[0]).unwrap();
    let c = copy.transform * Point3::origin();
    assert!((c - Point3::new(0.0, 60.0, 5.0)).norm() < 1e-9, "{c}");
}

/// Revision 78: a Component Pattern along a path (spec 6.1 §3.14): a block
/// copied twice along the plate's front top edge, turned with it.
fn pattern_path_r78() -> Project {
    use cadcraft3d::assembly::pattern::{Layout, Lookup, PathOrient};
    use cadcraft3d::assembly::relation::{self, GeomRef};
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::Transform3;
    let mut p = Project::new("PatternPathR78");
    let plate_part = PartDocument::with_box("Box1", [40.0, 40.0, 5.0]).unwrap();
    let plate = p.add_document("Plate", DocumentData::Part(plate_part.clone()));
    let block = p.add_document(
        "Block",
        DocumentData::Part(PartDocument::with_box("Box1", [5.0, 5.0, 10.0]).unwrap()),
    );
    let mut a = AssemblyDocument::default();
    let plate_occ = a.place(DocRef::local(plate), "Plate", Transform3::identity(), true);
    let b = a.place(
        DocRef::local(block),
        "Block",
        Transform3::translation(0.0, 0.0, 5.0),
        false,
    );
    let edge = GeomRef::Edge {
        occurrence: plate_occ,
        sub: Vec::new(),
        edge: EdgeRef {
            faces: ["Box1:Front".into(), "Box1:Top".into()],
            hint: [20.0, 0.0, 5.0],
        },
    };
    let layout = Layout::Path {
        path: edge,
        flip: false,
        count: 3,
        spacing: 15.0,
        orient: PathOrient::Follow,
    };
    let local = |r: &GeomRef| relation::resolve_in(&plate_part, r);
    let path = |r: &GeomRef| relation::path_in(&plate_part, r);
    let look = Lookup {
        local: &local,
        feature: &|_, _| Err("none".to_owned()),
        path: &path,
    };
    a.add_pattern(vec![b], layout, &look).unwrap();
    p.add_document("Assembly1", DocumentData::Assembly(a));
    p
}

/// The revision 78 pattern reads back with its path and copies.
#[test]
fn pattern_path_r78_reads() {
    use cadcraft3d::assembly::pattern::{Layout, PathOrient};
    let f = root().join("r78/pattern_path_r78.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let a = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Assembly(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(a.patterns.len(), 1);
    let p = &a.patterns[0];
    assert!(matches!(
        &p.layout,
        Layout::Path {
            count: 3,
            orient: PathOrient::Follow,
            ..
        }
    ));
    assert_eq!(p.elements.len(), 2);
    let source = a.find(p.sources[0]).unwrap().transform * Point3::origin();
    let far = a.find(p.elements[1].occurrences[0]).unwrap().transform * Point3::origin();
    assert!(
        ((far - source).norm() - 30.0).abs() < 1e-6,
        "{far} {source}"
    );
}

/// Revision 76: the three symbols of machined part drawings.
fn drawing_r76_project() -> Project {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::gdt::{
        Characteristic, ControlFrame, FrameRow, Mark, MarkSymbol, SurfaceTexture, SurfaceType,
    };
    let mut project = drawing_r67_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        for (at, tip, mark) in [
            (
                [100.0, 100.0],
                None,
                Mark::SurfaceTexture(SurfaceTexture {
                    kind: SurfaceType::Removal,
                    a: "Ra 1.6".into(),
                    lay: "=".into(),
                    ..Default::default()
                }),
            ),
            (
                [140.0, 100.0],
                Some([120.0, 90.0]),
                Mark::ControlFrame(ControlFrame {
                    rows: vec![FrameRow {
                        symbol: Characteristic::Position,
                        tolerance: "Ø0.1".into(),
                        datums: vec!["A".into(), "B".into()],
                    }],
                    note: "4x".into(),
                }),
            ),
            (
                [80.0, 120.0],
                Some([80.0, 105.0]),
                Mark::Datum { letter: "A".into() },
            ),
        ] {
            d.add_annotation(AnnotationKind::Mark(MarkSymbol {
                view: None,
                at,
                tip,
                mark,
            }))
            .unwrap();
        }
    }
    project
}

/// Revision 77: an Overlay View over the revision 76 drawing's base view.
fn drawing_r77_project() -> Project {
    let mut project = drawing_r76_project();
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Drawing(_)))
        .map(|d| d.id)
        .unwrap();
    if let Some(DocumentData::Drawing(d)) = project.document_mut(id).map(|d| &mut d.data) {
        let base = d.sheets[0].views[0].id;
        d.add_overlay_view(base, 1, None).unwrap();
    }
    project
}

/// The revision 77 drawing reads back with its overlay.
#[test]
fn drawing_r77_reads() {
    use cadcraft3d::drawing::ViewKind;
    let f = root().join("r77/drawing_r77.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(d) => Some(d.clone()),
            _ => None,
        })
        .unwrap();
    assert!(
        d.sheets[0]
            .views
            .iter()
            .any(|v| matches!(v.kind, ViewKind::Overlay { position: 1, .. }))
    );
}

/// The revision 76 drawing reads back with its three symbols.
#[test]
fn drawing_r76_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::gdt::Mark;
    let f = root().join("r76/drawing_r76.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(d) => Some(d.clone()),
            _ => None,
        })
        .unwrap();
    let marks: Vec<&Mark> = d.sheets[0]
        .annotations
        .iter()
        .filter_map(|a| match &a.kind {
            AnnotationKind::Mark(m) => Some(&m.mark),
            _ => None,
        })
        .collect();
    assert_eq!(marks.len(), 3);
    assert!(matches!(marks[0], Mark::SurfaceTexture(s) if s.a == "Ra 1.6"));
    assert!(matches!(marks[1], Mark::ControlFrame(f) if f.rows[0].datums.len() == 2));
    assert!(matches!(marks[2], Mark::Datum { letter } if letter == "A"));
}

fn bolted_r66() -> Project {
    use cadcraft3d::assembly::bolted::{
        self, Axis, BoltFastener, BoltKind, BoltedConnection, Making, Placement, Placing, Role,
    };
    use cadcraft3d::assembly::features::AsmFeatures;
    use cadcraft3d::assembly::relation::GeomRef;
    use cadcraft3d::document::{AssemblyDocument, DocRef};
    use cadcraft3d::kernel::{Transform3, Vector3};
    use cadcraft3d::part::hole::FastenerFit;
    use cadcraft3d::part::standards::{ISO_METRIC, Standards};
    let mut p = Project::new("BoltedR66");
    let tools = p.add_document("Top Features", DocumentData::Part(PartDocument::default()));
    let plate = p.add_document(
        "Plate",
        DocumentData::Part(PartDocument::with_box("Box1", [120.0, 80.0, 10.0]).unwrap()),
    );
    let member = |p: &mut Project, family: &str, size: &str| {
        let s = cadcraft3d::components::samples::all()
            .into_iter()
            .find(|s| s.family == family && s.size == size)
            .unwrap();
        DocRef::local(p.add_document(&s.size, DocumentData::Part(s.part().unwrap())))
    };
    let bolt = member(&mut p, "ISO 4017", "M8 x 35");
    let washer = member(&mut p, "ISO 7089", "8");
    let nut = member(&mut p, "ISO 4032", "M8");
    let mut a = AssemblyDocument::default();
    let t = a.place(
        DocRef::local(tools),
        "Assembly Features",
        Transform3::identity(),
        true,
    );
    if let Some(o) = a.find_mut(t) {
        o.visible = false;
    }
    a.features = Some(AsmFeatures {
        occurrence: t,
        participants: Default::default(),
    });
    let lower = a.place(DocRef::local(plate), "Plate", Transform3::identity(), true);
    let upper = a.place(
        DocRef::local(plate),
        "Plate",
        Transform3::translation(0.0, 0.0, 10.0),
        true,
    );
    let asm = p.add_document("Top", DocumentData::Assembly(a));
    let h = bolted::hole_sizes(Standards::global(), ISO_METRIC, "M8", FastenerFit::Normal).unwrap();
    let lay = bolted::layout(
        BoltKind::ThroughAll,
        20.0,
        0.0,
        8.0,
        &[0.0, 1.6],
        &[1.6, 6.8],
    );
    let axis = Axis {
        at: Point3::new(60.0, 40.0, 20.0),
        dir: -Vector3::z(),
        length: 20.0,
    };
    let face = |occurrence: u32, name: &str, z: Real| GeomRef::Face {
        occurrence,
        sub: Vec::new(),
        name: name.into(),
        hint: [60.0, 40.0, z],
    };
    let parts = [
        (bolt, "ISO 4017 M8 x 35", Role::Bolt, false, lay.head[0]),
        (washer, "ISO 7089 8", Role::Washer, false, lay.head[1]),
        (washer, "ISO 7089 8", Role::Washer, true, lay.nut[0]),
        (nut, "ISO 4032 M8", Role::Nut, true, lay.nut[1]),
    ];
    let m = Making {
        drills: Vec::new(),
        instances: vec![bolted::Instance::new(
            axis,
            bolted::hole_ops(&axis, BoltKind::ThroughAll, &h, 0.0),
            &[vec![upper], vec![lower]],
            &[],
        )],
        start_plane: (Point3::new(0.0, 0.0, 20.0), Vector3::z()),
        end_plane: (Point3::new(0.0, 0.0, 0.0), -Vector3::z()),
        fasteners: parts
            .iter()
            .map(|(c, name, _, nut_side, offset)| Placing {
                component: *c,
                name: (*name).into(),
                nut_side: *nut_side,
                offset: *offset,
            })
            .collect(),
        record: BoltedConnection {
            id: 0,
            name: String::new(),
            kind: BoltKind::ThroughAll,
            placement: Placement::Concentric,
            start: face(upper, "Box1:Top", 10.0),
            references: Vec::new(),
            distances: [10.0, 10.0],
            spread: bolted::Spread::One,
            fit: Default::default(),
            seat: Default::default(),
            length: None,
            end: face(lower, "Box1:Bottom", 0.0),
            end_auto: true,
            thread: ISO_METRIC.into(),
            size: "M8".into(),
            fasteners: parts
                .iter()
                .map(|(_, name, role, nut_side, _)| BoltFastener {
                    occurrence: 0,
                    instance: 0,
                    nut_side: *nut_side,
                    role: *role,
                    family: name.rsplit_once(' ').map_or(*name, |x| x.0).to_owned(),
                    standard: "ISO".into(),
                })
                .collect(),
            holes: Vec::new(),
            drilled: Vec::new(),
            free_turn: false,
            calc: None,
        },
    };
    bolted::make(&mut p, asm, m).unwrap();
    p
}

/// The revision 66 bolted connection reads back: its record, its four
/// fasteners with their relationships and the hole's participants.
#[test]
fn bolted_r66_reads() {
    let f = root().join("r66/bolted_r66.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let a = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Assembly(a) => Some(a.clone()),
            _ => None,
        })
        .unwrap();
    assert_eq!(a.bolts.len(), 1);
    let b = &a.bolts[0];
    assert_eq!(b.size, "M8");
    assert_eq!(b.fasteners.len(), 4);
    assert!(b.fasteners.iter().all(|f| a.find(f.occurrence).is_some()));
    assert_eq!(a.constraints.len(), 8);
    let parts = &a.features.as_ref().unwrap().participants[&b.holes[0]];
    assert_eq!(parts.len(), 2);
}

/// The revision 39 drawing reads back with its offset section's line.
#[test]
fn drawing_r39_reads() {
    use cadcraft3d::drawing::ViewKind;
    let f = root().join("r39/drawing_r39.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let line = d.sheets[0]
        .views
        .iter()
        .find_map(|v| match &v.kind {
            ViewKind::Section { .. } => v.kind.section_line(),
            _ => None,
        })
        .expect("a section view");
    assert_eq!(
        line,
        [[-20.0, -25.0], [-20.0, 0.0], [0.0, 0.0], [0.0, 25.0]]
    );
}

/// The revision 38 drawing reads back with its angular dimension and a
/// slid text with an outside arrowhead.
#[test]
fn drawing_r38_reads() {
    use cadcraft3d::drawing::annot::ArrowSide;
    use cadcraft3d::drawing::{AnnotationKind, DimKind};
    let f = root().join("r38/drawing_r38.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let dims: Vec<_> = d.sheets[0]
        .annotations
        .iter()
        .filter_map(|a| match &a.kind {
            AnnotationKind::Dimension(x) => Some(x.clone()),
            _ => None,
        })
        .collect();
    assert!(dims.iter().any(|x| x.dim == DimKind::Angle));
    assert!(
        dims.iter()
            .any(|x| x.shift == 12.5 && x.arrows == [ArrowSide::Outside, ArrowSide::Auto])
    );
}

/// The revision 36 drawing reads back with its general table and revisions.
#[test]
fn drawing_r36_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::revision::TagShape;
    let f = root().join("r36/drawing_r36.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let anns = &d.sheets[0].annotations;
    let table = anns
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::Table(t) => Some(t.clone()),
            _ => None,
        })
        .expect("a general table");
    assert_eq!(table.rows, [["Bolt", "4"], ["Nut", "4"]]);
    let rt = anns
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::RevisionTable(t) => Some(t.clone()),
            _ => None,
        })
        .expect("a revision table");
    assert_eq!(rt.active_rev(), "B");
    assert_eq!((rt.numeric, rt.keep), (false, Some(3)));
    assert_eq!(rt.rows[1].description, "Hole moved");
    assert!(anns.iter().any(|a| matches!(&a.kind,
        AnnotationKind::RevisionTag(t) if t.shape == TagShape::Hexagon && t.rev == "B")));
    assert!(anns.iter().any(|a| matches!(&a.kind,
        AnnotationKind::RevisionCloud(c) if c.pts.len() == 3 && c.arc == 6.0)));
}

/// The revision 33 drawing reads back with its chamfer note.
#[test]
fn drawing_r33_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    let f = root().join("r33/drawing_r33.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let n = d.sheets[0]
        .annotations
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::ChamferNote(n) => Some(n.clone()),
            _ => None,
        })
        .expect("a chamfer note");
    assert_eq!((n.chamfer.as_str(), n.reference.as_str()), ("E1", "E2"));
    assert_eq!(n.format(), "<DISTANCE1> X <DISTANCE2>");
}

/// The revision 32 drawing reads back with its hole table.
#[test]
fn drawing_r32_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::hole_table::HoleScope;
    let f = root().join("r32/drawing_r32.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let ht = d.sheets[0]
        .annotations
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::HoleTable(h) => Some(h.clone()),
            _ => None,
        })
        .expect("a hole table");
    assert!(matches!(&ht.scope, HoleScope::Holes(k) if k.len() == 2));
    assert!(!ht.tags);
    assert_eq!(ht.columns.len(), 4);
    project.validate().unwrap();
}

/// The revision 29 drawing reads back with its ordinate set and the
/// toleranced dimension.
#[test]
fn drawing_r29_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    use cadcraft3d::drawing::dimset::SetKind;
    let f = root().join("r29/drawing_r29.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let anns = &d.sheets[0].annotations;
    let set = anns
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::DimSet(s) => Some(s.clone()),
            _ => None,
        })
        .expect("a dimension set");
    assert_eq!(set.kind, SetKind::Ordinate);
    assert_eq!((set.points.len(), set.origin), (3, 1));
    assert!(anns.iter().any(|a| matches!(
        &a.kind,
        AnnotationKind::Dimension(x) if x.format.hole == "H7" && x.format.shaft == "g6"
    )));
    project.validate().unwrap();
}

/// The revision 28 drawing reads back with its bend table.
#[test]
fn drawing_r28_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    let f = root().join("r28/drawing_r28.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let bt = d.sheets[0]
        .annotations
        .iter()
        .find_map(|a| match &a.kind {
            AnnotationKind::BendTable(b) => Some(b.clone()),
            _ => None,
        })
        .expect("a bend table");
    assert!(bt.alpha);
    assert_eq!(bt.reversed, vec![1]);
    assert_eq!(bt.columns.len(), 5);
    project.validate().unwrap();
}

/// The revision 27 drawing reads back with its custom orientation.
#[test]
fn drawing_r27_reads() {
    use cadcraft3d::drawing::{ViewKind, ViewOrientation};
    let f = root().join("r27/drawing_r27.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let ViewKind::Base { orientation, .. } = &d.sheets[0].views[0].kind else {
        panic!("a base view first")
    };
    let ViewOrientation::Custom { toward, .. } = orientation else {
        panic!("a custom orientation")
    };
    assert!((toward[0] - 0.5f64.sqrt()).abs() < 1e-12);
    assert_eq!(d.sheets[0].views.len(), 2);
    project.validate().unwrap();
}

/// The revision 26 drawing reads back with its flat pattern view and notes.
#[test]
fn drawing_r26_reads() {
    use cadcraft3d::drawing::{AnnotationKind, SheetView};
    let f = root().join("r26/drawing_r26.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    assert_eq!(d.sheets[0].views[1].sheet_metal, SheetView::Flat);
    let notes = d.sheets[0]
        .annotations
        .iter()
        .filter(|a| matches!(a.kind, AnnotationKind::BendNote { .. }))
        .count();
    assert_eq!(notes, 4);
    project.validate().unwrap();
}

/// The revision 25 drawing reads back with its parts list and balloon.
#[test]
fn drawing_r25_reads() {
    use cadcraft3d::drawing::AnnotationKind;
    let f = root().join("r25/drawing_r25.3dcadcraft");
    if !f.exists() {
        return; // written by CADCRAFT_WRITE_COMPAT=1 with the others
    }
    let project = Project::load(&f).unwrap();
    let d = project
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            DocumentData::Drawing(x) => Some(x.clone()),
            _ => None,
        })
        .expect("a drawing");
    let anns = &d.sheets[0].annotations;
    let Some(AnnotationKind::PartsList(pl)) = anns.first().map(|a| &a.kind) else {
        panic!("a parts list first")
    };
    assert_eq!(pl.overrides.len(), 1);
    assert_eq!(pl.custom_rows.len(), 1);
    assert!(matches!(
        anns.get(1).map(|a| &a.kind),
        Some(AnnotationKind::Balloon(_))
    ));
    project.validate().unwrap();
}

#[test]
fn old_files_still_open() {
    let write = std::env::var_os("CADCRAFT_WRITE_COMPAT").is_some();
    let exp_path = root().join("expected.json");
    let mut expected: BTreeMap<String, Expect> = std::fs::read_to_string(&exp_path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    if write {
        let f = root().join("r1/features_r1.3dcadcraft");
        if !f.exists() {
            let mut project = Project::new("FeaturesR1");
            project.add_document("Part1", DocumentData::Part(features_r1()));
            project.save(&f).unwrap();
        }
        let f = root().join("r2/partial_chamfer_r2.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("PartialR2");
            project.add_document("Part1", DocumentData::Part(partial_r2()));
            project.save(&f).unwrap();
        }
        let f = root().join("r4/draft_r4.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("DraftR4");
            project.add_document("Part1", DocumentData::Part(draft_r4()));
            project.save(&f).unwrap();
        }
        let f = root().join("r5/pattern_r5.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("PatternR5");
            project.add_document("Part1", DocumentData::Part(pattern_r5()));
            project.save(&f).unwrap();
        }
        let f = root().join("r13/combine_split_r13.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("CombineSplitR13");
            project.add_document("Part1", DocumentData::Part(combine_split_r13()));
            project.save(&f).unwrap();
        }
        let f = root().join("r11/extrude_options_r11.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ExtrudeOptionsR11");
            project.add_document("Part1", DocumentData::Part(extrude_options_r11()));
            project.save(&f).unwrap();
        }
        let f = root().join("r10/hole_r10.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("HoleR10");
            project.add_document("Part1", DocumentData::Part(hole_r10()));
            project.save(&f).unwrap();
        }
        let f = root().join("r6/hole_r6.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("HoleR6");
            project.add_document("Part1", DocumentData::Part(hole_r6()));
            project.save(&f).unwrap();
        }
        let f = root().join("r7/history_r7.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("HistoryR7");
            project.add_document("Part1", DocumentData::Part(history_r7()));
            project.save(&f).unwrap();
        }
        let f = root().join("r8/work_r8.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("WorkR8");
            project.add_document("Part1", DocumentData::Part(work_r8()));
            project.save(&f).unwrap();
        }
        let f = root().join("r23/drawing_r23.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(&f, drawing_r23_bytes()).unwrap();
        }
        let f = root().join("r25/drawing_r25.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r25_project().save(&f).unwrap();
        }
        let f = root().join("r26/drawing_r26.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r26_project().save(&f).unwrap();
        }
        let f = root().join("r27/drawing_r27.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r27_project().save(&f).unwrap();
        }
        let f = root().join("r28/drawing_r28.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r28_project().save(&f).unwrap();
        }
        let f = root().join("r29/drawing_r29.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r29_project().save(&f).unwrap();
        }
        let f = root().join("r31/thicken_r31.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ThickenR31");
            project.add_document("Part1", DocumentData::Part(thicken_r31()));
            project.save(&f).unwrap();
        }
        let f = root().join("r32/drawing_r32.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r32_project().save(&f).unwrap();
        }
        let f = root().join("r33/drawing_r33.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r33_project().save(&f).unwrap();
        }
        let f = root().join("r39/drawing_r39.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r39_project().save(&f).unwrap();
        }
        let f = root().join("r60/drawing_r60.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r60_project().save(&f).unwrap();
        }
        let f = root().join("r65/drawing_r65.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r65_project().save(&f).unwrap();
        }
        let f = root().join("r67/drawing_r67.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r67_project().save(&f).unwrap();
        }
        let f = root().join("r69/drawing_r69.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r69_project().save(&f).unwrap();
        }
        let f = root().join("r70/drawing_r70.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r70_project().save(&f).unwrap();
        }
        let f = root().join("r38/drawing_r38.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r38_project().save(&f).unwrap();
        }
        let f = root().join("r36/drawing_r36.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r36_project().save(&f).unwrap();
        }
        let f = root().join("r37/surfaces_r37.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SurfacesR37");
            project.add_document("Part1", DocumentData::Part(surfaces_r37()));
            project.save(&f).unwrap();
        }
        let f = root().join("r47/context_curve_r47.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ContextCurveR47");
            project.add_document("Part1", DocumentData::Part(context_curve_r47()));
            project.save(&f).unwrap();
        }
        let f = root().join("r51/context_spline_r51.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ContextSplineR51");
            project.add_document("Part1", DocumentData::Part(context_spline_r51()));
            project.save(&f).unwrap();
        }
        let f = root().join("r56/lofted_flange_r56.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("LoftedFlangeR56");
            project.add_document("Part1", DocumentData::Part(lofted_flange_r56()));
            project.save(&f).unwrap();
        }
        let f = root().join("r55/contour_roll_r55.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ContourRollR55");
            project.add_document("Part1", DocumentData::Part(contour_roll_r55()));
            project.save(&f).unwrap();
        }
        let f = root().join("r53/flange_between_r53.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("FlangeBetweenR53");
            project.add_document("Part1", DocumentData::Part(flange_between_r53()));
            project.save(&f).unwrap();
        }
        let f = root().join("r52/cut_to_next_r52.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("CutToNextR52");
            project.add_document("Part1", DocumentData::Part(cut_to_next_r52()));
            project.save(&f).unwrap();
        }
        let f = root().join("r50/rip_r50.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("RipR50");
            project.add_document("Part1", DocumentData::Part(rip_r50()));
            project.save(&f).unwrap();
        }
        let f = root().join("r66/bolted_r66.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            bolted_r66().save(&f).unwrap();
        }
        let f = root().join("r75/pattern_placements_r75.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            pattern_placements_r75().save(&f).unwrap();
        }
        let f = root().join("r76/drawing_r76.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r76_project().save(&f).unwrap();
        }
        let f = root().join("r77/drawing_r77.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            drawing_r77_project().save(&f).unwrap();
        }
        let f = root().join("r78/pattern_path_r78.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            pattern_path_r78().save(&f).unwrap();
        }
        let f = root().join("r74/simplify_r74.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SimplifyR74");
            project.add_document("Part1", DocumentData::Part(simplify_r74()));
            project.save(&f).unwrap();
        }
        let f = root().join("r73/slot_r73.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SlotR73");
            project.add_document("Part1", DocumentData::Part(slot_r73()));
            project.save(&f).unwrap();
        }
        let f = root().join("r71/part_r71.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("PartR71");
            project.add_document("Part1", DocumentData::Part(part_completion_r71()));
            project.save(&f).unwrap();
        }
        let f = root().join("r68/work_context_r68.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("WorkContextR68");
            project.add_document("Part1", DocumentData::Part(work_context_r68()));
            project.save(&f).unwrap();
        }
        let f = root().join("r64/plastic_r64.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("PlasticR64");
            project.add_document("Part1", DocumentData::Part(plastic_r64()));
            project.save(&f).unwrap();
        }
        let f = root().join("r63/text_r63.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("TextR63");
            project.add_document("Part1", DocumentData::Part(text_r63()));
            project.save(&f).unwrap();
        }
        let f = root().join("r62/emboss_r62.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("EmbossR62");
            project.add_document("Part1", DocumentData::Part(emboss_r62()));
            project.save(&f).unwrap();
        }
        let f = root().join("r61/axial_r61.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("AxialR61");
            project.add_document("Part1", DocumentData::Part(axial_r61()));
            project.save(&f).unwrap();
        }
        let f = root().join("r59/freeform_r59.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("FreeformR59");
            project.add_document("Part1", DocumentData::Part(freeform_r59()));
            project.save(&f).unwrap();
        }
        let f = root().join("r72/chain_r72.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            chain_r72_project().save(&f).unwrap();
        }
        let f = root().join("r58/between_r58.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            between_r58_project().save(&f).unwrap();
        }
        let f = root().join("r57/prism_r57.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("PrismR57");
            project.add_document("Part1", DocumentData::Part(prism_r57()));
            project.save(&f).unwrap();
        }
        let f = root().join("r49/notch_r49.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            notch_r49_project().0.save(&f).unwrap();
        }
        let f = root().join("r48/unfold_r48.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("UnfoldR48");
            project.add_document("Part1", DocumentData::Part(unfold_r48()));
            project.save(&f).unwrap();
        }
        let f = root().join("r46/recognize_r46.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("RecognizeR46");
            project.add_document("Part1", DocumentData::Part(recognize_r46()));
            project.save(&f).unwrap();
        }
        let f = root().join("r45/bend_r45.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("BendR45");
            project.add_document("Part1", DocumentData::Part(bend_r45()));
            project.save(&f).unwrap();
        }
        let f = root().join("r43/hems_r43.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("HemsR43");
            project.add_document("Part1", DocumentData::Part(hems_r43()));
            project.save(&f).unwrap();
        }
        let f = root().join("r41/loft_edges_r41.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("LoftEdgesR41");
            project.add_document("Part1", DocumentData::Part(loft_edges_r41()));
            project.save(&f).unwrap();
        }
        let f = root().join("r54/mesh_r54.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("MeshR54");
            project.add_document("Part1", DocumentData::Part(mesh_r54()));
            project.save(&f).unwrap();
        }
        let f = root().join("r42/import_r42.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ImportR42");
            project.add_document("Part1", DocumentData::Part(import_r42()));
            project.save(&f).unwrap();
        }
        let f = root().join("r44/context_r44.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ContextR44");
            project.add_document("Part1", DocumentData::Part(context_r44()));
            project.save(&f).unwrap();
        }
        let f = root().join("r40/copy_object_r40.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("CopyObjectR40");
            project.add_document("Part1", DocumentData::Part(copy_object_r40()));
            project.save(&f).unwrap();
        }
        let f = root().join("r35/move_bodies_r35.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("MoveBodiesR35");
            project.add_document("Part1", DocumentData::Part(move_bodies_r35()));
            project.save(&f).unwrap();
        }
        let f = root().join("r34/delete_face_r34.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("DeleteFaceR34");
            project.add_document("Part1", DocumentData::Part(delete_face_r34()));
            project.save(&f).unwrap();
        }
        let f = root().join("r30/sheet_r30.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SheetR30");
            project.add_document("Part1", DocumentData::Part(sheet_r30()));
            project.save(&f).unwrap();
        }
        let f = root().join("r22/sheet_r22.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SheetR22");
            project.add_document("Part1", DocumentData::Part(sheet_r22()));
            project.save(&f).unwrap();
        }
        let f = root().join("r21/sheet_r21.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SheetR21");
            project.add_document("Part1", DocumentData::Part(sheet_r21()));
            project.save(&f).unwrap();
        }
        let f = root().join("r20/sheet_r20.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SheetR20");
            project.add_document("Part1", DocumentData::Part(sheet_r20()));
            project.save(&f).unwrap();
        }
        let f = root().join("r19/sheet_r19.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SheetR19");
            project.add_document("Part1", DocumentData::Part(sheet_r19()));
            project.save(&f).unwrap();
        }
        let f = root().join("r18/logic_r18.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("LogicR18");
            project.add_document("Part1", DocumentData::Part(logic_r18()));
            project.save(&f).unwrap();
        }
        let f = root().join("r17/units_r17.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("UnitsR17");
            project.add_document("Part1", DocumentData::Part(units_r17()));
            project.save(&f).unwrap();
        }
        let f = root().join("r16/project_work_r16.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ProjectWorkR16");
            project.add_document("Part1", DocumentData::Part(project_work_r16()));
            project.save(&f).unwrap();
        }
        let f = root().join("r15/revolve_work_r15.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("RevolveWorkR15");
            project.add_document("Part1", DocumentData::Part(revolve_work_r15()));
            project.save(&f).unwrap();
        }
        let f = root().join("r14/coil_rib_r14.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("CoilRibR14");
            project.add_document("Part1", DocumentData::Part(coil_rib_r14()));
            project.save(&f).unwrap();
        }
        let f = root().join("r12/sweep_loft_r12.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("SweepLoftR12");
            project.add_document("Part1", DocumentData::Part(sweep_loft_r12()));
            project.save(&f).unwrap();
        }
        let f = root().join("r9/draft_r9.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("DraftR9");
            project.add_document("Part1", DocumentData::Part(draft_r9()));
            project.save(&f).unwrap();
        }
        let f = root().join("r3/shell_r3.3dcadcraft");
        if !f.exists() {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            let mut project = Project::new("ShellR3");
            project.add_document("Part1", DocumentData::Part(shell_r3()));
            project.save(&f).unwrap();
        }
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(root())
        .unwrap()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .flat_map(|d| {
            std::fs::read_dir(d)
                .unwrap()
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("3dcadcraft"))
                .collect::<Vec<_>>()
        })
        .collect();
    files.sort();
    assert!(!files.is_empty(), "no fixtures");
    let mut problems = Vec::new();
    let mut added = false;
    for f in &files {
        let key = f
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let got = match measure(f) {
            Ok(g) => g,
            Err(e) => {
                problems.push(format!("{key}: {e}"));
                continue;
            }
        };
        match expected.get(&key) {
            Some(want) => {
                // The volume is the display mesh's. An exact part's mesh is the kernel's, so a kernel
                // update may mesh a round or a coil differently with the same geometry (solidcore
                // 7307102: a variable fillet and a coil moved by 8.5e-6 / 7.6e-6 while `measure_full`
                // agreed to every digit): allow the mesh's sag there, keep faceted parts exact.
                let tol = if want.exact { 5e-5 } else { 1e-6 };
                let ok = (got.volume - want.volume).abs() <= tol * want.volume.abs().max(1.0)
                    && got.faces == want.faces
                    && got.features == want.features
                    && got.sketches == want.sketches
                    && got.exact == want.exact;
                println!(
                    "{key}: V {:.3} faces {} {}",
                    got.volume,
                    got.faces,
                    if ok { "ok" } else { "CHANGED" }
                );
                if !ok {
                    problems.push(format!("{key}: {got:?} vs recorded {want:?}"));
                }
            }
            None if write => {
                println!("{key}: recorded V {:.3}", got.volume);
                expected.insert(key, got);
                added = true;
            }
            None => problems.push(format!("{key}: not recorded (CADCRAFT_WRITE_COMPAT=1)")),
        }
    }
    if added {
        std::fs::write(&exp_path, serde_json::to_string_pretty(&expected).unwrap()).unwrap();
    }
    assert!(
        problems.is_empty(),
        "old files changed or fail:\n{}",
        problems.join("\n")
    );
}

/// The face names of a fixture after regeneration (sorted, with repeats:
/// a face split in pieces keeps its name on each).
fn face_names(path: &Path) -> Result<Vec<String>, String> {
    let mut project = Project::load(path).map_err(|e| e.to_string())?;
    let id = project
        .documents()
        .iter()
        .find(|d| matches!(d.data, DocumentData::Part(_)))
        .map(|d| d.id)
        .ok_or("no part")?;
    let Some(DocumentData::Part(part)) = project.document_mut(id).map(|d| &mut d.data) else {
        return Err("no part".into());
    };
    part.regenerate().map_err(|e| e.to_string())?;
    let mut names: Vec<String> = part
        .body
        .faces()
        .map(|(_, f)| f.name.clone().unwrap_or_else(|| "?".into()))
        .collect();
    names.sort();
    Ok(names)
}

/// Old files give the same **face names** (`docs/KERNEL_API.md` §3): the
/// fillets, holes, appearances and sketches of a part refer to them, so a
/// kernel that names faces differently breaks old files even with the same
/// volume. Recorded in `tests/compat/names.json` (new fixtures with
/// `CADCRAFT_WRITE_COMPAT=1`; never edit recorded entries).
/// The names only `a` has and the names only `b` has, counting repeats.
fn multiset_diff<'a>(a: &'a [String], b: &'a [String]) -> (Vec<&'a String>, Vec<&'a String>) {
    let mut rest: Vec<&String> = b.iter().collect();
    let mut only_a = Vec::new();
    for n in a {
        match rest.iter().position(|m| *m == n) {
            Some(i) => {
                rest.swap_remove(i);
            }
            None => only_a.push(n),
        }
    }
    rest.sort();
    (only_a, rest)
}

#[test]
fn face_names_stay() {
    let write = std::env::var_os("CADCRAFT_WRITE_COMPAT").is_some();
    let path = root().join("names.json");
    let mut recorded: BTreeMap<String, Vec<String>> = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut files: Vec<PathBuf> = std::fs::read_dir(root())
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_dir())
        .flat_map(|d| {
            std::fs::read_dir(d)
                .unwrap()
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("3dcadcraft"))
                .collect::<Vec<_>>()
        })
        .collect();
    files.sort();
    let mut problems = Vec::new();
    let mut added = false;
    for f in &files {
        let key = f
            .strip_prefix(root())
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let got = match face_names(f) {
            Ok(n) => n,
            Err(e) => {
                problems.push(format!("{key}: {e}"));
                continue;
            }
        };
        match recorded.get(&key) {
            Some(want) if *want == got => {}
            Some(want) => {
                // As multisets: a name that lost one of its copies shows too.
                let (lost, new) = multiset_diff(want, &got);
                problems.push(format!("{key}: names changed; lost {lost:?}, new {new:?}"));
            }
            None if write => {
                recorded.insert(key, got);
                added = true;
            }
            None => problems.push(format!(
                "{key}: names not recorded (CADCRAFT_WRITE_COMPAT=1)"
            )),
        }
    }
    if added {
        std::fs::write(&path, serde_json::to_string_pretty(&recorded).unwrap()).unwrap();
    }
    assert!(
        problems.is_empty(),
        "face names changed:\n{}",
        problems.join("\n")
    );
}

/// A reference to a corner patch's old name (the kernel now names it after its edge) still finds
/// the face under its point; a far point, or a missing name of any other kind, finds nothing.
#[test]
fn old_names_of_renamed_faces_resolve_by_their_point() {
    use cadcraft3d::kernel::Point3;
    use cadcraft3d::kernel::exact;
    let pr = cadcraft3d::document::Project::load(Path::new("tests/compat/r3/shell_r3.3dcadcraft"))
        .unwrap();
    let mut part = pr
        .documents()
        .iter()
        .find_map(|d| match &d.data {
            cadcraft3d::document::DocumentData::Part(p) => Some(p.clone()),
            _ => None,
        })
        .unwrap();
    part.regenerate().unwrap();
    let s = &part.exact_bodies.0[0];
    // On the round r2 of the corner x = y = 0, low down.
    let c = 2.0 - 2.0 * std::f64::consts::FRAC_1_SQRT_2;
    let on = Point3::new(c, c, 1.5);
    let found = exact::faces_named(s, "Fillet1:Corner:1", on).unwrap();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        s.face_names[found[0]]
            .as_deref()
            .is_some_and(|n| n.starts_with("Fillet1:")),
        "{:?}",
        s.face_names[found[0]]
    );
    let far = Point3::new(500.0, 500.0, 500.0);
    assert!(
        exact::faces_named(s, "Fillet1:Corner:1", far)
            .unwrap()
            .is_empty()
    );
    assert!(exact::faces_named(s, "Gone1:Top", on).unwrap().is_empty());
}
