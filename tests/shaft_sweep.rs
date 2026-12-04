//! A sweep over the Shaft Generator's inputs: every design the panel accepts
//! (`ShaftDesign::validate`) must build, the way the generator's OK builds it
//! (`design::shaft::part`, then a regeneration with no feature health).
//! The fast grid runs every day; the big grid is `#[ignore]`d for the night
//! (`cargo test --test shaft_sweep -- --ignored`).

use cadcraft3d::design::shaft::{
    Bore, EdgeFeature, RingGroove, Section, SectionShape, ShaftDesign, part,
};

/// Builds a design as the OK does: `Err` names what went wrong.
fn build(d: &ShaftDesign) -> Result<(), String> {
    let mut p = part(d)?;
    p.regenerate().map_err(|e| e.to_string())?;
    if let Some((id, msg)) = p.feature_health.iter().next() {
        return Err(format!("{id}: {msg}"));
    }
    if p.exact_bodies.0.is_empty() {
        return Err("no exact body".into());
    }
    Ok(())
}

/// Builds every case on a few threads; returns the failures (name, design, error)
/// and how many cases the panel accepted.
fn run(cases: Vec<(String, ShaftDesign)>) -> (Vec<String>, usize) {
    let cases: Vec<_> = cases
        .into_iter()
        .filter(|(_, d)| d.validate().is_ok())
        .collect();
    let n = cases.len();
    let threads = std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(2)
        .clamp(1, 8);
    let chunk = n.div_ceil(threads).max(1);
    let mut failures = Vec::new();
    std::thread::scope(|s| {
        let jobs: Vec<_> = cases
            .chunks(chunk)
            .map(|part| {
                s.spawn(move || {
                    let mut out = Vec::new();
                    for (name, d) in part {
                        let r = std::panic::catch_unwind(|| build(d))
                            .unwrap_or_else(|_| Err("panicked".into()));
                        if let Err(e) = r {
                            out.push(format!(
                                "{name}: {e}\n    {}",
                                serde_json::to_string(d).unwrap_or_default()
                            ));
                        }
                    }
                    out
                })
            })
            .collect();
        for j in jobs {
            match j.join() {
                Ok(v) => failures.extend(v),
                Err(_) => failures.push("a worker panicked".into()),
            }
        }
    });
    (failures, n)
}

fn shape(kind: u8, d: f64) -> SectionShape {
    match kind {
        0 => SectionShape::Cylinder { d },
        1 => SectionShape::Cone { d1: d, d2: d - 6.0 },
        2 => SectionShape::Cone { d1: d - 6.0, d2: d },
        3 => SectionShape::Polygon { sides: 6, d },
        _ => SectionShape::Polygon { sides: 4, d },
    }
}

fn sec(kind: u8, d: f64, length: f64) -> Section {
    Section {
        shape: shape(kind, d),
        ..Section::cylinder(d, length)
    }
}

const FEATURES: [EdgeFeature; 5] = [
    EdgeFeature::None,
    EdgeFeature::Chamfer(1.0),
    EdgeFeature::Fillet(1.0),
    EdgeFeature::Chamfer(2.5),
    EdgeFeature::Fillet(2.5),
];

fn feature_name(f: EdgeFeature) -> String {
    match f {
        EdgeFeature::None => "-".into(),
        EdgeFeature::Chamfer(c) => format!("C{c}"),
        EdgeFeature::Fillet(r) => format!("F{r}"),
    }
}

/// Two sections meeting at one corner: shapes, diameters (down, equal, up)
/// and the corner's features from both sides, the shaft's ends plain.
fn corners(
    kinds: &[u8],
    features: &[EdgeFeature],
    diameters: &[f64],
) -> Vec<(String, ShaftDesign)> {
    let mut out = Vec::new();
    for &ka in kinds {
        for &kb in kinds {
            for &da in diameters {
                for &end in features {
                    for &start in features {
                        let mut a = sec(ka, da, 30.0);
                        let mut b = sec(kb, 40.0, 30.0);
                        a.end = end;
                        b.start = start;
                        out.push((
                            format!(
                                "corner {ka}/{kb} d{da}->40 {}|{}",
                                feature_name(end),
                                feature_name(start)
                            ),
                            ShaftDesign {
                                sections: vec![a, b],
                                ..ShaftDesign::default()
                            },
                        ));
                    }
                }
            }
        }
    }
    out
}

/// One section with features at both of the shaft's ends.
fn ends(kinds: &[u8], features: &[EdgeFeature]) -> Vec<(String, ShaftDesign)> {
    let mut out = Vec::new();
    for &k in kinds {
        for &s in features {
            for &e in features {
                for count in [1usize, 2] {
                    let mut secs: Vec<Section> = (0..count).map(|_| sec(k, 40.0, 30.0)).collect();
                    secs[0].start = s;
                    if let Some(last) = secs.last_mut() {
                        last.end = e;
                    }
                    out.push((
                        format!("ends {k} x{count} {}..{}", feature_name(s), feature_name(e)),
                        ShaftDesign {
                            sections: secs,
                            ..ShaftDesign::default()
                        },
                    ));
                }
            }
        }
    }
    out
}

/// Grooves at a section's start, middle and end, beside every corner feature.
fn grooves(features: &[EdgeFeature]) -> Vec<(String, ShaftDesign)> {
    let mut out = Vec::new();
    for at in [0.0, 3.0, 13.0, 27.0, 28.5] {
        for relief in [false, true] {
            for &fa in features {
                for &fb in features {
                    for neighbour in [30.0, 40.0, 50.0] {
                        let a = Section {
                            end: fa,
                            ..sec(0, neighbour, 20.0)
                        };
                        let mut b = Section {
                            start: fb,
                            end: fb,
                            ..sec(0, 40.0, 30.0)
                        };
                        b.grooves.push(RingGroove {
                            at,
                            width: 1.5,
                            depth: 1.0,
                            relief,
                        });
                        let c = sec(0, neighbour, 20.0);
                        out.push((
                            format!(
                                "groove at {at} relief {relief} {}|{} d{neighbour}",
                                feature_name(fa),
                                feature_name(fb)
                            ),
                            ShaftDesign {
                                sections: vec![a, b, c],
                                ..ShaftDesign::default()
                            },
                        ));
                    }
                }
            }
        }
    }
    out
}

/// Keyways, threads and bores on the starting shaft and on plain ones.
fn cuts() -> Vec<(String, ShaftDesign)> {
    let mut out = Vec::new();
    for keyway in [None, Some(20.0), Some(40.0)] {
        for thread in [false, true] {
            for bores in 0..4u8 {
                for chamfered in [false, true] {
                    let mut d = ShaftDesign::starter();
                    if !chamfered {
                        d.sections[0].start = EdgeFeature::None;
                        if let Some(l) = d.sections.last_mut() {
                            l.end = EdgeFeature::None;
                        }
                    }
                    d.sections[1].keyway = keyway;
                    d.sections[3].keyway = keyway;
                    d.sections[0].thread = thread;
                    if bores & 1 != 0 {
                        d.bore_left = Some(Bore {
                            d: 10.0,
                            depth: 25.0,
                        });
                    }
                    if bores & 2 != 0 {
                        d.bore_right = Some(Bore {
                            d: 12.0,
                            depth: 30.0,
                        });
                    }
                    out.push((
                        format!("cuts key {keyway:?} thread {thread} bores {bores} chamfered {chamfered}"),
                        d,
                    ));
                }
            }
        }
    }
    out
}

/// The panel's starting shaft and its sections split.
fn starters() -> Vec<(String, ShaftDesign)> {
    let mut out = vec![("starter".to_owned(), ShaftDesign::starter())];
    for k in 0..4 {
        let mut d = ShaftDesign::starter();
        if d.split(k).is_ok() {
            out.push((format!("starter split {k}"), d));
        }
    }
    out
}

/// A small deterministic generator (no dependency): designs drawn at random,
/// the same every run.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
    fn pick(&mut self, values: &[f64]) -> f64 {
        values[self.below(values.len() as u64) as usize]
    }
}

fn random_feature(g: &mut Lcg) -> EdgeFeature {
    let size = g.pick(&[0.5, 1.0, 1.5, 2.0, 3.0]);
    match g.below(3) {
        0 => EdgeFeature::None,
        1 => EdgeFeature::Chamfer(size),
        _ => EdgeFeature::Fillet(size),
    }
}

/// `n` random designs: 1–5 sections of any shape, features at every end,
/// grooves, keyways, threads and bores.
fn random_designs(n: usize, seed: u64) -> Vec<(String, ShaftDesign)> {
    let mut g = Lcg(seed);
    let diameters = [12.0, 16.0, 20.0, 24.0, 30.0, 36.0, 40.0, 45.0, 50.0, 60.0];
    let lengths = [8.0, 12.0, 20.0, 30.0, 45.0, 60.0];
    (0..n)
        .map(|i| {
            let count = 1 + g.below(5) as usize;
            let mut sections = Vec::new();
            for _ in 0..count {
                let d = g.pick(&diameters);
                let length = g.pick(&lengths);
                let shape = match g.below(6) {
                    0 => SectionShape::Cone {
                        d1: d,
                        d2: g.pick(&diameters),
                    },
                    1 => SectionShape::Polygon {
                        sides: 3 + g.below(6) as u32,
                        d,
                    },
                    _ => SectionShape::Cylinder { d },
                };
                let mut s = Section {
                    shape,
                    ..Section::cylinder(d, length)
                };
                s.start = random_feature(&mut g);
                s.end = random_feature(&mut g);
                if matches!(shape, SectionShape::Cylinder { .. }) {
                    if g.below(3) == 0 {
                        let width = g.pick(&[1.1, 1.6, 2.2, 3.0]);
                        let at = (length - width) * g.below(5) as f64 / 4.0;
                        s.grooves.push(RingGroove {
                            at,
                            width,
                            depth: g.pick(&[0.5, 1.0, 1.5]),
                            relief: g.below(2) == 0,
                        });
                    }
                    if g.below(4) == 0 {
                        s.keyway = Some(length * g.pick(&[0.5, 0.8, 1.0]));
                    }
                    s.thread = g.below(8) == 0;
                }
                sections.push(s);
            }
            let mut d = ShaftDesign {
                sections,
                ..ShaftDesign::default()
            };
            if g.below(4) == 0 {
                d.bore_left = Some(Bore {
                    d: g.pick(&[4.0, 6.0, 8.0, 10.0]),
                    depth: g.pick(&[5.0, 10.0, 20.0]),
                });
            }
            if g.below(4) == 0 {
                d.bore_right = Some(Bore {
                    d: g.pick(&[4.0, 6.0, 8.0, 10.0]),
                    depth: g.pick(&[5.0, 10.0, 20.0]),
                });
            }
            (format!("random {seed}:{i}"), d)
        })
        .collect()
}

fn report(what: &str, (failures, n): (Vec<String>, usize)) {
    assert!(n > 0, "{what}: no case passed validation");
    assert!(
        failures.is_empty(),
        "{what}: {} of {n} designs failed:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn every_accepted_design_builds() {
    let mut cases = starters();
    cases.extend(corners(&[0, 1, 3], &FEATURES[..3], &[30.0, 40.0, 50.0]));
    cases.extend(ends(&[0, 1, 3], &FEATURES[..3]));
    cases.extend(grooves(&FEATURES[..2]));
    cases.extend(cuts().into_iter().step_by(5));
    cases.extend(random_designs(150, 1));
    report("fast grid", run(cases));
}

#[test]
#[ignore = "the night's grid: several minutes"]
fn every_accepted_design_builds_big_grid() {
    let mut cases = corners(&[0, 1, 2, 3, 4], &FEATURES, &[20.0, 30.0, 40.0, 50.0, 60.0]);
    cases.extend(ends(&[0, 1, 2, 3, 4], &FEATURES));
    cases.extend(grooves(&FEATURES));
    cases.extend(cuts());
    cases.extend(random_designs(3000, 2));
    report("big grid", run(cases));
}

/// Builds the designs of a file, one JSON design per line, and prints each
/// result: `SHAFT_DESIGNS=file cargo test --test shaft_sweep probe -- --ignored --nocapture`.
#[test]
#[ignore = "a tool for looking into a failure"]
fn probe() {
    let Some(path) = std::env::var_os("SHAFT_DESIGNS") else {
        return;
    };
    let text = std::fs::read_to_string(path).unwrap_or_default();
    for line in text.lines().filter(|l| l.trim_start().starts_with('{')) {
        let d: ShaftDesign = match serde_json::from_str(line.trim()) {
            Ok(d) => d,
            Err(e) => {
                println!("bad line: {e}");
                continue;
            }
        };
        let r = d.validate().and_then(|_| build(&d));
        println!("{} -> {r:?}", line.trim());
        if std::env::var_os("SHAFT_MERIDIAN").is_some()
            && let Ok(op) = d.axial_op()
        {
            println!("{}", serde_json::to_string(&op).unwrap_or_default());
        }
    }
}
