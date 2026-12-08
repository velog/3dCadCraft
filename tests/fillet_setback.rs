//! Fillet with Corner Setback (`docs/spec/2.4-fillet.md`, Corner Setback): at a vertex where
//! three or more rounded edges meet, the rounds run whole up to sections set back along each
//! edge and a patch fills the corner (the kernel's `fillet_setback`; with Smooth (G2) continuity
//! `fillet_g2_with_g2_corners`). Minimal takes the least setback the kernel names for the corner.

mod common;
use common::*;

use cadcraft3d::kernel::{Point3, Real};
use cadcraft3d::part::{
    BlendFeature, CornerSetback, EdgeRef, FilletContinuity, FilletSet, PartDocument,
};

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

/// The setback of the body's vertex at `at`.
fn corner(p: &PartDocument, at: [Real; 3], d: Real) -> CornerSetback {
    let q = Point3::from(at);
    let (v, _) = p
        .body
        .vertices()
        .min_by(|a, b| (a.1.point - q).norm().total_cmp(&(b.1.point - q).norm()))
        .expect("no vertex");
    CornerSetback::of_vertex(&p.body, v, d).expect("no faces at the vertex")
}

/// The three edges of a box's corner at `c` (each edge's middle lies on two of its planes).
fn corner_edges(p: &PartDocument, c: [Real; 3]) -> Vec<EdgeRef> {
    let on = |h: [Real; 3]| (0..3).filter(|&k| (h[k] - c[k]).abs() < 1e-6).count() == 2;
    edges_where(p, on)
}

/// `edges` rounded at `r` with `setbacks`, against the same rounds without them: both build,
/// valid; the set-back body is another body (volume differs), changed only near its corners
/// (by less than the cube of each setback). Returns (sharp, plain, set back).
fn compare(
    p: &PartDocument,
    edges: Vec<EdgeRef>,
    r: Real,
    setbacks: Vec<CornerSetback>,
    smooth: bool,
    what: &str,
) -> (Real, Real, Real) {
    let before = fine(p);
    let mut plain = p.clone();
    let mut f = BlendFeature::fillet(edges.clone(), r);
    if smooth {
        f.continuity = FilletContinuity::Smooth;
    }
    plain
        .add_blend(f.clone())
        .unwrap_or_else(|e| panic!("{what} plain: {e}"));
    healthy(&plain, what);
    let mut set = p.clone();
    // The setback changes the body only in a cube of the setback round each corner.
    let bound: Real = setbacks.iter().map(|c| c.distance.powi(3)).sum();
    f.setbacks = setbacks;
    set.add_blend(f)
        .unwrap_or_else(|e| panic!("{what} set back: {e}"));
    healthy(&set, what);
    let (v1, v2) = (fine(&plain), fine(&set));
    assert!(
        (v2 - v1).abs() > 1e-7 * v1,
        "{what}: the setback changed nothing ({v1} vs {v2})"
    );
    assert!(
        (v2 - v1).abs() <= bound,
        "{what}: sharp {before}, plain {v1}, set back {v2}"
    );
    (before, v1, v2)
}

#[test]
fn setback_at_one_box_corner() {
    for (r, d) in [(4.0, 8.0), (2.0, 5.0)] {
        let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
        let c = [80.0, 60.0, 20.0];
        let edges = corner_edges(&p, c);
        assert_eq!(edges.len(), 3, "{edges:?}");
        let (v0, _, v2) = compare(
            &p,
            edges,
            r,
            vec![corner(&p, c, d)],
            false,
            &format!("box corner r {r} setback {d}"),
        );
        assert!(v2 < v0 - 1e-3, "sharp {v0}, set back {v2}");
    }
}

#[test]
fn setbacks_at_two_corners_of_a_flat_box() {
    let p = PartDocument::with_box("Box1", [50.0, 30.0, 10.0]).unwrap();
    let (a, b) = ([50.0, 0.0, 10.0], [50.0, 30.0, 10.0]);
    let mut edges = corner_edges(&p, a);
    for e in corner_edges(&p, b) {
        if !edges.contains(&e) {
            edges.push(e);
        }
    }
    assert_eq!(edges.len(), 5, "{edges:?}");
    compare(
        &p,
        edges,
        2.0,
        vec![corner(&p, a, 4.0), corner(&p, b, 5.0)],
        false,
        "two corners",
    );
}

#[test]
fn setback_with_smooth_continuity() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    compare(
        &p,
        corner_edges(&p, c),
        4.0,
        vec![corner(&p, c, 8.0)],
        true,
        "G2 corner",
    );
}

#[test]
fn setback_at_a_boss_corner() {
    // A block on a plate: its top corners are convex corners of three edges.
    let mut p = plate(80.0, 60.0, 10.0);
    let t = top(&p, 10.0);
    let j = sketch_on(&mut p, &t, |s, at| {
        s.add_rectangle_two_point(at(20.0, 15.0, 10.0), at(60.0, 45.0, 10.0))
            .unwrap();
    });
    let plane = p.sketches[j].sketch.plane.clone();
    boss(&mut p, j, 12.0, move |g| {
        let ip = g.interior_point();
        let q = plane.point_at(ip.x, ip.y);
        q.x > 20.0 && q.x < 60.0 && q.y > 15.0 && q.y < 45.0
    });
    let c = [60.0, 45.0, 22.0];
    let edges = corner_edges(&p, c);
    assert_eq!(edges.len(), 3, "{edges:?}");
    compare(
        &p,
        edges,
        3.0,
        vec![corner(&p, c, 6.0)],
        false,
        "boss corner",
    );
}

#[test]
fn minimal_setback_builds_and_names_its_least() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let mut cs = corner(&p, c, 1.0);
    cs.minimal = true;
    let mut q = p.clone();
    q.add_blend({
        let mut f = BlendFeature::fillet(corner_edges(&p, c), 4.0);
        f.setbacks = vec![cs];
        f
    })
    .unwrap_or_else(|e| panic!("minimal: {e}"));
    healthy(&q, "minimal");
    assert!(fine(&q) < fine(&p) - 1e-3);
}

#[test]
fn a_setback_too_short_changes_nothing() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let mut q = p.clone();
    let mut f = BlendFeature::fillet(corner_edges(&p, c), 4.0);
    f.setbacks = vec![corner(&p, c, 0.5)];
    assert!(
        q.add_blend(f).is_err(),
        "a setback shorter than the radius built"
    );
    assert_eq!(q.features.len(), p.features.len());
    assert!((fine(&q) - fine(&p)).abs() < 1e-9);
}

#[test]
fn a_corner_that_is_gone_is_health() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let mut f = BlendFeature::fillet(corner_edges(&p, c), 4.0);
    let mut cs = corner(&p, c, 8.0);
    cs.faces = vec!["Nowhere:Face".into()];
    f.setbacks = vec![cs];
    let mut q = p.clone();
    assert!(q.add_blend(f).is_err());
}

#[test]
fn setbacks_save_load_and_stay_off_old_files() {
    let p0 = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let mut p = p0.clone();
    let mut f = BlendFeature::fillet(corner_edges(&p0, c), 4.0);
    f.setbacks = vec![corner(&p0, c, 8.0)];
    // A second set of another radius: the setback stays with the first.
    f.sets.push(FilletSet {
        edges: vec![EdgeRef {
            faces: ["Box1:Top".into(), "Box1:Front".into()],
            hint: [40.0, 0.0, 20.0],
        }],
        radius: 2.0,
    });
    p.add_blend(f).unwrap_or_else(|e| panic!("{e}"));
    healthy(&p, "with a second set");
    let text = serde_json::to_string(&p.features).unwrap();
    assert!(text.contains("\"setbacks\""), "{text}");
    let back: Vec<cadcraft3d::part::Feature> = serde_json::from_str(&text).unwrap();
    assert_eq!(back, p.features);
    // The loaded part rebuilds to the same body.
    let mut q = p0.clone();
    q.features = back;
    q.regenerate().unwrap();
    healthy(&q, "loaded");
    assert!((fine(&q) - fine(&p)).abs() < 1e-6 * fine(&p));
    // A fillet without setbacks writes none (old builds read it unchanged).
    let edges = corner_edges(&p0, c);
    let mut g = p0;
    g.add_blend(BlendFeature::fillet(edges, 4.0)).unwrap();
    let text = serde_json::to_string(&g.features).unwrap();
    assert!(!text.contains("setbacks"), "{text}");
}
