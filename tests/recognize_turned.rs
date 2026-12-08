//! Recognize Features on a large imported turned part (spec 7.7b, stage 4):
//! a Ø20 × 501 shaft with grooves, 753 faces. Its section is a sketch of
//! hundreds of curves; dimensioning it one constraint at a time (two solves
//! each) took over four minutes, now one rank pass (a few ms). Of the ~20 s
//! left, ~17 s are the kernel's one rotational sweep of the 750-curve
//! section (solidcore `smlib_revolve`), an open kernel item: the budget
//! holds the recognition to that.

use std::time::Instant;

use cadcraft3d::part::PartDocument;
use cadcraft3d::part::body_op::{BodyOp, BodyOpFeature};
use cadcraft3d::part::import::ImportOp;
use cadcraft3d::part::recognize::{BaseKind, Item, find, import_ids, propose, verify};
use cadcraft3d::part::standards::Standards;

/// `ms` within `budget`, or budgets are off (`CADCRAFT3D_NO_BUDGETS=1`).
fn within(ms: f64, budget: f64) -> bool {
    ms < budget || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some()
}

#[test]
fn a_grooved_shaft_of_753_faces_becomes_one_revolve() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/step_corpus/conformance/grooved_shaft.step");
    let text = std::fs::read_to_string(path).unwrap();
    let mut q = PartDocument::default();
    q.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "part.step",
        text.as_str(),
    ))))
    .unwrap();
    assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
    assert_eq!(q.body.faces().count(), 753);

    let t = Instant::now();
    let found = find(&q, Standards::global());
    let find_ms = t.elapsed().as_secs_f64() * 1e3;
    let base = found.base.as_ref().expect("a base");
    assert_eq!(base.kind, BaseKind::Revolve);
    let k = (0..found.items())
        .find(|&i| found.item(i) == Some(Item::Base))
        .unwrap();
    let t = Instant::now();
    let prop = propose(&q, &found, &[k], true).unwrap();
    let propose_ms = t.elapsed().as_secs_f64() * 1e3;
    println!("grooved shaft: find {find_ms:.0} ms, propose {propose_ms:.0} ms");
    assert!(prop.dropped.is_empty(), "{:?}", prop.dropped);
    assert!(import_ids(&prop.part).is_empty());
    verify(&q, &prop.part).unwrap();
    // The section is fully dimensioned, nothing redundant.
    let r = prop.part.sketches[0].sketch.clone().solve().unwrap();
    assert_eq!((r.dof, r.redundant), (0, 0));
    assert!(
        within(find_ms + propose_ms, 40_000.0),
        "recognition took {:.0} ms",
        find_ms + propose_ms
    );
}
