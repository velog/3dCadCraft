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

#[test]
fn setback_distance_is_a_parameter() {
    use cadcraft3d::part::Feature;
    use cadcraft3d::part::expr::Unit;
    use cadcraft3d::part::params::{feature_field_names, feature_field_param, feature_value};
    let p0 = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let mut p = p0.clone();
    let sb = p.add_user_parameter(Unit::Mm);
    p.rename_parameter(&sb, "sb").unwrap();
    p.set_parameter_expr("sb", "8").unwrap();
    let mut f = BlendFeature::fillet(corner_edges(&p0, c), 4.0);
    f.setbacks = vec![corner(&p0, c, 8.0)];
    // The open dialog: the field takes an expression of a parameter.
    let mut draft = Feature::Blend(f);
    assert!(feature_field_names(&draft).contains(&"setback1"));
    p.apply_draft_field(&mut draft, "setback1", "sb * 1.25")
        .unwrap();
    assert_eq!(feature_value(&draft, "setback1"), Some(10.0));
    let Feature::Blend(f) = draft else {
        panic!("not a blend")
    };
    p.add_blend(f).unwrap_or_else(|e| panic!("{e}"));
    healthy(&p, "setback 10");
    let k = p.features.len() - 1;
    // The field has a parameter name of its own and keeps its equation.
    let param = feature_field_param(&p.features[k], "setback1").unwrap();
    assert!(!param.name.is_empty());
    assert_eq!(param.expr.as_deref(), Some("sb * 1.25"));
    let v10 = fine(&p);
    // A changed parameter moves the setback: 1.25 × 6 = 7.5 mm.
    p.set_parameter_expr("sb", "6").unwrap();
    p.regenerate().unwrap();
    healthy(&p, "setback 7.5");
    assert_eq!(feature_value(&p.features[k], "setback1"), Some(7.5));
    let v75 = fine(&p);
    assert!((v75 - v10).abs() > 1e-6 * v10, "{v10} vs {v75}");
    // The same as a plain 7.5 mm setback.
    let mut q = p0.clone();
    let mut g = BlendFeature::fillet(corner_edges(&p0, c), 4.0);
    g.setbacks = vec![corner(&p0, c, 7.5)];
    q.add_blend(g).unwrap();
    assert!((fine(&q) - v75).abs() < 1e-6 * v75, "{} vs {v75}", fine(&q));
    // A Minimal corner has no distance field.
    let Feature::Blend(mut b) = p.features[k].clone() else {
        panic!("not a blend")
    };
    b.setbacks[0].minimal = true;
    assert!(!feature_field_names(&Feature::Blend(b)).contains(&"setback1"));
}

#[test]
fn removing_a_corner_moves_its_followers_parameters() {
    use cadcraft3d::part::Feature;
    use cadcraft3d::part::params::feature_field_param;
    let p = PartDocument::with_box("Box1", [50.0, 30.0, 10.0]).unwrap();
    let (a, b) = ([50.0, 0.0, 10.0], [50.0, 30.0, 10.0]);
    let mut f = BlendFeature::fillet(corner_edges(&p, a), 2.0);
    f.setbacks = vec![corner(&p, a, 4.0), corner(&p, b, 5.0)];
    let mut draft = Feature::Blend(f);
    p.apply_draft_field(&mut draft, "setback2", "far = 5")
        .unwrap();
    let Feature::Blend(mut f) = draft else {
        panic!("not a blend")
    };
    f.remove_setback(0);
    assert_eq!(f.setbacks.len(), 1);
    assert_eq!(f.setbacks[0].distance, 5.0);
    let param = feature_field_param(&Feature::Blend(f.clone()), "setback1").unwrap();
    assert_eq!(param.name, "far");
    assert!(feature_field_param(&Feature::Blend(f), "setback2").is_none());
}

#[test]
fn setback_in_a_second_set() {
    // The corner's three edges are the second set (r 3); the first set (r 2) is an edge far
    // from it. Built as the first set instead, the body is the same.
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let c = [80.0, 60.0, 20.0];
    let far = edges_where(&p, |h| h[0].abs() < 1e-6 && h[1].abs() < 1e-6);
    assert_eq!(far.len(), 1, "{far:?}");
    let mut second = BlendFeature::fillet(far.clone(), 2.0);
    second.sets.push(FilletSet {
        edges: corner_edges(&p, c),
        radius: 3.0,
    });
    second.setbacks = vec![corner(&p, c, 6.0)];
    let mut q = p.clone();
    q.add_blend(second)
        .unwrap_or_else(|e| panic!("second set: {e}"));
    healthy(&q, "second set");
    let mut first = BlendFeature::fillet(corner_edges(&p, c), 3.0);
    first.sets.push(FilletSet {
        edges: far.clone(),
        radius: 2.0,
    });
    first.setbacks = vec![corner(&p, c, 6.0)];
    let mut r = p.clone();
    r.add_blend(first)
        .unwrap_or_else(|e| panic!("first set: {e}"));
    healthy(&r, "first set");
    assert!(
        (fine(&q) - fine(&r)).abs() < 1e-6 * fine(&r),
        "{} vs {}",
        fine(&q),
        fine(&r)
    );
    // Without the setback the second set's corner is another body.
    let mut plain = BlendFeature::fillet(far, 2.0);
    plain.sets.push(FilletSet {
        edges: corner_edges(&p, c),
        radius: 3.0,
    });
    let mut s = p.clone();
    s.add_blend(plain).unwrap();
    assert!((fine(&s) - fine(&q)).abs() > 1e-7 * fine(&s));
}

/// A box corner whose three edges are in two sets (two at `ra`, one at `rb`) set back `d`.
fn two_radii(p: &PartDocument, ra: Real, rb: Real, d: Real, smooth: bool) -> BlendFeature {
    let c = [80.0, 60.0, 20.0];
    let mut edges = corner_edges(p, c);
    let last = edges.pop().unwrap();
    let mut f = BlendFeature::fillet(edges, ra);
    f.sets.push(FilletSet {
        edges: vec![last],
        radius: rb,
    });
    if smooth {
        f.continuity = FilletContinuity::Smooth;
    }
    f.setbacks = vec![corner(p, c, d)];
    f
}

#[test]
fn a_corner_of_two_radii_is_set_back() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let before = fine(&p);
    for (ra, rb, d) in [(4.0, 2.0, 8.0), (2.0, 4.0, 8.0), (3.0, 1.5, 6.0)] {
        let what = format!("corner r {ra} / {rb} setback {d}");
        let mut set = p.clone();
        set.add_blend(two_radii(&p, ra, rb, d, false))
            .unwrap_or_else(|e| panic!("{what}: {e}"));
        healthy(&set, &what);
        // The same sets without the setback: the kernel's own corner.
        let mut plain = p.clone();
        let mut f = two_radii(&p, ra, rb, d, false);
        f.setbacks.clear();
        plain
            .add_blend(f)
            .unwrap_or_else(|e| panic!("{what} plain: {e}"));
        healthy(&plain, &what);
        let (v1, v2) = (fine(&plain), fine(&set));
        eprintln!(
            "{what}: sharp {before:.4}, plain {v1:.4}, set back {v2:.4}, faces {} / {}",
            plain.body.faces().count(),
            set.body.faces().count()
        );
        assert!(v2 < before - 1e-3, "{what}: sharp {before}, set back {v2}");
        assert!(
            (v2 - v1).abs() > 1e-7 * v1,
            "{what}: the setback changed nothing ({v1} vs {v2})"
        );
        assert!((v2 - v1).abs() <= d.powi(3), "{what}: {v1} vs {v2}");
        // Its faces are the feature's rounds and the corner's patches.
        assert!(
            set.body
                .faces()
                .filter(|(_, f)| f.name.as_deref().is_some_and(|n| n.starts_with("Fillet")))
                .count()
                > 3,
            "{what}: no corner patches"
        );
    }
}

#[test]
fn a_corner_of_two_radii_with_smooth_is_refused() {
    let p = PartDocument::with_box("Box1", [80.0, 60.0, 20.0]).unwrap();
    let mut q = p.clone();
    let e = q
        .add_blend(two_radii(&p, 4.0, 2.0, 8.0, true))
        .expect_err("a G2 corner of two radii built");
    assert!(e.to_string().contains("different radii"), "{e}");
    assert_eq!(q.features.len(), p.features.len());
}
