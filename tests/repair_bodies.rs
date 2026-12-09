//! Repair Bodies (`docs/spec/7.7d-repair-bodies.md`): Find Errors on real parts — surfaces left
//! unstitched, an open quilt, an imported solid — and the Stitch it proposes, which leaves the
//! part unchanged when it cannot be built.

mod common;

use cadcraft3d::part::import::ImportOp;
use cadcraft3d::part::repair::{self, ErrorKind, Health};
use cadcraft3d::part::surface_op::SurfEdge;
use cadcraft3d::part::{BodyOp, BodyOpFeature, Output};
use cadcraft3d::sketch::EntityId;
use common::*;

/// A surface extruded `h` along +Z from lines through `pts` on XY (a closed polygon gives the
/// walls of a tube).
fn wall(p: &mut PartDocument, pts: &[(Real, Real)], h: Real) -> String {
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .expect("sketch");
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
        f.open = Some(cadcraft3d::part::OpenProfile {
            curves,
            flip: false,
            match_shape: false,
        });
        f
    };
    f.output = Output::Surface;
    p.add_extrude(i, f).expect("wall")
}

/// Two walls meeting along x = 10 are two surface bodies: their shared side is a free edge on
/// each, a gap of width 0 (not stitched), and Find Errors says Stitch. Stitch of both at the
/// default tolerance joins them: one body, no gap left.
#[test]
fn walls_left_apart_show_a_gap_and_stitch_closes_it() {
    let mut p = PartDocument::default();
    let a = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0)], 10.0);
    let b = wall(&mut p, &[(10.0, 0.0), (10.0, 10.0)], 10.0);
    let names = vec![a.clone(), b.clone()];
    let r = repair::find_errors(&p.body, &names);
    assert_eq!(r.len(), 2);
    for rep in &r {
        assert!(rep.surface);
        assert_eq!(rep.health, Health::PassesQuality, "{:?}", rep.findings);
        let gaps: Vec<_> = rep.of(ErrorKind::Gap).collect();
        assert_eq!(gaps.len(), 1, "{}: {:?}", rep.body, rep.findings);
        assert!(gaps[0].size.unwrap_or(1.0) < 1e-6);
        assert_eq!(gaps[0].edges.len(), 1);
        assert!(
            gaps[0].faces.len() == 2,
            "both faces named: {:?}",
            gaps[0].faces
        );
        // The other three sides of each wall are an opening (its free rim).
        assert_eq!(rep.of(ErrorKind::Opening).count(), 1);
    }
    assert_eq!(repair::gaps_within(&r, 0.00025), (2, 0));

    let op = repair::stitch_op(&p.body, &names, 0.00025, false).expect("stitch");
    p.add_body_op(BodyOpFeature::new(BodyOp::Stitch(op)))
        .expect("stitched");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let all = repair::candidates(&p);
    assert_eq!(all.len(), 1, "{all:?}");
    let r = repair::find_errors(&p.body, &all);
    assert_eq!(r[0].of(ErrorKind::Gap).count(), 0, "{:?}", r[0].findings);
    assert_eq!(r[0].of(ErrorKind::Opening).count(), 1);
}

/// The walls of a rectangle, open at both ends: one surface body with two openings (bottom and
/// top rims, four edges each), nothing else.
#[test]
fn an_open_tube_has_two_openings() {
    let mut p = PartDocument::default();
    let t = wall(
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
    let r = repair::find_errors(&p.body, &[t]);
    assert_eq!(r[0].health, Health::PassesQuality);
    let holes: Vec<_> = r[0].of(ErrorKind::Opening).collect();
    assert_eq!(holes.len(), 2, "{:?}", r[0].findings);
    assert!(holes.iter().all(|h| h.edges.len() == 4));
    assert_eq!(r[0].findings.len(), 2, "{:?}", r[0].findings);
}

/// An imported plate with a through hole (one closed circle edge per rim) is a healthy solid:
/// the hole's seams are no free edges.
#[test]
fn an_imported_plate_is_healthy() {
    let file = "tests/data/plate_hole.stp";
    let text = std::fs::read_to_string(file).expect(file);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect(file);
    let names = repair::candidates(&p);
    assert_eq!(names.first().map(String::as_str), Some("Import1"));
    let r = repair::find_errors(&p.body, &names);
    assert_eq!(r[0].health, Health::Healthy, "{:?}", r[0].findings);
}

/// A Stitch that cannot be made (one surface only) is refused before the part changes.
#[test]
fn a_refused_stitch_changes_nothing() {
    let mut p = PartDocument::default();
    let a = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0)], 10.0);
    let before = p.features.len();
    assert!(repair::stitch_op(&p.body, &[a], 0.01, false).is_err());
    assert_eq!(p.features.len(), before);
}

/// A STEP of a box's five faces (top missing), each its own surface model, as a careless
/// exporter writes them: five surface bodies, every shared side a gap of width 0 (two per
/// joint), the top rim's edges openings. Stitch of all five makes one open quilt whose only
/// finding is the opening of the missing top (four edges).
#[test]
fn imported_loose_faces_stitch_into_an_open_box() {
    let file = "tests/data/open_box_faces.stp";
    let text = std::fs::read_to_string(file).expect(file);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect(file);
    let names = repair::candidates(&p);
    assert_eq!(names.len(), 5, "{names:?}");
    let r = repair::find_errors(&p.body, &names);
    let gaps: usize = r.iter().map(|x| x.of(ErrorKind::Gap).count()).sum();
    assert_eq!(gaps, 16, "8 joints, a free edge on each side");
    assert!(
        r.iter()
            .all(|x| x.surface && x.health == Health::PassesQuality)
    );
    assert_eq!(repair::gaps_within(&r, 0.00025), (16, 0));

    let op = repair::stitch_op(&p.body, &names, 0.00025, false).expect("stitch");
    p.add_body_op(BodyOpFeature::new(BodyOp::Stitch(op)))
        .expect("stitched");
    let all = repair::candidates(&p);
    assert_eq!(all.len(), 1, "{all:?}");
    let r = repair::find_errors(&p.body, &all);
    assert_eq!(r[0].findings.len(), 1, "{:?}", r[0].findings);
    let top = r[0].of(ErrorKind::Opening).next().expect("the top");
    assert_eq!(top.edges.len(), 4);
}

/// The free edges of opening `f` as the Boundary Patch's [`SurfEdge`]s (a face along each, its
/// middle).
fn opening_edges(p: &PartDocument, f: &repair::Finding) -> Vec<SurfEdge> {
    let opts = TessellationOptions::default();
    f.edges
        .iter()
        .filter_map(|&e| {
            let face = p
                .body
                .edge_faces(e)
                .first()
                .and_then(|x| p.body.face(*x))
                .and_then(|x| x.name.clone())?;
            let pts = p.body.sample_edge(e, &opts).ok()?;
            let m = cadcraft3d::part::select::polyline_middle(&pts)?;
            Some(SurfEdge {
                face,
                hint: [m.x, m.y, m.z],
            })
        })
        .collect()
}

/// The highest display point of the part (mm).
fn top_z(p: &PartDocument) -> Real {
    p.body
        .faces()
        .filter_map(|(_, f)| f.mesh.as_ref())
        .flat_map(|m| m.positions.iter().map(|q| q.z))
        .fold(Real::MIN, Real::max)
}

/// The four walls of a rectangle as one surface body.
fn tube(p: &mut PartDocument) -> String {
    wall(
        p,
        &[
            (0.0, 0.0),
            (20.0, 0.0),
            (20.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ],
        5.0,
    )
}

/// Unstitch takes the front wall out of the tube: two surface bodies, the wall's two sides
/// now gaps of width 0 on each body (four findings), each body shown by its feature's name.
#[test]
fn unstitch_takes_a_face_out_of_its_quilt() {
    let mut p = PartDocument::default();
    let t = tube(&mut p);
    let front = face_where(&p, |q| q.y.abs() < 1e-6);
    let at = face_ref(&p, &front, [10.0, 0.0, 2.5]);
    let op = repair::unstitch_op(vec![at]).expect("unstitch");
    let id = p
        .add_body_op(BodyOpFeature::new(BodyOp::CopyObject(op)))
        .expect("unstitched");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let all = repair::candidates(&p);
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(all.contains(&t) && all.contains(&id), "{all:?}");
    let r = repair::find_errors(&p.body, &all);
    let gaps: usize = r.iter().map(|x| x.of(ErrorKind::Gap).count()).sum();
    assert_eq!(gaps, 4, "{r:?}");
    assert!(r.iter().all(|x| x.surface));
    // The gaps of the tube's report name the wall's body as the browser does.
    let mut r = r;
    repair::relabel(&mut r, |n| p.body_display_name(n));
    let named = r
        .iter()
        .flat_map(|x| x.of(ErrorKind::Gap))
        .filter(|f| f.text.ends_with(&p.body_display_name(&id)))
        .count();
    assert_eq!(named, 2, "{r:?}");
}

/// Unstitch with no face is refused before the part changes.
#[test]
fn unstitch_needs_faces() {
    assert!(repair::unstitch_op(Vec::new()).is_err());
}

/// Transfer Surface: the right wall of an L of two walls moves to a lone wall and is stitched
/// to it there (one Undo step of two features). Two bodies stay; the transferred wall has no
/// gap to its new body. A transfer to a solid is refused and leaves the part as it was.
#[test]
fn transfer_moves_a_face_to_another_surface() {
    let mut p = PartDocument::default();
    let l = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], 10.0);
    let b = wall(&mut p, &[(10.0, 10.0), (0.0, 10.0)], 10.0);
    let right = face_where(&p, |q| (q.x - 10.0).abs() < 1e-6);
    let at = face_ref(&p, &right, [10.0, 5.0, 5.0]);
    let before = p.features.len();
    repair::transfer(&mut p, vec![at.clone()], Some(&b), false, 0.00025).expect("transfer");
    assert_eq!(p.features.len(), before + 2);
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let all = repair::candidates(&p);
    assert_eq!(all.len(), 2, "{all:?}");
    let r = repair::find_errors(&p.body, &all);
    // The only joints left apart are where the L was cut: x = 10, y = 0 (one per side).
    let gaps: Vec<_> = r.iter().flat_map(|x| x.of(ErrorKind::Gap)).collect();
    assert_eq!(gaps.len(), 2, "{r:?}");
    assert!(gaps.iter().all(|g| g.at.y.abs() < 1e-6), "{gaps:?}");
    assert!(all.contains(&l), "{all:?}");

    let mut q = plate(10.0, 10.0, 2.0);
    let w = wall(&mut q, &[(0.0, 20.0), (10.0, 20.0)], 5.0);
    let face = face_where(&q, |x| (x.y - 20.0).abs() < 1e-6);
    let at = face_ref(&q, &face, [5.0, 20.0, 2.5]);
    let n = q.features.len();
    let solid = repair::candidates(&q)
        .into_iter()
        .find(|x| *x != w)
        .expect("plate");
    assert!(repair::transfer(&mut q, vec![at], Some(&solid), false, 0.00025).is_err());
    assert_eq!(q.features.len(), n);
}

/// Boundary Patch with Stitch to the body closes the open box (stitched from loose faces) into
/// a healthy solid; without it the patch is a surface body of its own.
#[test]
fn boundary_patch_closes_the_open_box() {
    let file = "tests/data/open_box_faces.stp";
    let text = std::fs::read_to_string(file).expect(file);
    let mut p = PartDocument::default();
    p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        file,
        text.as_str(),
    ))))
    .expect(file);
    let names = repair::candidates(&p);
    let op = repair::stitch_op(&p.body, &names, 0.00025, false).expect("stitch");
    p.add_body_op(BodyOpFeature::new(BodyOp::Stitch(op)))
        .expect("stitched");
    let all = repair::candidates(&p);
    let r = repair::find_errors(&p.body, &all);
    let top = r[0].of(ErrorKind::Opening).next().expect("the top").clone();
    let edges = opening_edges(&p, &top);
    assert_eq!(edges.len(), 4);

    let mut apart = p.clone();
    let op = repair::patch_op(edges.clone(), false).expect("patch");
    apart
        .add_body_op(BodyOpFeature::new(BodyOp::Patch(op)))
        .expect("patch apart");
    assert_eq!(repair::candidates(&apart).len(), 2);

    let op = repair::patch_op(edges, true).expect("patch");
    p.add_body_op(BodyOpFeature::new(BodyOp::Patch(op)))
        .expect("patched");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    let all = repair::candidates(&p);
    assert_eq!(all.len(), 1, "{all:?}");
    let r = repair::find_errors(&p.body, &all);
    assert!(!r[0].surface, "a solid now");
    assert_eq!(r[0].health, Health::Healthy, "{:?}", r[0].findings);
    assert!(volume(&p) > 0.0);

    assert!(repair::patch_op(Vec::new(), true).is_err());
}

/// Extend Faces moves a wall's top edge up by the distance.
#[test]
fn extend_faces_lengthens_a_surface() {
    let mut p = PartDocument::default();
    let w = wall(&mut p, &[(0.0, 0.0), (10.0, 0.0)], 10.0);
    let r = repair::find_errors(&p.body, std::slice::from_ref(&w));
    let rim = r[0].of(ErrorKind::Opening).next().expect("rim").clone();
    let top: Vec<SurfEdge> = opening_edges(&p, &rim)
        .into_iter()
        .filter(|e| (e.hint[2] - 10.0).abs() < 1e-6)
        .collect();
    assert_eq!(top.len(), 1);
    let op = repair::extend_op(top, 5.0).expect("extend");
    p.add_body_op(BodyOpFeature::new(BodyOp::Extend(op)))
        .expect("extended");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    assert!((top_z(&p) - 15.0).abs() < 1e-6, "{}", top_z(&p));
    assert!(repair::extend_op(Vec::new(), 5.0).is_err());
    assert!(
        repair::extend_op(
            vec![SurfEdge {
                face: "x".into(),
                hint: [0.0; 3]
            }],
            0.0
        )
        .is_err()
    );
}

/// The panel and the browser name a body as the browser does: `SolidN` for a solid, the
/// feature's name (with `#k`) for a surface body, the file's name for an imported one.
#[test]
fn bodies_have_their_browser_names() {
    let mut p = plate(10.0, 10.0, 2.0);
    let w = wall(&mut p, &[(0.0, 20.0), (10.0, 20.0)], 5.0);
    let solid = repair::candidates(&p)
        .into_iter()
        .find(|x| *x != w)
        .expect("plate");
    assert_eq!(p.body_display_name(&solid), "Solid1");
    let wall_name = p
        .features
        .iter()
        .find(|f| f.id() == w)
        .map(|f| f.name().to_owned())
        .expect("wall");
    assert_eq!(p.body_display_name(&w), wall_name);
    assert_eq!(p.body_display_name("Nothing#3"), "Nothing#3");
}
