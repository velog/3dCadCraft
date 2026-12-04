//! Surface tools (`docs/spec/5.4-surfaces.md`, Inventor's 3D Model › Surface panel) and the
//! surfaces Extrude / Revolve make from open curves. Areas are checked against Pappus' rule (a
//! curve revolved about an axis sweeps its length × the path of its centroid) and plain
//! length × distance for extrusions; measured areas use the display triangles (inscribed, so
//! curved ones run a little low).

mod common;

use cadcraft3d::kernel::Real;
use cadcraft3d::part::{
    AxisRef, ExtrudeFeature, OpenProfile, OriginPlane, Output, PartDocument, RevolveFeature,
    SketchPlacement,
};
use cadcraft3d::sketch::{EntityId, Point2};
use common::*;
use std::f64::consts::PI;

/// Area of the surface bodies (display triangles).
fn sheet_area(part: &PartDocument) -> Real {
    part.exact_bodies
        .0
        .iter()
        .filter(|s| s.is_open())
        .filter_map(|s| s.triangles().ok())
        .flatten()
        .map(|[a, b, c]| (b - a).cross(&(c - a)).norm() / 2.0)
        .sum()
}

fn surfaces(part: &PartDocument) -> usize {
    part.exact_bodies.0.iter().filter(|s| s.is_open()).count()
}

/// A sketch on XZ (sketch x = world X, sketch y = world Z) with the curves
/// `draw` makes; returns the sketch index and the curves.
fn xz_sketch(
    part: &mut PartDocument,
    draw: impl FnOnce(&mut cadcraft3d::sketch::Sketch) -> Vec<EntityId>,
) -> (usize, Vec<EntityId>) {
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    let curves = draw(&mut part.sketches[i].sketch);
    (i, curves)
}

fn revolve_open(curves: Vec<EntityId>) -> RevolveFeature {
    let mut rv = RevolveFeature::new(Vec::new(), AxisRef::Origin(2));
    rv.output = Output::Surface;
    rv.open = curves;
    rv
}

fn close(got: Real, want: Real, rel: Real) {
    assert!(
        (got - want).abs() <= rel * want.abs(),
        "{got} vs {want} (rel {rel})"
    );
}

#[test]
fn revolve_an_open_line_arc_spline_and_chain_as_surfaces() {
    // A line parallel to the axis: a cylinder, 2π·5·10.
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        vec![sk.add_line(Point2::new(5.0, 0.0), Point2::new(5.0, 10.0))]
    });
    p.add_revolve(i, revolve_open(c)).unwrap();
    assert!(
        p.exact && p.feature_health.is_empty(),
        "{:?}",
        p.feature_health
    );
    assert_eq!(surfaces(&p), 1);
    close(sheet_area(&p), 2.0 * PI * 5.0 * 10.0, 5e-3);

    // A quarter circle from the axis: a hemisphere, 2π·r².
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        let o = sk.add_point(Point2::new(0.0, 0.0));
        let a = sk.add_point(Point2::new(10.0, 0.0));
        let b = sk.add_point(Point2::new(0.0, 10.0));
        vec![sk.add_arc(o, a, b).unwrap()]
    });
    p.add_revolve(i, revolve_open(c)).unwrap();
    assert!(
        p.exact && p.feature_health.is_empty(),
        "{:?}",
        p.feature_health
    );
    close(sheet_area(&p), 2.0 * PI * 100.0, 1e-2);

    // A chain from the axis: the line on the axis sweeps nothing, the top
    // line a disc, the side a cylinder (a cup upside down).
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        vec![
            sk.add_line(Point2::new(0.0, 0.0), Point2::new(0.0, 10.0)),
            sk.add_line(Point2::new(0.0, 10.0), Point2::new(5.0, 10.0)),
            sk.add_line(Point2::new(5.0, 10.0), Point2::new(5.0, 0.0)),
        ]
    });
    p.add_revolve(i, revolve_open(c)).unwrap();
    assert!(
        p.exact && p.feature_health.is_empty(),
        "{:?}",
        p.feature_health
    );
    close(sheet_area(&p), PI * 25.0 + 2.0 * PI * 5.0 * 10.0, 5e-3);

    // A spline (control points (5, 0), (9, 5), (5, 10)): Pappus by sampling
    // the curve.
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        let pts = [(5.0, 0.0), (9.0, 5.0), (5.0, 10.0)]
            .map(|(x, y)| sk.add_point(Point2::new(x, y)))
            .to_vec();
        vec![sk.add_spline(pts).unwrap()]
    });
    p.add_revolve(i, revolve_open(c)).unwrap();
    assert!(
        p.exact && p.feature_health.is_empty(),
        "{:?}",
        p.feature_health
    );
    let q = |t: Real| {
        let (a, b, c) = ((1.0 - t) * (1.0 - t), 2.0 * t * (1.0 - t), t * t);
        Point2::new(5.0 * a + 9.0 * b + 5.0 * c, 0.0 * a + 5.0 * b + 10.0 * c)
    };
    let n = 2000;
    let want: Real = (0..n)
        .map(|k| {
            let (u, v) = (q(k as Real / n as Real), q((k + 1) as Real / n as Real));
            2.0 * PI * (u.x + v.x) / 2.0 * (v - u).norm()
        })
        .sum();
    close(sheet_area(&p), want, 1e-2);
}

#[test]
fn revolve_open_curves_need_surface_output() {
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        vec![sk.add_line(Point2::new(5.0, 0.0), Point2::new(5.0, 10.0))]
    });
    let mut rv = revolve_open(c);
    rv.output = Output::Solid;
    let e = p.add_revolve(i, rv).unwrap_err();
    assert!(e.to_string().contains("Surface"), "{e}");
    assert!(p.features.is_empty());
}

#[test]
fn extrude_an_open_spline_as_a_surface() {
    // Control points (0, 0), (10, 8), (20, 0) on XY extruded 15 along Z:
    // the curve's length × 15.
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pts = [(0.0, 0.0), (10.0, 8.0), (20.0, 0.0)]
        .map(|(x, y)| sk.add_point(Point2::new(x, y)))
        .to_vec();
    let s = sk.add_spline(pts).unwrap();
    let mut f = ExtrudeFeature::new(Vec::new(), 15.0);
    f.output = Output::Surface;
    f.open = Some(OpenProfile {
        curves: vec![s],
        flip: false,
        match_shape: false,
    });
    p.add_extrude(i, f).unwrap();
    assert!(
        p.exact && p.feature_health.is_empty(),
        "{:?}",
        p.feature_health
    );
    let q = |t: Real| {
        let (b, c) = (2.0 * t * (1.0 - t), t * t);
        Point2::new(10.0 * b + 20.0 * c, 8.0 * b)
    };
    let n = 2000;
    let len: Real = (0..n)
        .map(|k| (q((k + 1) as Real / n as Real) - q(k as Real / n as Real)).norm())
        .sum();
    close(sheet_area(&p), 15.0 * len, 5e-3);
}

#[test]
fn a_revolved_spline_shows_as_one_face() {
    // Whatever number of faces the kernel makes of a full revolve, their seams are
    // not drawn and a pick takes the whole surface.
    let mut p = PartDocument::default();
    let (i, c) = xz_sketch(&mut p, |sk| {
        let pts = [(5.0, 0.0), (9.0, 5.0), (5.0, 10.0)]
            .map(|(x, y)| sk.add_point(Point2::new(x, y)))
            .to_vec();
        vec![sk.add_spline(pts).unwrap()]
    });
    p.add_revolve(i, revolve_open(c)).unwrap();
    let faces: Vec<_> = p.body.faces().map(|(f, _)| f).collect();
    assert!(!faces.is_empty());
    assert_eq!(p.body.smooth_group(faces[0]).len(), faces.len());
    // Only the two rim circles stay (their arcs).
    for e in p.body.visible_edges() {
        let edge = p.body.edge(e).unwrap();
        for v in [edge.start, edge.end] {
            let z = p.body.vertex(v).unwrap().point.z;
            assert!(
                z.abs() < 1e-6 || (z - 10.0).abs() < 1e-6,
                "a seam is drawn (z {z})"
            );
        }
    }
}

// ------------------------------------------------------------ surface tools ---

use cadcraft3d::part::surface_op::{
    ExtendOp, PatchOp, ReplaceFaceOp, ReplaceWith, RuledKind, RuledOp, SculptOp, SculptOperation,
    StitchOp, SurfEdge, TrimOp, TrimTool,
};
use cadcraft3d::part::{
    BodyOp, BodyOpFeature, FaceRef, LineRef, PlaneRef, ProfileRef, WorkDef, WorkFeature,
    WorkPlaneDef,
};

fn op(p: &mut PartDocument, o: BodyOp) -> String {
    let id = p.add_body_op(BodyOpFeature::new(o)).unwrap();
    assert!(p.exact, "exact kernel");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    id
}

fn solid_volume(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter(|s| !s.is_open())
        .filter_map(|s| s.volume_at(1e-4))
        .sum()
}

/// A surface extruded `h` along +Z from lines through `pts` on XY (a closed
/// polygon gives its walls).
fn wall(p: &mut PartDocument, pts: &[(Real, Real)], h: Real) -> String {
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let curves: Vec<EntityId> = pts
        .windows(2)
        .map(|w| sk.add_line(Point2::new(w[0].0, w[0].1), Point2::new(w[1].0, w[1].1)))
        .collect();
    let closed = pts.first() == pts.last();
    let mut f = if closed {
        let r = p.sketches[i].sketch.regions();
        ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], h)
    } else {
        let mut f = ExtrudeFeature::new(Vec::new(), h);
        f.open = Some(OpenProfile {
            curves,
            flip: false,
            match_shape: false,
        });
        f
    };
    f.output = Output::Surface;
    p.add_extrude(i, f).unwrap()
}

/// A planar patch of a rectangle on XY.
fn patch_rect(p: &mut PartDocument, a: (Real, Real), b: (Real, Real)) -> String {
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(a.0, a.1), Point2::new(b.0, b.1))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let id = p.sketches[i].id.clone();
    op(
        p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: Vec::new(),
            sketch: Some(id),
            profile: Some(ProfileRef::of(&r[0], r[0].interior_point())),
            solid: false,
            tangent: None,
            smooth: false,
        }),
    )
}

/// The name of the face of the display body nearest `q`.
/// The point of triangle `a b c` nearest `p` (Ericson, Real-Time Collision Detection, 5.1.5).
fn closest_on_triangle(
    p: cadcraft3d::kernel::Point3,
    a: cadcraft3d::kernel::Point3,
    b: cadcraft3d::kernel::Point3,
    c: cadcraft3d::kernel::Point3,
) -> cadcraft3d::kernel::Point3 {
    let (ab, ac, ap) = (b - a, c - a, p - a);
    let (d1, d2) = (ab.dot(&ap), ac.dot(&ap));
    if d1 <= 0.0 && d2 <= 0.0 {
        return a;
    }
    let bp = p - b;
    let (d3, d4) = (ab.dot(&bp), ac.dot(&bp));
    if d3 >= 0.0 && d4 <= d3 {
        return b;
    }
    let vc = d1 * d4 - d3 * d2;
    if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
        return a + ab * (d1 / (d1 - d3));
    }
    let cp = p - c;
    let (d5, d6) = (ab.dot(&cp), ac.dot(&cp));
    if d6 >= 0.0 && d5 <= d6 {
        return c;
    }
    let vb = d5 * d2 - d1 * d6;
    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
        return a + ac * (d2 / (d2 - d6));
    }
    let va = d3 * d6 - d5 * d4;
    if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
        return b + (c - b) * ((d4 - d3) / ((d4 - d3) + (d5 - d6)));
    }
    let den = 1.0 / (va + vb + vc);
    a + ab * (vb * den) + ac * (vc * den)
}

fn face_near(p: &PartDocument, q: [Real; 3]) -> String {
    let q = cadcraft3d::kernel::Point3::new(q[0], q[1], q[2]);
    // By the distance to the face's triangles: a flat wall comes as two
    // triangles, whose corners are as near to a point mid-wall as the next
    // wall's.
    let d = |f: &cadcraft3d::kernel::Face| {
        f.mesh.as_ref().map_or(Real::MAX, |m| {
            m.triangles
                .iter()
                .map(|t| {
                    let [a, b, c] = t.map(|i| m.positions[i as usize]);
                    (closest_on_triangle(q, a, b, c) - q).norm()
                })
                .fold(Real::MAX, Real::min)
        })
    };
    p.body
        .faces()
        .filter(|(_, f)| f.name.is_some())
        .min_by(|a, b| d(a.1).total_cmp(&d(b.1)))
        .and_then(|(_, f)| f.name.clone())
        .unwrap()
}

fn edge(p: &PartDocument, on_face: [Real; 3], at: [Real; 3]) -> SurfEdge {
    SurfEdge {
        face: face_near(p, on_face),
        hint: at,
    }
}

#[test]
fn stitch_two_walls_into_one_surface() {
    let mut p = PartDocument::default();
    let a = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0)], 10.0);
    let b = wall(&mut p, &[(10.0, 0.0), (10.0, 10.0)], 10.0);
    assert_eq!(surfaces(&p), 2);
    op(
        &mut p,
        BodyOp::Stitch(StitchOp {
            surfaces: vec![a, b],
            tolerance: 0.001,
            keep_surface: false,
        }),
    );
    assert_eq!(surfaces(&p), 1);
    close(sheet_area(&p), 200.0, 1e-6);
}

#[test]
fn walls_and_two_patches_stitch_into_a_solid() {
    // The walls of a 20 x 10 rectangle, 5 high; Boundary Patch of the
    // bottom and the top rims; Stitch closes a 20 x 10 x 5 box.
    let mut p = PartDocument::default();
    let w = wall(
        &mut p,
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ],
        5.0,
    );
    let rim = |p: &PartDocument, z: Real| -> Vec<SurfEdge> {
        [(10.0, 0.0), (20.0, 5.0), (10.0, 10.0), (0.0, 5.0)]
            .iter()
            .map(|&(x, y)| edge(p, [x, y, 2.5], [x, y, z]))
            .collect()
    };
    let e0 = rim(&p, 0.0);
    let bottom = op(
        &mut p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: e0,
            sketch: None,
            profile: None,
            solid: false,
            tangent: None,
            smooth: false,
        }),
    );
    let e5 = rim(&p, 5.0);
    let top = op(
        &mut p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: e5,
            sketch: None,
            profile: None,
            solid: false,
            tangent: None,
            smooth: false,
        }),
    );
    assert_eq!(surfaces(&p), 3);
    op(
        &mut p,
        BodyOp::Stitch(StitchOp {
            surfaces: vec![w, bottom, top],
            tolerance: 0.001,
            keep_surface: false,
        }),
    );
    assert_eq!(surfaces(&p), 0);
    close(solid_volume(&p), 1000.0, 1e-6);
}

#[test]
fn boundary_patch_of_a_sketch_region() {
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 5.0)
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let id = p.sketches[i].id.clone();
    op(
        &mut p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: Vec::new(),
            sketch: Some(id),
            profile: Some(ProfileRef::of(&r[0], r[0].interior_point())),
            solid: false,
            tangent: None,
            smooth: false,
        }),
    );
    assert_eq!(surfaces(&p), 1);
    close(sheet_area(&p), PI * 25.0, 5e-3);
}

#[test]
fn trim_a_surface_by_a_plane_and_by_a_surface() {
    // A strip from x = -10 to 10, 10 high, trimmed by the YZ plane: the
    // piece at x = 5 goes.
    let mut p = PartDocument::default();
    let s = wall(&mut p, &[(-10.0, 0.0), (10.0, 0.0)], 10.0);
    op(
        &mut p,
        BodyOp::Trim(TrimOp {
            surface: s.clone(),
            tool: TrimTool::Plane(PlaneRef::Origin(OriginPlane::YZ)),
            remove: [5.0, 0.0, 5.0],
            more: Vec::new(),
            invert: false,
        }),
    );
    close(sheet_area(&p), 100.0, 1e-6);
    // By another surface (a wall across at x = -4).
    let t = wall(&mut p, &[(-4.0, -5.0), (-4.0, 5.0)], 10.0);
    op(
        &mut p,
        BodyOp::Trim(TrimOp {
            surface: s,
            tool: TrimTool::Surface(t),
            remove: [-8.0, 0.0, 5.0],
            more: Vec::new(),
            invert: false,
        }),
    );
    // The strip keeps x in [-4, 0] (40) and the tool wall stays (100).
    close(sheet_area(&p), 40.0 + 100.0, 1e-6);
}

#[test]
fn extend_a_planar_patch() {
    let mut p = PartDocument::default();
    patch_rect(&mut p, (0.0, 0.0), (10.0, 10.0));
    let e = edge(&p, [5.0, 5.0, 0.0], [10.0, 5.0, 0.0]);
    op(
        &mut p,
        BodyOp::Extend(ExtendOp {
            edges: vec![e],
            distance: 5.0,
            to: None,
        }),
    );
    close(sheet_area(&p), 150.0, 1e-6);
}

#[test]
fn ruled_surfaces_from_a_box_edge() {
    for (kind, vector) in [
        (RuledKind::Normal, None),
        (RuledKind::Tangent, None),
        (RuledKind::Sweep, Some(LineRef::Origin(2))),
    ] {
        let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        op(
            &mut p,
            BodyOp::Ruled(RuledOp {
                kind,
                edges: vec![SurfEdge {
                    face: "Box1:Top".into(),
                    hint: [20.0, 0.0, 20.0],
                }],
                distance: 5.0,
                flip: false,
                vector,
                angle: 0.0,
                alternate: false,
            }),
        );
        assert_eq!(surfaces(&p), 1, "{kind:?}");
        close(sheet_area(&p), 200.0, 1e-6);
        // Normal / Sweep: above the top; Tangent: out beyond y = 0.
        let (lo, hi) = cadcraft3d::kernel::exact::bounds(
            p.exact_bodies.0.iter().find(|s| s.is_open()).unwrap(),
        )
        .unwrap();
        match kind {
            RuledKind::Normal | RuledKind::Sweep => {
                assert!(lo.z > 19.9 && hi.z < 25.1, "{kind:?} {lo} {hi}")
            }
            RuledKind::Tangent => assert!(hi.y < 0.1 && lo.y > -5.1, "{lo} {hi}"),
        }
    }
}

#[test]
fn replace_the_top_face_by_a_plane_above_and_below() {
    for (z, want) in [(25.0, 40.0 * 30.0 * 25.0), (15.0, 40.0 * 30.0 * 15.0)] {
        let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let wp = p
            .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: z,
            })))
            .unwrap();
        op(
            &mut p,
            BodyOp::ReplaceFace(ReplaceFaceOp {
                faces: vec![FaceRef {
                    face: "Box1:Top".into(),
                    hint: [20.0, 15.0, 20.0],
                }],
                new: ReplaceWith::Plane(PlaneRef::Work(wp)),
            }),
        );
        close(solid_volume(&p), want, 1e-6);
        // The new top is the feature's face; a Ruled Surface on its front
        // edge (picked half way along it) runs along that edge.
        let names: Vec<String> = p.body.faces().filter_map(|(_, f)| f.name.clone()).collect();
        assert!(names.iter().any(|n| n.ends_with(":Face")), "{names:?}");
        op(
            &mut p,
            BodyOp::Ruled(RuledOp {
                kind: RuledKind::Normal,
                edges: vec![SurfEdge {
                    face: "Box1:Front".into(),
                    hint: [20.0, 0.0, z],
                }],
                distance: 5.0,
                flip: false,
                vector: None,
                angle: 0.0,
                alternate: false,
            }),
        );
        let (lo, hi) = cadcraft3d::kernel::exact::bounds(
            p.exact_bodies.0.iter().find(|s| s.is_open()).unwrap(),
        )
        .unwrap();
        assert!(
            (hi.x - lo.x - 40.0).abs() < 0.1 && (hi.z - z).abs() < 0.1,
            "{lo} {hi}"
        );
    }
}

#[test]
fn sculpt_removes_a_side() {
    // A wall across the 40 x 30 x 20 box at y = 15 (x -10..50, z -5..25):
    // Remove takes the front side (the side the wall faces) - half the box.
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: -5.0,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let l = p.sketches[i]
        .sketch
        .add_line(Point2::new(-10.0, 15.0), Point2::new(50.0, 15.0));
    let mut f = ExtrudeFeature::new(Vec::new(), 30.0);
    f.output = Output::Surface;
    f.open = Some(OpenProfile {
        curves: vec![l],
        flip: false,
        match_shape: false,
    });
    let s = p.add_extrude(i, f).unwrap();
    op(
        &mut p,
        BodyOp::Sculpt(SculptOp {
            surfaces: vec![s],
            operation: SculptOperation::Remove,
            solids: Vec::new(),
            side: None,
            flip: false,
        }),
    );
    close(solid_volume(&p), 12000.0, 1e-6);
}

/// A hemisphere surface r 8 about a vertical axis through (20, 15), its
/// rim at height `z` (a quarter arc revolved).
fn dome(p: &mut PartDocument, z: Real) -> String {
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XZ),
            distance: -15.0,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let pl = sk.plane.clone();
    // The sketch point of a world point (the plane's frame may run either way).
    let at = |x: Real, z: Real| {
        let q = pl.project(&cadcraft3d::kernel::Point3::new(x, 15.0, z));
        Point2::new(q.x, q.y)
    };
    let o = sk.add_point(at(20.0, z));
    let a = sk.add_point(at(28.0, z));
    let b = sk.add_point(at(20.0, z + 8.0));
    // The arc runs counter-clockwise in the sketch: from whichever end makes
    // it the quarter, not three quarters.
    let arc = match sk.add_arc(o, a, b) {
        Ok(x) if sk.circle_geometry(x).is_some() => x,
        _ => panic!("arc"),
    };
    let ax = sk.add_line(at(20.0, z - 10.0), at(20.0, z + 20.0));
    let mut rv = RevolveFeature::new(Vec::new(), AxisRef::SketchLine(ax));
    rv.output = Output::Surface;
    rv.open = vec![arc];
    let id = p.add_revolve(i, rv).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    id
}

#[test]
fn sculpt_adds_a_box_of_surfaces_and_makes_a_new_solid() {
    // Walls of a 20 x 10 rectangle at (30..50, 10..20), 10 high from z = 15,
    // closed by their rims' patches: Add joins the part above the box.
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 15.0,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(wp),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    p.sketches[i]
        .sketch
        .add_rectangle_two_point(Point2::new(30.0, 10.0), Point2::new(50.0, 20.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let mut f = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 10.0);
    f.output = Output::Surface;
    let w = p.add_extrude(i, f).unwrap();
    op(
        &mut p,
        BodyOp::Sculpt(SculptOp {
            surfaces: vec![w.clone()],
            operation: SculptOperation::Add,
            solids: Vec::new(),
            side: None,
            flip: false,
        }),
    );
    // Above the box: 20 x 10 x 5; beside it (x 40..50, z 15..20): 10 x 10 x 5.
    close(solid_volume(&p), 24000.0 + 1000.0 + 500.0, 1e-6);
}

#[test]
#[ignore = "a revolved dome closed by Stitch does not go through the kernel's Booleans yet"]
fn sculpt_adds_a_dome_and_makes_a_new_solid() {
    let cap = |h: Real| PI * h * h * (3.0 * 8.0 - h) / 3.0;
    // The dome's rim 5 below the top: the cap above the top is added.
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    let d = dome(&mut p, 15.0);
    let area = sheet_area(&p);
    assert!(
        (area - 2.0 * PI * 64.0).abs() < 0.01 * 2.0 * PI * 64.0
            || (area - 6.0 * PI * 64.0).abs() < 0.01 * 6.0 * PI * 64.0,
        "{area}"
    );
    op(
        &mut p,
        BodyOp::Sculpt(SculptOp {
            surfaces: vec![d],
            operation: SculptOperation::Add,
            solids: Vec::new(),
            side: None,
            flip: false,
        }),
    );
    close(solid_volume(&p), 24000.0 + cap(3.0), 1e-2);

    // New Solid: the dome closed by its rim.
    let mut p = PartDocument::default();
    let d = dome(&mut p, 30.0);
    op(
        &mut p,
        BodyOp::Sculpt(SculptOp {
            surfaces: vec![d],
            operation: SculptOperation::NewSolid,
            solids: Vec::new(),
            side: None,
            flip: false,
        }),
    );
    close(solid_volume(&p), 2.0 / 3.0 * PI * 512.0, 1e-2);
}

#[test]
fn every_surface_command_survives_save_and_load() {
    // Each operation's JSON is read back into the same feature (a field
    // named like the operation's tag, `kind`, broke loading once).
    let ops = vec![
        BodyOp::Stitch(StitchOp {
            surfaces: vec!["A".into(), "B".into()],
            tolerance: 0.001,
            keep_surface: true,
        }),
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: vec![SurfEdge {
                face: "A:Side:0".into(),
                hint: [1.0, 2.0, 3.0],
            }],
            sketch: None,
            profile: None,
            solid: false,
            tangent: None,
            smooth: false,
        }),
        BodyOp::Trim(TrimOp {
            surface: "A".into(),
            tool: TrimTool::Plane(PlaneRef::Origin(OriginPlane::YZ)),
            remove: [1.0, 0.0, 0.0],
            more: Vec::new(),
            invert: true,
        }),
        BodyOp::Extend(ExtendOp {
            edges: Vec::new(),
            distance: 2.0,
            to: Some(PlaneRef::Origin(OriginPlane::YZ)),
        }),
        BodyOp::Ruled(RuledOp {
            kind: RuledKind::Sweep,
            edges: Vec::new(),
            distance: 3.0,
            flip: true,
            vector: Some(LineRef::Origin(2)),
            angle: 0.5,
            alternate: false,
        }),
        BodyOp::ReplaceFace(ReplaceFaceOp {
            faces: Vec::new(),
            new: ReplaceWith::Surface("S".into()),
        }),
        BodyOp::Sculpt(SculptOp {
            surfaces: vec!["S".into()],
            operation: SculptOperation::Remove,
            solids: vec!["Box1".into()],
            side: Some([0.0, 1.0, 2.0]),
            flip: true,
        }),
    ];
    for o in ops {
        let f = cadcraft3d::part::Feature::BodyOp(BodyOpFeature::new(o));
        let json = serde_json::to_string(&f).unwrap();
        let back: cadcraft3d::part::Feature =
            serde_json::from_str(&json).unwrap_or_else(|e| panic!("{json}: {e}"));
        assert_eq!(back, f, "{json}");
    }
}

#[test]
fn trim_a_surface_by_a_sketch_line() {
    // The strip x = -10..10 cut by a sketch line across it at x = 3 (on XY,
    // swept along Z): the piece at x = 8 goes, 13 x 10 stays.
    let mut p = PartDocument::default();
    let s = wall(&mut p, &[(-10.0, 0.0), (10.0, 0.0)], 10.0);
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[i]
        .sketch
        .add_line(Point2::new(3.0, -5.0), Point2::new(3.0, 5.0));
    let sid = p.sketches[i].id.clone();
    op(
        &mut p,
        BodyOp::Trim(TrimOp {
            surface: s,
            tool: TrimTool::Sketch(sid),
            remove: [8.0, 0.0, 5.0],
            more: Vec::new(),
            invert: false,
        }),
    );
    close(sheet_area(&p), 130.0, 1e-6);
}

#[test]
fn extend_a_planar_patch_up_to_a_plane() {
    // The 10 x 10 patch's edge at x = 10 up to the plane x = 17.
    let mut p = PartDocument::default();
    patch_rect(&mut p, (0.0, 0.0), (10.0, 10.0));
    let wp = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::YZ),
            distance: 17.0,
        })))
        .unwrap();
    let e = edge(&p, [5.0, 5.0, 0.0], [10.0, 5.0, 0.0]);
    op(
        &mut p,
        BodyOp::Extend(ExtendOp {
            edges: vec![e],
            distance: 0.0,
            to: Some(PlaneRef::Work(wp)),
        }),
    );
    close(sheet_area(&p), 170.0, 1e-6);
}

#[test]
fn a_ruled_surface_leans_by_its_angle() {
    // 30 degrees outward from the top's normal along the front top edge:
    // the strip reaches 5 cos 30 up and 5 sin 30 out (y < 0).
    let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
    op(
        &mut p,
        BodyOp::Ruled(RuledOp {
            kind: RuledKind::Normal,
            edges: vec![SurfEdge {
                face: "Box1:Top".into(),
                hint: [20.0, 0.0, 20.0],
            }],
            distance: 5.0,
            flip: false,
            vector: None,
            angle: 30f64.to_radians(),
            alternate: false,
        }),
    );
    close(sheet_area(&p), 200.0, 1e-6);
    let (lo, hi) =
        cadcraft3d::kernel::exact::bounds(p.exact_bodies.0.iter().find(|s| s.is_open()).unwrap())
            .unwrap();
    assert!(
        (hi.z - 20.0 - 5.0 * 30f64.to_radians().cos()).abs() < 0.1,
        "{hi}"
    );
    assert!((lo.y + 2.5).abs() < 0.1, "{lo}");
}

#[test]
fn boundary_patch_output_solid_closes_an_open_box() {
    // Walls of a 20 x 10 rectangle (5 high) and a patch of the bottom rim
    // stitched: an open box. A Patch of the top rim with Output Solid closes it.
    let mut p = PartDocument::default();
    let w = wall(
        &mut p,
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ],
        5.0,
    );
    let rim = |p: &PartDocument, z: Real| -> Vec<SurfEdge> {
        [(10.0, 0.0), (20.0, 5.0), (10.0, 10.0), (0.0, 5.0)]
            .iter()
            .map(|&(x, y)| edge(p, [x, y, 2.5], [x, y, z]))
            .collect()
    };
    let e0 = rim(&p, 0.0);
    let bottom = op(
        &mut p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: e0,
            sketch: None,
            profile: None,
            solid: false,
            tangent: None,
            smooth: false,
        }),
    );
    op(
        &mut p,
        BodyOp::Stitch(StitchOp {
            surfaces: vec![w, bottom],
            tolerance: 0.001,
            keep_surface: false,
        }),
    );
    assert_eq!(surfaces(&p), 1);
    let e5 = rim(&p, 5.0);
    op(
        &mut p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: e5,
            sketch: None,
            profile: None,
            solid: true,
            tangent: None,
            smooth: false,
        }),
    );
    assert_eq!(surfaces(&p), 0);
    close(solid_volume(&p), 1000.0, 1e-6);
}

#[test]
fn stitch_refuses_surfaces_apart_more_than_the_tolerance() {
    // Two walls 0.05 mm apart, tolerance 0.001: Inventor leaves them apart.
    let mut p = PartDocument::default();
    let a = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0)], 10.0);
    let b = wall(&mut p, &[(10.05, 0.0), (10.05, 10.0)], 10.0);
    let e = p
        .add_body_op(BodyOpFeature::new(BodyOp::Stitch(StitchOp {
            surfaces: vec![a, b],
            tolerance: 0.001,
            keep_surface: false,
        })))
        .unwrap_err();
    assert!(e.to_string().contains("tolerance"), "{e}");
    assert_eq!(surfaces(&p), 2);
}

#[test]
fn trim_a_cylinder_wall_along_its_seams() {
    // A circle r 10 extruded 10 as a surface: the kernel makes two half
    // walls meeting where XZ cuts them. XZ trims away the half at y > 0.
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), 10.0)
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let mut f = ExtrudeFeature::new(vec![ProfileRef::of(&r[0], r[0].interior_point())], 10.0);
    f.output = Output::Surface;
    let s = p.add_extrude(i, f).unwrap();
    let full = sheet_area(&p);
    for (plane, at) in [
        (OriginPlane::XZ, [0.0, 10.0, 5.0]),
        (OriginPlane::YZ, [10.0, 0.0, 5.0]),
    ] {
        let mut q = p.clone();
        op(
            &mut q,
            BodyOp::Trim(TrimOp {
                surface: s.clone(),
                tool: TrimTool::Plane(PlaneRef::Origin(plane)),
                remove: at,
                more: Vec::new(),
                invert: false,
            }),
        );
        close(sheet_area(&q), full / 2.0, 1e-3);
    }
}

#[test]
fn ruled_alternate_all_faces_uses_each_edges_other_face() {
    // The top's front edge: Normal on the top runs up; with Alternate All Faces the
    // front face decides and the strip runs out of it (-y). Two top edges in two side
    // planes: two strips stitched into one surface.
    let ruled = |edges: Vec<SurfEdge>, alternate: bool| {
        let mut p = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        op(
            &mut p,
            BodyOp::Ruled(RuledOp {
                kind: RuledKind::Normal,
                edges,
                distance: 5.0,
                flip: false,
                vector: None,
                angle: 0.0,
                alternate,
            }),
        );
        let (lo, hi) = cadcraft3d::kernel::exact::bounds(
            p.exact_bodies.0.iter().find(|s| s.is_open()).unwrap(),
        )
        .unwrap();
        (sheet_area(&p), surfaces(&p), lo, hi)
    };
    let front = SurfEdge {
        face: "Box1:Top".into(),
        hint: [20.0, 0.0, 20.0],
    };
    let (area, n, lo, hi) = ruled(vec![front.clone()], false);
    close(area, 200.0, 1e-6);
    assert!(n == 1 && lo.z > 19.9 && hi.z < 25.1, "{lo} {hi}");
    let (area, n, lo, hi) = ruled(vec![front.clone()], true);
    close(area, 200.0, 1e-6);
    assert!(
        n == 1 && hi.y < 0.1 && lo.y > -5.1 && lo.z > 19.9,
        "{lo} {hi}"
    );
    let right = SurfEdge {
        face: "Box1:Top".into(),
        hint: [40.0, 15.0, 20.0],
    };
    // Two edges of the top, in no particular order: one surface above it.
    let (area, n, lo, hi) = ruled(vec![front.clone(), right.clone()], false);
    close(area, 200.0 + 150.0, 1e-6);
    assert!(n == 1 && lo.z > 19.8 && hi.z < 25.2, "{lo} {hi}");
    let (area, n, lo, hi) = ruled(vec![front, right], true);
    close(area, 200.0 + 150.0, 1e-6);
    assert_eq!(n, 1, "stitched into one surface");
    assert!(hi.x < 45.1 && lo.y > -5.1 && hi.z < 20.1, "{lo} {hi}");
}

/// Loft between edges (spec 5.4a L1): the top edges of two parallel walls bridged by one
/// surface — a flat strip 20 × 10 at the walls' top; edges of one surface stay one section.
#[test]
fn loft_bridges_the_edges_of_two_surfaces() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let mut p = PartDocument::default();
    wall(&mut p, &[(0.0, 0.0), (20.0, 0.0)], 10.0);
    wall(&mut p, &[(0.0, 10.0), (20.0, 10.0)], 10.0);
    let before = sheet_area(&p);
    let a = edge(&p, [10.0, 0.0, 5.0], [10.0, 0.0, 10.0]);
    let b = edge(&p, [10.0, 10.0, 5.0], [10.0, 10.0, 10.0]);
    let mut def = LoftFeature::new(vec![
        LoftSection::Edges(vec![a]),
        LoftSection::Edges(vec![b]),
    ]);
    // A solid between open edges is refused, and nothing changes.
    let n = p.features.len();
    assert!(p.add_loft(def.clone()).is_err());
    assert_eq!(p.features.len(), n);
    def.output = Output::Surface;
    p.add_loft(def).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    assert_eq!(surfaces(&p), 3);
    close(sheet_area(&p) - before, 200.0, 1e-3);
    // The feature survives a save and load.
    let text = serde_json::to_string(&p.features).unwrap();
    let back: Vec<cadcraft3d::part::Feature> = serde_json::from_str(&text).unwrap();
    assert_eq!(back, p.features);
}

/// Bridging the top edge of a wall and the top edge of a lower wall: a slanted strip.
#[test]
fn loft_bridges_edges_at_different_heights() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let mut p = PartDocument::default();
    wall(&mut p, &[(0.0, 0.0), (20.0, 0.0)], 10.0);
    wall(&mut p, &[(0.0, 10.0), (20.0, 10.0)], 4.0);
    let before = sheet_area(&p);
    let a = edge(&p, [10.0, 0.0, 5.0], [10.0, 0.0, 10.0]);
    let b = edge(&p, [10.0, 10.0, 2.0], [10.0, 10.0, 4.0]);
    let mut def = LoftFeature::new(vec![
        LoftSection::Edges(vec![a]),
        LoftSection::Edges(vec![b]),
    ]);
    def.output = Output::Surface;
    p.add_loft(def).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    // A plane strip from z = 10 down to z = 4 over 10: width 20 × slant length √(100 + 36).
    close(sheet_area(&p) - before, 20.0 * (136.0 as Real).sqrt(), 1e-3);
}

/// Trim with several areas (spec 5.4a T3): a zigzag wall crossing the XZ plane four times is cut
/// into five pieces; removing two of them (one on each side of the plane) leaves the other three,
/// which a one-area trim (one whole side) cannot do. Invert Selection keeps the two instead.
#[test]
fn trim_removes_several_picked_areas() {
    let zigzag = [
        (0.0, -5.0),
        (10.0, 5.0),
        (20.0, -5.0),
        (30.0, 5.0),
        (40.0, -5.0),
    ];
    let seg = (200.0 as Real).sqrt(); // each 10 × 10 diagonal
    let total = 4.0 * seg * 10.0;
    let piece = seg * 10.0; // the pieces between crossings at x = 5, 15, 25, 35
    for (invert, want) in [(false, total - 2.0 * piece), (true, 2.0 * piece)] {
        let mut p = PartDocument::default();
        let w = wall(&mut p, &zigzag, 10.0);
        op(
            &mut p,
            BodyOp::Trim(TrimOp {
                surface: w,
                tool: TrimTool::Plane(PlaneRef::Origin(OriginPlane::XZ)),
                remove: [8.0, 3.0, 5.0],
                more: vec![[22.0, -3.0, 5.0]],
                invert,
            }),
        );
        close(sheet_area(&p), want, 1e-6);
    }
}

/// The free edge of `p`'s body nearest `at`.
fn free_edge_near(p: &PartDocument, at: [Real; 3]) -> cadcraft3d::kernel::EdgeId {
    let opts = cadcraft3d::kernel::TessellationOptions::default();
    let q = cadcraft3d::kernel::Point3::from(at);
    let dist = |e| {
        p.body
            .sample_edge(e, &opts)
            .map(|pts| {
                pts.windows(2)
                    .map(|w| {
                        let d = w[1] - w[0];
                        let t = ((q - w[0]).dot(&d) / d.norm_squared()).clamp(0.0, 1.0);
                        (w[0] + d * t - q).norm()
                    })
                    .fold(Real::MAX, Real::min)
            })
            .unwrap_or(Real::MAX)
    };
    p.body
        .edges()
        .map(|(e, _)| e)
        .filter(|&e| cadcraft3d::part::select::is_free_edge(&p.body, e))
        .min_by(|a, b| dist(*a).total_cmp(&dist(*b)))
        .unwrap()
}

#[test]
fn loop_and_tangent_chain_of_a_surface_rim() {
    // Three walls: the second goes on from the first at under 3°, the third turns square.
    let mut p = PartDocument::default();
    wall(
        &mut p,
        &[(0.0, 0.0), (10.0, 0.0), (20.0, 0.5), (20.0, 10.0)],
        5.0,
    );
    let free = p
        .body
        .edges()
        .filter(|(e, _)| cadcraft3d::part::select::is_free_edge(&p.body, *e))
        .count();
    assert_eq!(
        free, 8,
        "3 edges at the bottom, 3 at the top, 2 upright ends"
    );
    let e = free_edge_near(&p, [5.0, 0.0, 0.0]);
    let lp = cadcraft3d::part::select::free_chain(&p.body, e, false);
    assert_eq!(lp.len(), 8, "Loop: the whole rim");
    assert_eq!(lp[0], e, "the picked edge first");
    let tc = cadcraft3d::part::select::free_chain(&p.body, e, true);
    assert_eq!(
        tc.len(),
        2,
        "Tangent Chain: the bottom of the first two walls"
    );
    // From-To: from the first wall's bottom to the third's, the shorter way round the rim
    // (the three bottom edges, not the five round the top).
    let third = free_edge_near(&p, [20.0, 5.0, 0.0]);
    let ft = cadcraft3d::part::select::from_to_chain(&p.body, e, third);
    assert_eq!(ft.len(), 3, "From-To: the bottom edges");
    assert_eq!((ft[0], ft[2]), (e, third));
    let top = free_edge_near(&p, [5.0, 0.0, 5.0]);
    assert_eq!(
        cadcraft3d::part::select::from_to_chain(&p.body, e, top).len(),
        3,
        "bottom, upright end, top"
    );
    // An edge between two faces is no free edge: no chain.
    let opts = cadcraft3d::kernel::TessellationOptions::default();
    let inner = p
        .body
        .edges()
        .map(|(x, _)| x)
        .find(|&x| p.body.edge_faces(x).len() == 2 && p.body.sample_edge(x, &opts).is_ok())
        .unwrap();
    assert!(cadcraft3d::part::select::free_chain(&p.body, inner, false).is_empty());
}

/// Free edges of the surface bodies (an edge with one face).
fn free_edges(p: &PartDocument) -> usize {
    p.body
        .edges()
        .filter(|(e, _)| p.body.edge_faces(*e).len() == 1)
        .count()
}

#[test]
fn trim_cuts_a_hole_by_a_closed_sketch_loop() {
    // A 100 × 100 patch on XY and a 20 × 10 rectangle (or an r 8 circle) sketched on it: only
    // the inside goes (corners kept sharp), or with Invert only the inside stays.
    // The rectangle with sharp corners (rounded by the tracing step they lost 0.6 %); the
    // circle's rim in the display triangles is a polygon (about 1 % of the disc short).
    let cases = [
        (false, [0.0, 0.0, 0.0], 200.0, 1e-3),
        (true, [20.0, 10.0, 0.0], PI * 64.0, 1.5e-2),
    ];
    for (circle, inside, hole, rel) in cases {
        for invert in [false, true] {
            let mut p = PartDocument::default();
            let s = patch_rect(&mut p, (-50.0, -50.0), (50.0, 50.0));
            let i = p
                .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
                .unwrap();
            let sk = &mut p.sketches[i].sketch;
            if circle {
                sk.add_circle(Point2::new(20.0, 10.0), 8.0).unwrap();
            } else {
                sk.add_rectangle_two_point(Point2::new(-10.0, -5.0), Point2::new(10.0, 5.0))
                    .unwrap();
            }
            let sid = p.sketches[i].id.clone();
            op(
                &mut p,
                BodyOp::Trim(TrimOp {
                    surface: s,
                    tool: TrimTool::Sketch(sid),
                    remove: inside,
                    more: Vec::new(),
                    invert,
                }),
            );
            assert_eq!(surfaces(&p), 1);
            let got = sheet_area(&p);
            let cut = if invert { got } else { 10000.0 - got };
            close(cut, hole, rel);
            if !invert {
                assert!(free_edges(&p) >= 5, "outer rim and the hole's rim");
            }
        }
    }
}

#[test]
fn trim_by_a_tube_of_walls_cuts_only_inside_it() {
    // A rectangle 20 × 10 extruded as a surface (4 walls, z = 0..10) through a 100 × 100 patch
    // at z = 5: the walls cut out the rectangle and nothing beyond them.
    for invert in [false, true] {
        let mut p = PartDocument::default();
        let tube = wall(
            &mut p,
            &[
                (-10.0, -5.0),
                (10.0, -5.0),
                (10.0, 5.0),
                (-10.0, 5.0),
                (-10.0, -5.0),
            ],
            10.0,
        );
        let w = p.add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: 5.0,
        })));
        let w = w.unwrap();
        let i = p
            .create_sketch(
                SketchPlacement {
                    plane: PlaneRef::Work(w),
                    ..Default::default()
                },
                &opts(),
            )
            .unwrap();
        p.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(-50.0, -50.0), Point2::new(50.0, 50.0))
            .unwrap();
        let r = p.sketches[i].sketch.regions();
        let id = p.sketches[i].id.clone();
        let s = op(
            &mut p,
            BodyOp::Patch(PatchOp {
                guides: Vec::new(),
                edges: Vec::new(),
                sketch: Some(id),
                profile: Some(ProfileRef::of(&r[0], r[0].interior_point())),
                solid: false,
                tangent: None,
                smooth: false,
            }),
        );
        let before = sheet_area(&p);
        op(
            &mut p,
            BodyOp::Trim(TrimOp {
                surface: s,
                tool: TrimTool::Surface(tube),
                remove: [0.0, 0.0, 5.0],
                more: Vec::new(),
                invert,
            }),
        );
        // The tube (600) and the patch without (or only) its 200 inside.
        let patch = if invert { 200.0 } else { 10000.0 - 200.0 };
        close(sheet_area(&p) - (before - 10000.0), patch, 1e-4);
    }
}

/// Loft between edges with the Tangent condition (spec 5.4a F6): the bridge between the top edges
/// of two upright walls 10 apart leaves each wall going straight up and arches over (a cubic
/// across with the reach a third of the distance: top 10 + ¾ · 10/3 = 12.5); tangent at one
/// wall only, it leaves that wall at the same speed as a parabola (controls 10, 15, 10: top
/// 10 + ½ · 5 = 12.5) and comes straight down onto the other.
#[test]
fn loft_between_edges_tangent_to_the_surfaces() {
    use cadcraft3d::part::{ConditionKind, LoftCondition, LoftFeature, LoftSection};
    let tangent = LoftCondition {
        kind: ConditionKind::Tangent,
        ..Default::default()
    };
    for (conds, top) in [
        (vec![tangent.clone(), tangent.clone()], 12.5),
        (vec![tangent.clone()], 12.5),
        (vec![], 10.0),
    ] {
        let mut p = PartDocument::default();
        wall(&mut p, &[(0.0, 0.0), (20.0, 0.0)], 10.0);
        wall(&mut p, &[(0.0, 10.0), (20.0, 10.0)], 10.0);
        let a = edge(&p, [10.0, 0.0, 5.0], [10.0, 0.0, 10.0]);
        let b = edge(&p, [10.0, 10.0, 5.0], [10.0, 10.0, 10.0]);
        let mut def = LoftFeature::new(vec![
            LoftSection::Edges(vec![a]),
            LoftSection::Edges(vec![b]),
        ]);
        def.output = Output::Surface;
        def.conditions = conds;
        let id = p.add_loft(def).unwrap();
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        let bridge = p
            .exact_bodies
            .0
            .iter()
            .find(|s| s.name.as_deref() == Some(id.as_str()))
            .unwrap();
        let tris = bridge.triangles().unwrap();
        let zmax = tris
            .iter()
            .flatten()
            .map(|q| q.z)
            .fold(Real::MIN, Real::max);
        close(zmax, top, 2e-3);
        // Tangent to the wall at y = 0: the bridge's points just beside its edge stand above it.
        if top > 12.0 {
            let near: Vec<_> = tris
                .iter()
                .flatten()
                .filter(|q| q.y > 0.0 && q.y < 0.5)
                .collect();
            assert!(
                !near.is_empty() && near.iter().all(|q| q.z - 10.0 > q.y),
                "goes up, not across"
            );
        }
    }
}

/// A planar patch of the closed polygon `pts` on a plane `z` above XY.
fn patch_polygon_at(p: &mut PartDocument, z: Real, pts: &[(Real, Real)]) -> String {
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: z,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(w),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let ids: Vec<_> = pts
        .iter()
        .map(|(x, y)| sk.add_point(Point2::new(*x, *y)))
        .collect();
    for k in 0..ids.len() {
        sk.add_line_between(ids[k], ids[(k + 1) % ids.len()])
            .unwrap();
    }
    let r = p.sketches[i].sketch.regions();
    let id = p.sketches[i].id.clone();
    op(
        p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: Vec::new(),
            sketch: Some(id),
            profile: Some(ProfileRef::of(&r[0], r[0].interior_point())),
            solid: false,
            tangent: None,
            smooth: false,
        }),
    )
}

/// The whole free boundary of surface body `body` (holes included) as an edge section.
fn boundary_of(p: &PartDocument, body: &str) -> Vec<SurfEdge> {
    let opts = cadcraft3d::kernel::TessellationOptions::default();
    let mut out = Vec::new();
    for f in cadcraft3d::part::select::faces_of_body(&p.body, body) {
        let face = p.body.face(f).unwrap();
        for ce in std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|lp| &lp.coedges)
        {
            if p.body.edge_faces(ce.edge).len() != 1 {
                continue;
            }
            let pts = p.body.sample_edge(ce.edge, &opts).unwrap();
            let m = cadcraft3d::part::select::polyline_middle(&pts).unwrap();
            out.push(SurfEdge {
                face: face.name.clone().unwrap(),
                hint: [m.x, m.y, m.z],
            });
        }
    }
    out
}

/// Loft between two surfaces whose boundaries have different numbers of sides (spec 5.4a F13):
/// a 20 × 20 square at z = 0 and a hexagon (radius 12) at z = 10. The hexagon keeps the four
/// corners nearest the square's and its other two sides are joined into their neighbours; the
/// bridges close a solid between the two (its volume between the smaller face's prism and the
/// larger's).
#[test]
fn loft_between_surfaces_of_different_side_counts() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let mut p = PartDocument::default();
    let sq = patch_rect(&mut p, (-10.0, -10.0), (10.0, 10.0));
    let hex: Vec<(Real, Real)> = (0..6)
        .map(|k| {
            let a = k as Real * PI / 3.0;
            (12.0 * a.cos(), 12.0 * a.sin())
        })
        .collect();
    let hx = patch_polygon_at(&mut p, 10.0, &hex);
    for (a, b) in [(&sq, &hx), (&hx, &sq)] {
        let mut q = p.clone();
        let mut def = LoftFeature::new(vec![
            LoftSection::Edges(boundary_of(&q, a)),
            LoftSection::Edges(boundary_of(&q, b)),
        ]);
        def.output = Output::Solid;
        q.add_loft(def).unwrap();
        assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
        let v = solid_volume(&q);
        let hex_area = 1.5 * (3.0 as Real).sqrt() * 144.0; // 374.1
        assert!(v > 400.0 * 10.0 * 0.9 && v < hex_area * 10.0 * 1.1, "{v}");
    }
}

/// A planar patch of a circle on a plane `z` above XY.
fn patch_circle_at(p: &mut PartDocument, z: Real, r: Real) -> String {
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: z,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(w),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    p.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), r)
        .unwrap();
    let rg = p.sketches[i].sketch.regions();
    let id = p.sketches[i].id.clone();
    op(
        p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: Vec::new(),
            sketch: Some(id),
            profile: Some(ProfileRef::of(&rg[0], rg[0].interior_point())),
            solid: false,
            tangent: None,
            smooth: false,
        }),
    )
}

/// Loft between surfaces with smooth boundaries (spec 5.4a F13): circles have no corners, so the
/// joints of their edges stand in, and against corners a circle is cut where it comes nearest
/// them. Two circles (r 10 at z = 0, r 6 at z = 10) give the frustum
/// of a cone (π h / 3 · (R² + R r + r²) = 2051.3), a circle and a square a closed solid between
/// them.
#[test]
fn loft_between_surfaces_with_smooth_boundaries() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let frustum = PI * 10.0 / 3.0 * (100.0 + 60.0 + 36.0);
    for square in [false, true] {
        let mut p = PartDocument::default();
        let a = patch_circle_at(&mut p, 0.0, 10.0);
        let b = if square {
            patch_polygon_at(
                &mut p,
                10.0,
                &[(-6.0, -6.0), (6.0, -6.0), (6.0, 6.0), (-6.0, 6.0)],
            )
        } else {
            patch_circle_at(&mut p, 10.0, 6.0)
        };
        let mut def = LoftFeature::new(vec![
            LoftSection::Edges(boundary_of(&p, &a)),
            LoftSection::Edges(boundary_of(&p, &b)),
        ]);
        def.output = Output::Solid;
        p.add_loft(def).unwrap();
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        let v = solid_volume(&p);
        if square {
            // Between the square's prism (1440) and the circle's (3141.6); the circle is cut
            // where it comes nearest the square's corners, so all four corners are kept: one
            // bridge per side (2 surfaces + 4 bridges).
            assert!(v > 1440.0 && v < 3141.6, "{v}");
            let solid = p.exact_bodies.0.iter().find(|s| !s.is_open()).unwrap();
            let b = cadcraft3d::kernel::exact::to_brep(std::slice::from_ref(solid)).unwrap();
            assert_eq!(b.faces().count(), 6);
        } else {
            close(v, frustum, 5e-3);
        }
    }
}

/// A planar patch of a 40 × 40 square with a 10 × 10 hole, on a plane `z` above XY.
fn holed_patch_at(p: &mut PartDocument, z: Real) -> String {
    let w = p
        .add_work(WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::XY),
            distance: z,
        })))
        .unwrap();
    let i = p
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(w),
                ..Default::default()
            },
            &opts(),
        )
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    sk.add_rectangle_two_point(Point2::new(-20.0, -20.0), Point2::new(20.0, 20.0))
        .unwrap();
    sk.add_rectangle_two_point(Point2::new(-5.0, -5.0), Point2::new(5.0, 5.0))
        .unwrap();
    let r = p.sketches[i].sketch.regions();
    let outer = r
        .iter()
        .max_by(|a, b| a.area().total_cmp(&b.area()))
        .unwrap();
    let id = p.sketches[i].id.clone();
    op(
        p,
        BodyOp::Patch(PatchOp {
            guides: Vec::new(),
            edges: Vec::new(),
            sketch: Some(id),
            profile: Some(ProfileRef::of(outer, outer.interior_point())),
            solid: false,
            tangent: None,
            smooth: false,
        }),
    )
}

/// Loft between two surfaces with a hole each (spec 5.4a F13): the outer boundaries are bridged
/// and so are the holes (paired nearest), so Output Solid is a solid with the hole through it:
/// 40 × 40 × 10 − 10 × 10 × 10.
#[test]
fn loft_between_surfaces_with_holes() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let mut p = PartDocument::default();
    let a = holed_patch_at(&mut p, 0.0);
    let b = holed_patch_at(&mut p, 10.0);
    assert_eq!(boundary_of(&p, &a).len(), 8, "outer rim and hole");
    let mut def = LoftFeature::new(vec![
        LoftSection::Edges(boundary_of(&p, &a)),
        LoftSection::Edges(boundary_of(&p, &b)),
    ]);
    def.output = Output::Solid;
    p.add_loft(def).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    close(solid_volume(&p), 15000.0, 1e-4);
    let solid = p.exact_bodies.0.iter().find(|s| !s.is_open()).unwrap();
    let br = cadcraft3d::kernel::exact::to_brep(std::slice::from_ref(solid)).unwrap();
    assert_eq!(
        br.faces().count(),
        10,
        "2 holed faces, 4 outside, 4 in the hole"
    );
}

/// Boundary Patch with the Tangent condition (spec 5.4 Boundary Patch): the 10 × 10 hole of a
/// planar surface is filled flat (leaving each side along the plane: area 100, every point on
/// it), and with Contact the same.
#[test]
fn tangent_patch_of_a_hole_in_a_plane_is_flat() {
    for tangent in [None, Some(1.0)] {
        let mut p = PartDocument::default();
        let s = holed_patch_at(&mut p, 0.0);
        let hole: Vec<SurfEdge> = boundary_of(&p, &s)
            .into_iter()
            .filter(|e| e.hint[0].abs() <= 5.0 + 1e-6 && e.hint[1].abs() <= 5.0 + 1e-6)
            .collect();
        assert_eq!(hole.len(), 4);
        let before = sheet_area(&p);
        op(
            &mut p,
            BodyOp::Patch(PatchOp {
                guides: Vec::new(),
                edges: hole,
                sketch: None,
                profile: None,
                solid: false,
                tangent,
                smooth: false,
            }),
        );
        close(sheet_area(&p) - before, 100.0, 1e-3);
        let patch = p
            .exact_bodies
            .0
            .iter()
            .find(|b| b.name.as_deref() == Some("BoundaryPatch2"))
            .unwrap();
        let zmax = patch
            .triangles()
            .unwrap()
            .iter()
            .flatten()
            .map(|q| q.z.abs())
            .fold(0.0, Real::max);
        assert!(zmax < 1e-6, "{tangent:?}: {zmax}");
    }
}

/// Boundary Patch with the Tangent condition on the open top of four upright walls (20 × 20,
/// 10 high): the patch leaves every wall going straight up and closes over as a dome; Contact
/// gives the flat lid.
#[test]
#[ignore = "known: the kernel's fill refuses the Tangent patch over four walls (\"it folds\", solidcraft_geom `fill_iso`, not vendored); CI red since 2026-11-09"]
fn tangent_patch_over_four_walls_is_a_dome() {
    for tangent in [None, Some(1.0)] {
        let mut p = PartDocument::default();
        wall(
            &mut p,
            &[
                (0.0, 0.0),
                (20.0, 0.0),
                (20.0, 20.0),
                (0.0, 20.0),
                (0.0, 0.0),
            ],
            10.0,
        );
        let rim: Vec<SurfEdge> = [[10.0, 0.0], [20.0, 10.0], [10.0, 20.0], [0.0, 10.0]]
            .iter()
            .map(|[x, y]| edge(&p, [*x, *y, 5.0], [*x, *y, 10.0]))
            .collect();
        op(
            &mut p,
            BodyOp::Patch(PatchOp {
                guides: Vec::new(),
                edges: rim,
                sketch: None,
                profile: None,
                solid: false,
                tangent,
                smooth: false,
            }),
        );
        let patch = p
            .exact_bodies
            .0
            .iter()
            .find(|b| b.name.as_deref() == Some("BoundaryPatch1"))
            .unwrap();
        let pts: Vec<_> = patch.triangles().unwrap().into_iter().flatten().collect();
        let zmax = pts.iter().map(|q| q.z).fold(Real::MIN, Real::max);
        if tangent.is_none() {
            close(zmax, 10.0, 1e-9);
            continue;
        }
        assert!(zmax > 17.0, "a dome: {zmax}");
        // Next to the middle of a wall the patch rises steeply (tangent to the wall).
        let near: Vec<_> = pts
            .iter()
            .filter(|q| q.y > 0.05 && q.y < 0.6 && (q.x - 10.0).abs() < 3.0)
            .collect();
        assert!(!near.is_empty());
        assert!(
            near.iter().all(|q| q.z - 10.0 > 2.0 * q.y),
            "leaves the wall upwards"
        );
    }
}

/// Loft between a holed surface and a plain one (spec 5.4a F13): only the outer boundaries pair;
/// Output Surface bridges them, Output Solid is refused (the hole would stay open) and nothing
/// changes.
#[test]
fn loft_between_a_holed_and_a_plain_surface() {
    use cadcraft3d::part::{LoftFeature, LoftSection};
    let mut p = PartDocument::default();
    let a = holed_patch_at(&mut p, 0.0);
    let b = patch_polygon_at(
        &mut p,
        10.0,
        &[(-20.0, -20.0), (20.0, -20.0), (20.0, 20.0), (-20.0, 20.0)],
    );
    let sections = vec![
        LoftSection::Edges(boundary_of(&p, &a)),
        LoftSection::Edges(boundary_of(&p, &b)),
    ];
    let mut solid = LoftFeature::new(sections.clone());
    solid.output = Output::Solid;
    let n = p.features.len();
    let err = p.add_loft(solid).unwrap_err().to_string();
    assert!(err.contains("openings"), "{err}");
    assert_eq!(p.features.len(), n);
    let mut surf = LoftFeature::new(sections);
    surf.output = Output::Surface;
    p.add_loft(surf).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    // The outer walls only: 4 × 40 × 10.
    let bridge = p
        .exact_bodies
        .0
        .iter()
        .find(|s| s.name.as_deref() == Some("Loft1"))
        .unwrap();
    let area: Real = bridge
        .triangles()
        .unwrap()
        .iter()
        .map(|[a, b, c]| (b - a).cross(&(c - a)).norm() / 2.0)
        .sum();
    close(area, 1600.0, 1e-4);
}

/// Trim of a curved surface by a closed sketch rectangle (spec 5.4a T2): the hole keeps sharp
/// corners — each the point of the surface over the rectangle's corner. A cylinder r 30 (an arc on
/// XZ extruded 40 along -Y) and a 10 × 20 rectangle on XY below it: the hole on the surface is
/// 20 · r · 2 asin(5 / r) = 200.94 (rounded corners would take less).
#[test]
fn trim_a_curved_surface_by_a_closed_rectangle_keeps_its_corners() {
    let mut p = PartDocument::default();
    let (i, arc) = xz_sketch(&mut p, |sk| {
        let o = sk.add_point(Point2::new(0.0, 0.0));
        let a = sk.add_point(Point2::new(
            30.0 * (0.25 as Real).cos(),
            30.0 * (0.25 as Real).sin(),
        ));
        let b = sk.add_point(Point2::new(
            -30.0 * (0.25 as Real).cos(),
            30.0 * (0.25 as Real).sin(),
        ));
        vec![sk.add_arc(o, a, b).unwrap()]
    });
    let mut f = ExtrudeFeature::new(Vec::new(), 40.0);
    f.output = Output::Surface;
    f.open = Some(OpenProfile {
        curves: arc,
        flip: false,
        match_shape: false,
    });
    let s = p.add_extrude(i, f).unwrap();
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let before = sheet_area(&p);
    let ys: Vec<Real> = p
        .exact_bodies
        .0
        .iter()
        .flat_map(|b| b.triangles().unwrap())
        .flatten()
        .map(|q| q.y)
        .collect();
    let (y0, y1) = ys
        .iter()
        .fold((Real::MAX, Real::MIN), |(a, b), y| (a.min(*y), b.max(*y)));
    let ym = 0.5 * (y0 + y1);
    let k = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[k]
        .sketch
        .add_rectangle_two_point(Point2::new(-5.0, ym - 10.0), Point2::new(5.0, ym + 10.0))
        .unwrap();
    let sid = p.sketches[k].id.clone();
    op(
        &mut p,
        BodyOp::Trim(TrimOp {
            surface: s,
            tool: TrimTool::Sketch(sid),
            remove: [0.0, ym, 30.0],
            more: Vec::new(),
            invert: false,
        }),
    );
    let hole = before - sheet_area(&p);
    let want = 20.0 * 30.0 * 2.0 * (5.0 as Real / 30.0).asin();
    close(hole, want, 2e-3);
    // The hole's rim is the rectangle seen from above, corners included: every rim point lies on
    // one of its sides (a rounded corner cuts inside them), and a rim point stands at each corner.
    let opts = cadcraft3d::kernel::TessellationOptions::default();
    let mut rim = Vec::new();
    for (e, _) in p.body.edges() {
        let pts = p.body.sample_edge(e, &opts).unwrap();
        if pts
            .iter()
            .all(|q| q.x.abs() <= 5.0 + 1e-3 && (q.y - ym).abs() <= 10.0 + 1e-3)
        {
            rim.extend(pts);
        }
    }
    assert!(!rim.is_empty(), "the hole has no rim");
    for q in &rim {
        let off = (5.0 - q.x.abs()).min(10.0 - (q.y - ym).abs());
        assert!(off.abs() < 1e-3, "off the rectangle by {off} at {q:?}");
    }
    for (x, y) in [(-5.0, -10.0), (5.0, -10.0), (5.0, 10.0), (-5.0, 10.0)] {
        let d = rim
            .iter()
            .map(|q| (q.x - x).hypot(q.y - ym - y))
            .fold(Real::MAX, Real::min);
        assert!(d < 1e-3, "no rim point at corner ({x}, {y}): nearest {d}");
    }
}

/// The patch of a tube's rim (R `r` at height `h`, about Z): for each display vertex off the rim,
/// its distance from the rim and the angle (radians) its exact normal makes with the plane of the
/// wall's normal there (the wall's tangent plane is upright), sorted by the distance.
fn turn_from_rim(p: &PartDocument, name: &str, r: Real, h: Real) -> Vec<(Real, Real)> {
    use cadcraft3d::kernel::exact::face_normal_near;
    let s = p
        .exact_bodies
        .0
        .iter()
        .find(|s| s.name.as_deref() == Some(name))
        .unwrap();
    let mut out: Vec<(Real, Real)> = s
        .triangles()
        .unwrap()
        .iter()
        .flatten()
        .filter_map(|q| {
            let rho = q.x.hypot(q.y);
            let d = (r - rho).hypot(q.z - h);
            if d < 1e-3 || rho < 1e-6 {
                return None;
            }
            let n = face_normal_near(s, q)?.normalize();
            let radial = cadcraft3d::kernel::Vector3::new(q.x / rho, q.y / rho, 0.0);
            // At the rim the normal is horizontal and radial: the turn is its lift out of that.
            Some((d, n.dot(&radial).abs().clamp(0.0, 1.0).acos()))
        })
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-6);
    out
}

/// An upright cylindrical surface R `r`, `h` high, on XY about the origin.
fn tube(p: &mut PartDocument, r: Real, h: Real) -> String {
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    p.sketches[i]
        .sketch
        .add_circle(Point2::new(0.0, 0.0), r)
        .unwrap();
    let reg = p.sketches[i].sketch.regions();
    let mut f = ExtrudeFeature::new(vec![ProfileRef::of(&reg[0], reg[0].interior_point())], h);
    f.output = Output::Surface;
    p.add_extrude(i, f).unwrap()
}

/// The free edges of the surfaces at height `z`, each by a point half way along it.
fn free_edges_at(p: &PartDocument, z: Real) -> Vec<SurfEdge> {
    let opts = cadcraft3d::kernel::TessellationOptions::default();
    let mut out = Vec::new();
    for (e, _) in p.body.edges() {
        let faces = p.body.edge_faces(e);
        let [f] = faces[..] else { continue };
        let pts = p.body.sample_edge(e, &opts).unwrap();
        let m = cadcraft3d::part::select::polyline_middle(&pts).unwrap();
        if (m.z - z).abs() < 1e-6 {
            out.push(SurfEdge {
                face: p.body.face(f).and_then(|x| x.name.clone()).unwrap(),
                hint: [m.x, m.y, m.z],
            });
        }
    }
    out
}

#[test]
fn boundary_patch_smooth_g2_leaves_a_tube_without_curvature() {
    // The top rim of an upright tube patched. Tangent (G1): the patch leaves the wall straight up
    // and bends at once (its normal turns ∝ the distance s from the rim); Smooth (G2): the wall is
    // straight along its height, so the patch's curvature across the rim is 0 there too — its
    // normal turns ∝ s², far less near the rim (spec 5.4b).
    for (r, h) in [
        (10.0, 5.0),
        (20.0, 8.0),
        (6.0, 4.0),
        (15.0, 15.0),
        (30.0, 10.0),
    ] {
        let build = |smooth: bool| {
            let mut p = PartDocument::default();
            tube(&mut p, r, h);
            let rim = free_edges_at(&p, h);
            assert!(!rim.is_empty(), "R{r}: no rim");
            let t0 = std::time::Instant::now();
            op(
                &mut p,
                BodyOp::Patch(PatchOp {
                    edges: rim,
                    tangent: Some(1.0),
                    smooth,
                    ..Default::default()
                }),
            );
            eprintln!(
                "R{r} h{h} smooth {smooth}: {:.0} ms",
                t0.elapsed().as_secs_f64() * 1e3
            );
            turn_from_rim(&p, "BoundaryPatch1", r, h)
        };
        let (g1, g2) = (build(false), build(true));
        // The mean turn per mm of the eight display vertices nearest the rim.
        let rate = |v: &[(Real, Real)]| {
            let near = &v[..v.len().min(8)];
            assert!(!near.is_empty(), "no vertices near the rim");
            near.iter().map(|x| x.1 / x.0).sum::<Real>() / near.len() as Real
        };
        let (r1, r2) = (rate(&g1), rate(&g2));
        eprintln!("R{r} h{h}: turn/mm near the rim G1 {r1:.5}, G2 {r2:.5}");
        assert!(r1 > 1e-3, "G1 bends at the rim: {g1:?}");
        assert!(r2 < 0.5 * r1, "G2 starts flatter: {r2} vs {r1}");
    }
}

#[test]
fn boundary_patch_smooth_g2_at_square_corners_is_refused() {
    // Four upright flat walls: at each corner G2 asks the patch to have no curvature across two
    // walls at once; the kernel's fill misses its tolerance there and the patch is refused with
    // the reason, the part unchanged (never a silently weaker G1).
    let mut p = PartDocument::default();
    wall(
        &mut p,
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ],
        5.0,
    );
    let rim = free_edges_at(&p, 5.0);
    let n = p.features.len();
    let tangent = PatchOp {
        edges: rim,
        tangent: Some(1.0),
        ..Default::default()
    };
    let e = p
        .add_body_op(BodyOpFeature::new(BodyOp::Patch(PatchOp {
            smooth: true,
            ..tangent.clone()
        })))
        .unwrap_err();
    eprintln!("{e:?}");
    assert!(format!("{e:?}").contains("do not bound a patch"), "{e:?}");
    assert_eq!(p.features.len(), n);
    // Tangent works there.
    op(&mut p, BodyOp::Patch(tangent));
}
