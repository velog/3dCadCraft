//! Automatic Edge Chain of Fillet / Chamfer (spec 2.4, 2.5): a pick takes the picked
//! edge and every edge tangentially connected to it with the same convexity
//! (`part::blend::tangent_chain`, what the command stores), and the chain builds as
//! one feature. Variants: a box's rim over rounded corners, a slot's rim and floor, a
//! pocket's floor with rounded corners, a U notch whose round end runs tangent into
//! its walls (and a plain hole's rim), and the floor of a round's channel whose chain
//! turns from concave to convex at a cusp, where the chain must stop.
//!
//! Removed (or added) volumes are checked with Pappus: a round r of a 90° edge takes
//! the corner area (1 − π/4)·r² along straight runs, and along an arc of radius R the
//! same area at its centroid's radius R ± 0.2234·r.

mod common;
use cadcraft3d::kernel::EdgeId;
use cadcraft3d::part::blend::{same_edge, tangent_chain};
use common::*;

/// The centroid of a round's corner area from either edge, per unit r.
const CENTROID: Real = (10.0 - 3.0 * PI) / (3.0 * (4.0 - PI));

/// The model edge whose reference hint `keep` takes (exactly one).
fn edge_at(p: &PartDocument, keep: impl Fn([Real; 3]) -> bool) -> EdgeId {
    let found: Vec<EdgeId> = p
        .body
        .edges()
        .filter(|(e, _)| edge_ref(&p.body, *e).is_some_and(|r| keep(r.hint)))
        .map(|(e, _)| e)
        .collect();
    assert!(!found.is_empty(), "no such edge");
    found[0]
}

/// The chain a pick of the edge `keep` takes.
fn chain_at(p: &PartDocument, keep: impl Fn([Real; 3]) -> bool) -> Vec<EdgeRef> {
    tangent_chain(&p.body, edge_at(p, keep))
}

/// Builds a fillet r of `chain` and returns the volume it changed (added > 0).
fn fillet_change(p: &PartDocument, chain: Vec<EdgeRef>, r: Real) -> Real {
    let mut q = p.clone();
    let before = volume(&q);
    q.add_blend(BlendFeature::fillet(chain, r)).unwrap();
    assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
    volume(&q) - before
}

fn near(got: Real, want: Real, rel: Real) {
    assert!(
        (got - want).abs() <= rel * want.abs(),
        "got {got}, want {want}"
    );
}

/// A 40 × 30 × 20 box, its vertical edges rounded R4: one top edge takes the whole rim
/// (4 lines, 4 arcs), all of it rounded r1 as one feature.
#[test]
fn rounded_box_rim() {
    let mut p = plate(40.0, 30.0, 20.0);
    let e = vertical(&p, 40.0, 30.0, 20.0);
    p.add_blend(BlendFeature::fillet(e, 4.0)).unwrap();
    let pick = |h: [Real; 3]| (h[2] - 20.0).abs() < 1e-6 && h[1].abs() < 1e-6;
    let chain = chain_at(&p, pick);
    assert_eq!(chain.len(), 8, "{chain:?}");
    assert!(chain.iter().all(|r| (r.hint[2] - 20.0).abs() < 1e-6));
    // The bottom rim is not tangent to it.
    let removed = -fillet_change(&p, chain, 1.0);
    let straight = 2.0 * (40.0 - 8.0) + 2.0 * (30.0 - 8.0);
    let want = round_loss(1.0) * (straight + 2.0 * PI * (4.0 - CENTROID));
    near(removed, want, 5e-3);
}

/// A slot (obround 20 × 10) pocketed 4 deep: its rim (convex) and its floor (concave)
/// are two chains of 4 that never mix.
#[test]
fn slot_rim_and_floor() {
    let mut p = plate(60.0, 40.0, 10.0);
    let face = top(&p, 10.0);
    let j = sketch_on(&mut p, &face, |sk, at| {
        let (a, b, c, d) = (
            sk.add_point(at(20.0, 15.0, 10.0)),
            sk.add_point(at(40.0, 15.0, 10.0)),
            sk.add_point(at(40.0, 25.0, 10.0)),
            sk.add_point(at(20.0, 25.0, 10.0)),
        );
        let (r, l) = (
            sk.add_point(at(40.0, 20.0, 10.0)),
            sk.add_point(at(20.0, 20.0, 10.0)),
        );
        sk.add_line_between(a, b).unwrap();
        sk.add_arc(r, b, c).unwrap();
        sk.add_line_between(c, d).unwrap();
        sk.add_arc(l, d, a).unwrap();
    });
    cut(&mut p, j, Some(4.0), |r| r.area() < 500.0);
    let wall = |h: [Real; 3]| (h[1] - 15.0).abs() < 1e-6 && (h[0] - 30.0).abs() < 1e-6;
    let rim = chain_at(&p, |h| wall(h) && (h[2] - 10.0).abs() < 1e-6);
    assert_eq!(rim.len(), 4, "{rim:?}");
    assert!(rim.iter().all(|r| (r.hint[2] - 10.0).abs() < 1e-6));
    let floor = chain_at(&p, |h| wall(h) && (h[2] - 6.0).abs() < 1e-6);
    assert_eq!(floor.len(), 4, "{floor:?}");
    assert!(floor.iter().all(|r| (r.hint[2] - 6.0).abs() < 1e-6));
    let removed = -fillet_change(&p, rim, 1.0);
    near(
        removed,
        round_loss(1.0) * (40.0 + 2.0 * PI * (5.0 + CENTROID)),
        5e-3,
    );
    let added = fillet_change(&p, floor, 1.0);
    near(
        added,
        round_loss(1.0) * (40.0 + 2.0 * PI * (5.0 - CENTROID)),
        5e-3,
    );
}

/// A 20 × 20 pocket 5 deep whose vertical corners are rounded R3: one floor edge takes
/// the floor's whole outline (4 lines, 4 arcs), concave, and not the rim above it.
#[test]
fn pocket_floor_with_corner_rounds() {
    let mut p = plate(60.0, 40.0, 10.0);
    let face = top(&p, 10.0);
    let j = sketch_on(&mut p, &face, |sk, at| {
        sk.add_rectangle_two_point(at(20.0, 10.0, 10.0), at(40.0, 30.0, 10.0))
            .unwrap();
    });
    cut(&mut p, j, Some(5.0), |r| r.area() < 500.0);
    let c = |x: Real, a: Real, b: Real| (x - a).abs() < 1e-6 || (x - b).abs() < 1e-6;
    let corners = edges_where(&p, |h| {
        c(h[0], 20.0, 40.0) && c(h[1], 10.0, 30.0) && h[2] > 5.5 && h[2] < 9.5
    });
    assert_eq!(corners.len(), 4, "{corners:?}");
    p.add_blend(BlendFeature::fillet(corners, 3.0)).unwrap();
    let floor = chain_at(&p, |h| {
        (h[2] - 5.0).abs() < 1e-6 && (h[1] - 10.0).abs() < 1e-6 && (h[0] - 30.0).abs() < 1e-6
    });
    assert_eq!(floor.len(), 8, "{floor:?}");
    assert!(floor.iter().all(|r| (r.hint[2] - 5.0).abs() < 1e-6));
    let added = fillet_change(&p, floor, 1.0);
    let straight = 4.0 * (20.0 - 6.0);
    near(
        added,
        round_loss(1.0) * (straight + 2.0 * PI * (3.0 - CENTROID)),
        5e-3,
    );
}

/// A U notch from the front (walls x = 25 and 35, a round end R5 tangent to both) and a
/// Ø8 hole: a wall's top edge takes wall, round end, wall — not the plate's front edges
/// it meets square — and the hole's rim is a chain of its own (one circle).
#[test]
fn u_notch_round_end_and_hole_rim() {
    let mut p = plate(60.0, 40.0, 10.0);
    let face = top(&p, 10.0);
    let j = sketch_on(&mut p, &face, |sk, at| {
        let (a, b, c, d) = (
            sk.add_point(at(25.0, 0.0, 10.0)),
            sk.add_point(at(35.0, 0.0, 10.0)),
            sk.add_point(at(35.0, 15.0, 10.0)),
            sk.add_point(at(25.0, 15.0, 10.0)),
        );
        let m = sk.add_point(at(30.0, 15.0, 10.0));
        sk.add_line_between(a, b).unwrap();
        sk.add_line_between(b, c).unwrap();
        sk.add_arc(m, c, d).unwrap();
        sk.add_line_between(d, a).unwrap();
        sk.add_circle(at(45.0, 30.0, 10.0), 4.0).unwrap();
    });
    cut(&mut p, j, None, |r| r.area() < 500.0);
    let notch = chain_at(&p, |h| {
        (h[2] - 10.0).abs() < 1e-6 && (h[0] - 25.0).abs() < 1e-6 && h[1] < 15.0
    });
    assert_eq!(notch.len(), 3, "wall, round end, wall: {notch:?}");
    let rim = chain_at(&p, |h| {
        (h[2] - 10.0).abs() < 1e-6 && (h[0] - 45.0).hypot(h[1] - 30.0) < 4.0 + 1e-3
    });
    assert_eq!(rim.len(), 1, "the hole's rim: {rim:?}");
    // Both halves of the circle are one edge to the command.
    let halves = edges_where(&p, |h| {
        (h[2] - 10.0).abs() < 1e-6 && (h[0] - 45.0).hypot(h[1] - 30.0) < 4.0 + 1e-3
    });
    assert!(halves.iter().all(|h| same_edge(&p.body, h, &rim[0])));
    let removed = -fillet_change(&p, notch, 1.0);
    near(
        removed,
        round_loss(1.0) * (2.0 * 15.0 + PI * (5.0 + CENTROID)),
        5e-3,
    );
    // The whole rim of the hole (both halves of the circle) from one reference.
    let removed = -fillet_change(&p, rim, 1.0);
    near(removed, round_loss(1.0) * 2.0 * PI * (4.0 + CENTROID), 5e-3);
}

/// The ball with a channel whose wall is rounded R4 where it meets the ball (the part of
/// `tests/fillet_tangent_rim.rs`): the round ends on the floor in arcs running tangent
/// into the floor's wall edge (concave) at one end and into the floor's edges along the
/// ball (convex) at the other, a cusp. The floor arc takes arc, wall edge and the other arc
/// and stops at the cusp; the ball edge takes only itself. The concave chain rounded r1
/// is Inventor 2027's 108131.984.
#[test]
fn chain_stops_where_convexity_changes() {
    let mut p = PartDocument::default();
    let i = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .unwrap();
    let sk = &mut p.sketches[i].sketch;
    let (a, c, b) = (
        sk.add_point(Point2::new(0.0, 0.0)),
        sk.add_point(Point2::new(0.0, 30.0)),
        sk.add_point(Point2::new(0.0, 60.0)),
    );
    sk.add_arc(c, a, b).unwrap();
    sk.add_line_between(b, a).unwrap();
    let r = sk.regions();
    p.add_revolve(
        i,
        RevolveFeature::new(region_profiles(&r, |_| true), AxisRef::Origin(1)),
    )
    .unwrap();
    let j = p
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .unwrap();
    p.sketches[j]
        .sketch
        .add_rectangle_two_point(Point2::new(-3.5, 15.0), Point2::new(5.0, 35.0))
        .unwrap();
    cut(&mut p, j, None, |_| true);
    let wall_top = edges_where(&p, |h| (h[0] + 3.5).abs() < 1e-6 && h[2] > 20.0);
    assert_eq!(wall_top.len(), 1);
    p.add_blend(BlendFeature::fillet(wall_top, 4.0)).unwrap();
    let floor = |h: [Real; 3]| (h[2] - 15.0).abs() < 1e-6;
    let arc = chain_at(&p, |h| floor(h) && h[0] < -3.6 && h[1] < 30.0);
    assert_eq!(arc.len(), 3, "arc, wall edge, arc: {arc:?}");
    assert!(arc.iter().all(|r| r.hint[0] < -3.4), "{arc:?}");
    // The two floor arcs share their faces (the round, the floor) but are two edges.
    let arcs: Vec<&EdgeRef> = arc
        .iter()
        .filter(|r| r.faces.iter().any(|f| f.starts_with("Fillet1:")))
        .collect();
    assert_eq!(arcs.len(), 2, "{arc:?}");
    assert!(arcs[0].faces.iter().all(|f| arcs[1].faces.contains(f)));
    assert!(!same_edge(&p.body, arcs[0], arcs[1]));
    assert!(same_edge(&p.body, arcs[0], arcs[0]));
    let ball = chain_at(&p, |h| floor(h) && h[0].abs() < 4.9 && h[1] < 6.0);
    assert_eq!(ball.len(), 1, "the ball edge alone: {ball:?}");
    let mut q = p.clone();
    q.add_blend(BlendFeature::fillet(arc, 1.0)).unwrap();
    check(&q, 108_131.984, 2e-5);
}
