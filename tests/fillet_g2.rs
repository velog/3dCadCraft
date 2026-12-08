//! Fillet with Smooth (G2) continuity (`docs/spec/2.4-fillet.md`, Continuity): the kernel's
//! curvature-continuous round between the same contact lines as the circular (G1) round of
//! that radius. Its section is not a circle (no curvature at its ends), so its face differs from
//! the G1 round's in area while the material it takes or adds stays within a few per cent of
//! the G1 round's (between two planes the kernel's G2 section encloses the same area).

mod common;
use common::*;

use cadcraft3d::kernel::Real;
use cadcraft3d::part::{BlendFeature, EdgeRef, FilletContinuity, FilletSet, PartDocument};

fn fine(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter_map(|s| s.volume_at(1e-3))
        .sum()
}

fn healthy(p: &PartDocument, what: &str) {
    assert!(p.exact, "{what}: rebuilt faceted");
    assert!(
        p.feature_health.is_empty(),
        "{what}: {:?}",
        p.feature_health
    );
    for (s, sol) in p.body.solids() {
        if !sol.open {
            p.body
                .validate_solid(s)
                .unwrap_or_else(|e| panic!("{what}: {e}"));
        }
    }
}

/// Area of the faces named `Fillet1:Round…`.
fn round_area(p: &PartDocument) -> Real {
    let mut a = 0.0;
    for s in &p.exact_bodies.0 {
        let sig = s.face_signatures(1e-3).unwrap_or_else(|e| panic!("{e}"));
        for (n, f) in s.names().iter().zip(sig) {
            if n.as_deref().is_some_and(|n| n.starts_with("Fillet1:Round")) {
                a += f.area;
            }
        }
    }
    a
}

/// `edges` rounded at `r`, G1 and G2: both build, the G2 round is another surface (its area
/// differs by more than 1e-4), the material it changes is within 5 % of the G1 round's.
/// Returns (volume before, G1, G2).
fn both(p: &PartDocument, edges: Vec<EdgeRef>, r: Real, what: &str) -> (Real, Real, Real) {
    let before = fine(p);
    let mut g1 = p.clone();
    g1.add_blend(BlendFeature::fillet(edges.clone(), r))
        .unwrap_or_else(|e| panic!("{what} G1: {e}"));
    healthy(&g1, what);
    let mut g2 = p.clone();
    let mut f = BlendFeature::fillet(edges, r);
    f.continuity = FilletContinuity::Smooth;
    g2.add_blend(f).unwrap_or_else(|e| panic!("{what} G2: {e}"));
    healthy(&g2, what);
    let (a1, a2) = (round_area(&g1), round_area(&g2));
    assert!(a1 > 0.0 && a2 > 0.0, "{what}: no round named ({a1}, {a2})");
    assert!(
        (a2 - a1).abs() > 1e-4 * a1,
        "{what}: the G2 round has the G1 round's area ({a1} vs {a2})"
    );
    let (v1, v2) = (fine(&g1), fine(&g2));
    assert!(
        ((v2 - before) - (v1 - before)).abs() <= 0.05 * (v1 - before).abs(),
        "{what}: sharp {before}, G1 {v1}, G2 {v2}"
    );
    (before, v1, v2)
}

/// Convex: the rounds take material off.
fn convex(p: &PartDocument, edges: Vec<EdgeRef>, r: Real, what: &str) {
    let (v0, v1, v2) = both(p, edges, r, what);
    assert!(
        v1 < v0 - 1e-3 && v2 < v0 - 1e-3,
        "{what}: sharp {v0}, G1 {v1}, G2 {v2}"
    );
}

fn top_front(w: Real) -> Vec<EdgeRef> {
    vec![EdgeRef {
        faces: ["Box1:Top".into(), "Box1:Front".into()],
        hint: [w / 2.0, 0.0, 20.0],
    }]
}

#[test]
fn g2_rounds_of_straight_edges() {
    for r in [2.0, 5.0] {
        let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
        convex(&p, top_front(80.0), r, &format!("top front r {r}"));
    }
    // The four vertical edges of a plate.
    let p = plate(80.0, 60.0, 20.0);
    convex(&p, vertical(&p, 80.0, 60.0, 20.0), 6.0, "vertical edges");
}

#[test]
fn g2_round_of_a_cylinders_rim() {
    let mut p = plate(80.0, 60.0, 20.0);
    let t = top(&p, 20.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_circle(at(40.0, 30.0, 20.0), 12.0).unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    boss(&mut p, j, 15.0, move |g| {
        let ip = g.interior_point();
        let q = plane.point_at(ip.x, ip.y);
        (q.x - 40.0).hypot(q.y - 30.0) < 12.0
    });
    let rim = edges_where(&p, |h| {
        (h[2] - 35.0).abs() < 1e-6 && ((h[0] - 40.0).hypot(h[1] - 30.0) - 12.0).abs() < 1e-3
    });
    assert!(!rim.is_empty(), "no rim");
    convex(&p, rim, 3.0, "boss rim");
}

#[test]
fn g2_round_of_a_concave_edge_adds_material() {
    // A boss on a plate: its foot is concave.
    let mut p = plate(80.0, 60.0, 20.0);
    let t = top(&p, 20.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_rectangle_two_point(at(20.0, 20.0, 20.0), at(60.0, 40.0, 20.0))
            .unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    boss(&mut p, j, 10.0, move |g| {
        let ip = g.interior_point();
        let q = plane.point_at(ip.x, ip.y);
        q.x > 20.0 && q.x < 60.0 && q.y > 20.0 && q.y < 40.0
    });
    let foot = edges_where(&p, |h| {
        (h[2] - 20.0).abs() < 1e-6 && (h[1] - 20.0).abs() < 1e-6 && h[0] > 21.0 && h[0] < 59.0
    });
    assert_eq!(foot.len(), 1, "{foot:?}");
    let (v0, v1, v2) = both(&p, foot, 3.0, "concave foot");
    assert!(
        v0 < v1 - 1e-3 && v0 < v2 - 1e-3,
        "sharp {v0}, G1 {v1}, G2 {v2}"
    );
}

#[test]
fn g2_sets_of_two_radii_and_save_load() {
    let base = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let mut p = base.clone();
    let mut f = BlendFeature::fillet(top_front(80.0), 3.0);
    f.continuity = FilletContinuity::Smooth;
    f.sets.push(FilletSet {
        edges: vec![EdgeRef {
            faces: ["Box1:Top".into(), "Box1:Back".into()],
            hint: [40.0, 60.0, 20.0],
        }],
        radius: 6.0,
    });
    p.add_blend(f).unwrap_or_else(|e| panic!("{e}"));
    healthy(&p, "two sets");
    // Each set as a G2 fillet of its own: the same body.
    let mut q = base;
    for (edges, r) in [
        (top_front(80.0), 3.0),
        (
            vec![EdgeRef {
                faces: ["Box1:Top".into(), "Box1:Back".into()],
                hint: [40.0, 60.0, 20.0],
            }],
            6.0,
        ),
    ] {
        let mut g = BlendFeature::fillet(edges, r);
        g.continuity = FilletContinuity::Smooth;
        q.add_blend(g).unwrap_or_else(|e| panic!("{e}"));
    }
    let (a, b) = (fine(&p), fine(&q));
    assert!((a - b).abs() < 1e-6 * a, "{a} vs {b}");
    let text = serde_json::to_string(&p.features).unwrap();
    assert!(text.contains("\"continuity\":\"Smooth\""), "{text}");
    let back: Vec<cadcraft3d::part::Feature> = serde_json::from_str(&text).unwrap();
    assert_eq!(back, p.features);
    // A G1 fillet writes no continuity (old builds read it unchanged).
    let mut g1 = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    g1.add_blend(BlendFeature::fillet(top_front(80.0), 3.0))
        .unwrap();
    let text = serde_json::to_string(&g1.features).unwrap();
    assert!(!text.contains("continuity"), "{text}");
}
