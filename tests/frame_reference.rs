//! Frame Analysis against reference data (spec 7.1a §5a): every case of
//! `tests/data/frame_reference/` is solved and each output compared with its
//! source's value within the case's tolerance. The table is printed either way.

use cadcraft3d::analysis::reference::{cases, run};

#[test]
fn every_reference_case_is_met() {
    let cases = cases().expect("the reference cases parse");
    assert!(cases.len() >= 15, "{} cases", cases.len());
    let mut failed = Vec::new();
    println!("case | output | expected | ours | diff % | source");
    for c in &cases {
        let checks = match run(c) {
            Ok(x) => x,
            Err(e) => {
                failed.push(format!("{}: {e}", c.id));
                continue;
            }
        };
        for k in checks {
            let line = format!(
                "{} | {} | {:.6e} {} | {:.6e} | {:+.2e} | {}",
                c.id, k.label, k.expected, k.unit, k.ours, k.diff, c.source
            );
            println!("{line}");
            if !k.ok {
                failed.push(line);
            }
        }
    }
    assert!(
        failed.is_empty(),
        "beyond tolerance:
{}",
        failed.join(
            "
"
        )
    );
}
