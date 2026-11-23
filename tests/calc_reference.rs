//! Every calculator against its reference cases (spec
//! 6.2-design-calculators §4d; data in `tests/data/calc_reference/`): the
//! worked examples of the free sources, manufacturers' catalogue numbers and,
//! once known, Inventor's results for the same inputs. A deviation beyond a
//! case's tolerance fails and prints the table.

use cadcraft3d::design::reference;

#[test]
fn every_calculator_matches_its_references() {
    let mut failed = Vec::new();
    for k in reference::calculators() {
        let checks = reference::check(k).unwrap_or_else(|e| panic!("{e}"));
        assert!(!checks.is_empty(), "{k}: no case runs");
        println!("{k}\n{}", reference::table(&checks));
        failed.extend(checks.into_iter().filter(|c| !c.pass).map(|c| (k, c)));
    }
    if !failed.is_empty() {
        let rows: Vec<_> = failed.iter().map(|(_, c)| c.clone()).collect();
        panic!(
            "{} outputs off their references:\n{}",
            failed.len(),
            reference::table(&rows)
        );
    }
}

#[test]
fn the_report_says_what_it_was_checked_against() {
    for k in reference::calculators() {
        let s = reference::summary(k).unwrap();
        assert!(s.starts_with("Checked against: "), "{s}");
    }
}
