//! The holes, bores and grooves the Design tab's components make, against
//! the standards' values (audit 2026-12-11; spec `6.2-bolted-connection.md`
//! "Seat and hole sizes follow the standard", `6.2-design-calculators.md`).
//!
//! The expected numbers are typed here independently of the program's
//! tables, from the freely published values of each standard:
//! * clearance holes ISO 273 fine / medium / coarse (the program calls them
//!   Close / Normal / Loose);
//! * tap drills: D − P for ISO metric coarse threads (the drill for about
//!   75 % engagement; workshop tables round it to the drill series, M8 6.8,
//!   M12 10.2), minor diameter D1 = D − 1.082532 P (ISO 68-1 profile);
//! * countersinks: ISO 10642 head diameter dk (theoretical maximum) and
//!   DIN 7991 dk at 90°;
//! * counterbores for ISO 4762 socket head cap screws: no free table of the
//!   counterbore itself was found, so the program's table is checked against
//!   what can be derived from free data — the head (ISO 4762 dk, k as typed in
//!   the library's `iso_4762.csv`) must fit in it with at least the ISO 273
//!   medium clearance all round, and the head must sink below the face;
//! * parallel keys DIN 6885-1 form A: b × h, t1, t2 by shaft diameter.
//!
//! Then the holes are cut (the Hole features Bolted Connection writes, a
//! generated shaft's keyway, a gear's hub groove) and their geometry is
//! measured on the body.

use cadcraft3d::assembly::bolted::{self, Drill, HoleSeat};
use cadcraft3d::assembly::relation::{self, Geom, GeomRef};
use cadcraft3d::design::gear::GearPair;
use cadcraft3d::design::{gear_model, key, shaft};
use cadcraft3d::document::{DocRef, DocumentId};
use cadcraft3d::kernel::{Point3, Real};
use cadcraft3d::part::PartDocument;
use cadcraft3d::part::hole::{FastenerFit, SeatType};
use cadcraft3d::part::standards::{ISO_METRIC, Standards};

/// ISO 273: size, fine, medium, coarse (mm).
const ISO_273: &[(&str, Real, Real, Real)] = &[
    ("M1.6", 1.7, 1.8, 2.0),
    ("M2", 2.2, 2.4, 2.6),
    ("M2.5", 2.7, 2.9, 3.1),
    ("M3", 3.2, 3.4, 3.6),
    ("M4", 4.3, 4.5, 4.8),
    ("M5", 5.3, 5.5, 5.8),
    ("M6", 6.4, 6.6, 7.0),
    ("M8", 8.4, 9.0, 10.0),
    ("M10", 10.5, 11.0, 12.0),
    ("M12", 13.0, 13.5, 14.5),
    ("M14", 15.0, 15.5, 16.5),
    ("M16", 17.0, 17.5, 18.5),
    ("M20", 21.0, 22.0, 24.0),
    ("M24", 25.0, 26.0, 28.0),
    ("M30", 31.0, 33.0, 35.0),
    ("M36", 37.0, 39.0, 42.0),
];

/// ISO metric coarse: size, D, P, tap drill.
const COARSE: &[(&str, Real, Real, Real)] = &[
    ("M3", 3.0, 0.5, 2.5),
    ("M4", 4.0, 0.7, 3.3),
    ("M5", 5.0, 0.8, 4.2),
    ("M6", 6.0, 1.0, 5.0),
    ("M8", 8.0, 1.25, 6.8),
    ("M10", 10.0, 1.5, 8.5),
    ("M12", 12.0, 1.75, 10.2),
    ("M16", 16.0, 2.0, 14.0),
    ("M20", 20.0, 2.5, 17.5),
    ("M24", 24.0, 3.0, 21.0),
];

/// ISO 10642: size, dk theoretical max.
const ISO_10642: &[(&str, Real)] = &[
    ("M3", 6.72),
    ("M4", 8.96),
    ("M5", 11.2),
    ("M6", 13.44),
    ("M8", 17.92),
    ("M10", 22.4),
    ("M12", 26.88),
    ("M16", 33.6),
    ("M20", 40.32),
];

/// DIN 7991: size, dk.
const DIN_7991: &[(&str, Real)] = &[
    ("M3", 6.0),
    ("M4", 8.0),
    ("M5", 10.0),
    ("M6", 12.0),
    ("M8", 16.0),
    ("M10", 20.0),
    ("M12", 24.0),
    ("M16", 30.0),
    ("M20", 36.0),
];

/// DIN 6885-1 form A: over, up to, b, h, t1, t2.
const DIN_6885: &[(Real, Real, Real, Real, Real, Real)] = &[
    (6.0, 8.0, 2.0, 2.0, 1.2, 1.0),
    (8.0, 10.0, 3.0, 3.0, 1.8, 1.4),
    (10.0, 12.0, 4.0, 4.0, 2.5, 1.8),
    (12.0, 17.0, 5.0, 5.0, 3.0, 2.3),
    (17.0, 22.0, 6.0, 6.0, 3.5, 2.8),
    (22.0, 30.0, 8.0, 7.0, 4.0, 3.3),
    (30.0, 38.0, 10.0, 8.0, 5.0, 3.3),
    (38.0, 44.0, 12.0, 8.0, 5.0, 3.3),
    (44.0, 50.0, 14.0, 9.0, 5.5, 3.8),
    (50.0, 58.0, 16.0, 10.0, 6.0, 4.3),
    (58.0, 65.0, 18.0, 11.0, 7.0, 4.4),
    (65.0, 75.0, 20.0, 12.0, 7.5, 4.9),
    (75.0, 85.0, 22.0, 14.0, 9.0, 5.4),
    (85.0, 95.0, 25.0, 14.0, 9.0, 5.4),
    (95.0, 110.0, 28.0, 16.0, 10.0, 6.4),
    (110.0, 130.0, 32.0, 18.0, 11.0, 7.4),
];

fn close(a: Real, b: Real) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn clearance_holes_are_iso_273() {
    let st = Standards::global();
    for &(size, fine, medium, coarse) in ISO_273 {
        for (fit, want) in [
            (FastenerFit::Close, fine),
            (FastenerFit::Normal, medium),
            (FastenerFit::Loose, coarse),
        ] {
            let h = bolted::hole_sizes(st, ISO_METRIC, size, fit)
                .unwrap_or_else(|| panic!("no holes for {size}"));
            assert!(
                close(h.clearance, want),
                "{size} {fit:?}: {} vs {want}",
                h.clearance
            );
        }
    }
}

#[test]
fn tap_drills_and_minor_diameters_are_iso() {
    let st = Standards::global();
    for &(size, d, p, drill) in COARSE {
        let h = bolted::hole_sizes(st, ISO_METRIC, size, FastenerFit::Normal).expect(size);
        assert!(close(h.major, d) && close(h.pitch, p), "{size}");
        // The table holds the workshop drill: D − P taken to the drill sold
        // in 0.1 mm steps (M8 6.8, M12 10.2), within 0.05 of D − P.
        assert!(
            close(h.tap_drill, drill),
            "{size}: {} vs drill {drill}",
            h.tap_drill
        );
        assert!(
            (h.tap_drill - (d - p)).abs() < 0.051,
            "{size}: {} vs D − P",
            h.tap_drill
        );
        let s = bolted::tapped_spec(st, ISO_METRIC, size, 12.0).expect(size);
        let t = s.thread.as_ref().expect("thread");
        let minor = d - 1.082_532 * p;
        assert!(
            (t.minor - minor).abs() < 0.002,
            "{size}: D1 {} vs {minor}",
            t.minor
        );
        // Inventor's default Tapped Hole Diameter: the bore at the minor.
        assert!(close(s.diameter, t.minor), "{size}");
    }
}

#[test]
fn countersinks_are_the_heads_of_the_standards() {
    let st = Standards::global();
    for (family, table) in [("ISO 10642", ISO_10642), ("DIN 7991", DIN_7991)] {
        for &(size, dk) in table {
            let h = bolted::hole_sizes(st, ISO_METRIC, size, FastenerFit::Normal).expect(size);
            let s = bolted::countersunk_spec(st, family, size, h.clearance, 0.0);
            assert_eq!(s.seat, SeatType::Countersink);
            assert!(
                close(s.csink_diameter, dk),
                "{family} {size}: {}",
                s.csink_diameter
            );
            assert!(close(s.csink_angle.to_degrees(), 90.0), "{family} {size}");
            assert!(
                close(s.diameter, h.clearance),
                "{family} {size}: own clearance"
            );
        }
    }
}

/// ISO 4762 heads from the library's table (`data/components/families`).
fn iso_4762_heads() -> Vec<(String, Real, Real, Real)> {
    let text = include_str!("../data/components/families/iso_4762.csv");
    let mut lines = text.lines().filter(|l| !l.starts_with('#'));
    let head: Vec<&str> = lines.next().expect("header").split(',').collect();
    let col = |n: &str| head.iter().position(|h| *h == n).expect(n);
    let (size, d, dk, k) = (col("size"), col("d"), col("dk"), col("k"));
    lines
        .filter(|l| !l.trim().is_empty())
        .map(|l| {
            let c: Vec<&str> = l.split(',').collect();
            let n = |i: usize| c[i].trim().parse::<Real>().expect("number");
            (c[size].to_owned(), n(d), n(dk), n(k))
        })
        .collect()
}

#[test]
fn counterbores_hold_the_iso_4762_heads() {
    let st = Standards::global();
    let mut checked = 0;
    for (size, d, dk, k) in iso_4762_heads() {
        let Some(h) = bolted::hole_sizes(st, ISO_METRIC, &size, FastenerFit::Normal) else {
            continue;
        };
        let Some(s) = bolted::counterbore_spec(st, "ISO 4762", &size, h.clearance) else {
            continue;
        };
        checked += 1;
        assert_eq!(s.seat, SeatType::Counterbore);
        assert!(close(s.diameter, h.clearance), "{size}: own clearance hole");
        // The head with at least the medium clearance's play all round.
        let play = h.clearance - d;
        assert!(
            s.seat_diameter >= dk + play - 1e-9,
            "{size}: Ø{} for a Ø{dk} head (play {play})",
            s.seat_diameter
        );
        // Not wider than the coarse series' play would need, twice over.
        let coarse = bolted::hole_sizes(st, ISO_METRIC, &size, FastenerFit::Loose).expect("loose");
        assert!(
            s.seat_diameter <= dk + 2.0 * (coarse.clearance - d) + 1e-9,
            "{size}: Ø{} is wide for a Ø{dk} head",
            s.seat_diameter
        );
        // The head (k = d) sinks below the face, by at most a millimetre.
        assert!(
            s.seat_depth >= k && s.seat_depth <= k + 1.0,
            "{size}: depth {} for a head {k} high",
            s.seat_depth
        );
        assert!(close(bolted::seat_sink(&s), s.seat_depth));
    }
    assert!(checked >= 10, "{checked} sizes checked");
    // A hex bolt has no counterbore row.
    assert!(bolted::counterbore_spec(st, "ISO 4017", "M8", 9.0).is_none());
    assert_eq!(HoleSeat::default(), HoleSeat::Auto);
}

#[test]
fn key_sizes_are_din_6885() {
    for &(over, to, b, h, t1, t2) in DIN_6885 {
        for d in [over + 0.01, (over + to) / 2.0, to] {
            let k = key::size_for(d).expect("a key");
            assert!(
                close(k.b, b) && close(k.h, h) && close(k.t1, t1) && close(k.t2, t2),
                "Ø{d}: {k:?}"
            );
        }
    }
    assert!(key::size_for(5.0).is_err());
}

// ---- the holes as cut --------------------------------------------------------

/// Every round face's radius and every planar face's height along Z of a
/// part (holes along Z).
fn faces(p: &PartDocument) -> (Vec<Real>, Vec<(Real, Real)>) {
    let mut radii = Vec::new();
    let mut planes = Vec::new();
    for (_, f) in p.body.faces() {
        let Some(name) = f.name.clone() else { continue };
        let g = GeomRef::Face {
            occurrence: 1,
            sub: Vec::new(),
            name,
            hint: [0.0; 3],
        };
        match relation::resolve_in(p, &g) {
            Ok(Geom::Cylinder { r, .. }) => radii.push(r),
            Ok(Geom::Plane { p, n }) => planes.push((p.z, n.z)),
            _ => {}
        }
    }
    (radii, planes)
}

fn volume(p: &PartDocument) -> Real {
    p.exact_bodies
        .0
        .iter()
        .filter_map(|s| s.volume_at(1e-4))
        .sum()
}

fn has(v: &[Real], x: Real) -> bool {
    v.iter().any(|r| (r - x).abs() < 1e-6)
}

fn plate() -> PartDocument {
    let mut p = PartDocument::with_box("Box1", [60.0, 40.0, 20.0]).expect("box");
    p.regenerate().expect("regenerate");
    p
}

fn drill_one(spec: cadcraft3d::part::hole::HoleSpec) -> PartDocument {
    let mut p = plate();
    bolted::drill(
        &mut p,
        &Drill {
            component: DocRef::local(DocumentId::new_random()),
            face: "Box1:Top".into(),
            centers: vec![Point3::new(30.0, 20.0, 20.0)],
            spec,
        },
    )
    .expect("drill");
    assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
    p
}

/// What Bolted Connection writes into the plates, measured on the body: an
/// M8 clearance hole Ø9 (Normal), a counterbore Ø15 x 8.6 over Ø9, a
/// DIN 7991 countersink Ø16 x 90°, a tapped M8 hole at its minor diameter
/// with a cosmetic M8 thread over its depth.
#[test]
fn bolted_holes_as_cut() {
    let st = Standards::global();
    let h = bolted::hole_sizes(st, ISO_METRIC, "M8", FastenerFit::Normal).expect("M8");
    let p = drill_one(bolted::clearance_spec(h.clearance));
    assert!(has(&faces(&p).0, 4.5), "{:?}", faces(&p).0);

    let cb = bolted::counterbore_spec(st, "ISO 4762", "M8", h.clearance).expect("cbore");
    let p = drill_one(cb);
    let (radii, planes) = faces(&p);
    assert!(has(&radii, 4.5) && has(&radii, 7.5), "{radii:?}");
    assert!(
        planes
            .iter()
            .any(|(z, n)| (z - (20.0 - 8.6)).abs() < 1e-6 && *n > 0.9),
        "no counterbore floor 8.6 deep: {planes:?}"
    );

    let cs = bolted::countersunk_spec(st, "DIN 7991", "M8", h.clearance, 0.0);
    let p = drill_one(cs.clone());
    assert!(has(&faces(&p).0, 4.5), "{:?}", faces(&p).0);
    let v0 = volume(&plate());
    let cone = std::f64::consts::PI / 3.0
        * bolted::countersink_depth(&cs)
        * (8.0f64.powi(2) + 8.0 * 4.5 + 4.5f64.powi(2));
    let cyl = std::f64::consts::PI * 4.5f64.powi(2) * (20.0 - bolted::countersink_depth(&cs));
    let got = v0 - volume(&p);
    assert!(
        (got - (cone + cyl)).abs() / (cone + cyl) < 0.01,
        "countersunk hole took {got}, {} expected",
        cone + cyl
    );

    let t = bolted::tapped_spec(st, ISO_METRIC, "M8", 12.0).expect("tapped");
    let minor = t.diameter;
    let p = drill_one(t);
    assert!(has(&faces(&p).0, minor / 2.0), "{:?}", faces(&p).0);
    let c = p.cosmetic_threads.first().expect("a cosmetic thread");
    assert!(
        (c.radius - 4.0).abs() < 1e-9 && (c.pitch - 1.25).abs() < 1e-9 && c.internal,
        "{c:?}"
    );
    assert!((c.length - 12.0).abs() < 1e-6, "thread length {}", c.length);
}

/// A generated shaft's DIN 6885 keyway, measured: its floor t1 below the
/// cylinder's top line, its walls b apart — for Ø20, Ø23.5 (a diameter of
/// no table but the key's range) and Ø40.
#[test]
fn shaft_keyways_as_cut() {
    for d in [20.0, 23.5, 40.0] {
        let row = DIN_6885
            .iter()
            .find(|r| d > r.0 && d <= r.1)
            .expect("a row");
        let (b, t1) = (row.2, row.4);
        let design = shaft::ShaftDesign {
            sections: vec![shaft::Section {
                keyway: Some(30.0),
                ..shaft::Section::cylinder(d, 60.0)
            }],
            ..shaft::ShaftDesign::default()
        };
        let mut p = shaft::part(&design).expect("shaft");
        p.regenerate().expect("regenerate");
        let mut floor = false;
        let mut walls = Vec::new();
        for (_, f) in p.body.faces() {
            let Some(name) = f.name.clone() else { continue };
            let g = GeomRef::Face {
                occurrence: 1,
                sub: Vec::new(),
                name,
                hint: [0.0; 3],
            };
            if let Ok(Geom::Plane { p: q, n }) = relation::resolve_in(&p, &g) {
                if n.x.abs() > 0.999 && (q.x.abs() - (d / 2.0 - t1)).abs() < 1e-6 {
                    floor = true;
                }
                if n.y.abs() > 0.999 {
                    walls.push(q.y);
                }
            }
        }
        assert!(floor, "Ø{d}: no keyway floor at {}", d / 2.0 - t1);
        assert!(
            walls.iter().any(|y| (y - b / 2.0).abs() < 1e-6)
                && walls.iter().any(|y| (y + b / 2.0).abs() < 1e-6),
            "Ø{d}: walls {walls:?}, b = {b}"
        );
        let v = shaft::keyway_volume(d, b, t1, 30.0);
        let whole = std::f64::consts::PI / 4.0 * d * d * 60.0;
        let got = whole - volume(&p);
        assert!(
            (got - v).abs() / v < 0.02,
            "Ø{d}: keyway took {got}, {v} expected"
        );
    }
}

/// A gear's hub groove for the key of its bore, measured: its floor t2
/// beyond the bore's surface, its walls b apart; the bore is the nominal
/// shaft diameter.
#[test]
fn hub_grooves_as_cut() {
    let pair = GearPair {
        module: 2.0,
        teeth: [40, 30],
        face: [12.0, 12.0],
        ..GearPair::default()
    };
    let g = pair.geometry().expect("geometry");
    for d in [20.0, 23.5, 40.0] {
        let row = DIN_6885
            .iter()
            .find(|r| d > r.0 && d <= r.1)
            .expect("a row");
        let (b, t2) = (row.2, row.5);
        let mut p = gear_model::gear_part_keyed(&pair, &g, 0, d, Some((b, t2))).expect("gear");
        p.regenerate().expect("regenerate");
        let (radii, _) = faces(&p);
        assert!(has(&radii, d / 2.0), "Ø{d}: bore {radii:?}");
        let mut floor = false;
        let mut walls = Vec::new();
        for (_, f) in p.body.faces() {
            let Some(name) = f.name.clone() else { continue };
            let gr = GeomRef::Face {
                occurrence: 1,
                sub: Vec::new(),
                name,
                hint: [0.0; 3],
            };
            if let Ok(Geom::Plane { p: q, n }) = relation::resolve_in(&p, &gr) {
                if n.x.abs() > 0.999 && (q.x - (d / 2.0 + t2)).abs() < 1e-6 {
                    floor = true;
                }
                if n.y.abs() > 0.999 && q.x.abs() < d {
                    walls.push(q.y);
                }
            }
        }
        assert!(floor, "Ø{d}: no groove floor at {}", d / 2.0 + t2);
        assert!(
            walls.iter().any(|y| (y - b / 2.0).abs() < 1e-6)
                && walls.iter().any(|y| (y + b / 2.0).abs() < 1e-6),
            "Ø{d}: walls {walls:?}, b = {b}"
        );
    }
}

/// The key part itself is b × h.
#[test]
fn keys_are_b_by_h() {
    for d in [20.0, 23.5, 40.0] {
        let k = key::size_for(d).expect("key");
        let mut p = gear_model::key_part(&k, 32.0, key::Ends::Square).expect("key part");
        p.regenerate().expect("regenerate");
        let want = k.b * k.h * 32.0;
        let got = volume(&p);
        assert!((got - want).abs() / want < 1e-3, "Ø{d}: {got} vs {want}");
    }
}

/// ISO 286 limits of the pin holes' fits, typed from the published tables
/// (the fundamental deviations and IT grades): (fit, size, upper, lower).
const PIN_FITS: &[(&str, Real, Real, Real)] = &[
    ("H7", 8.0, 0.015, 0.0),
    ("H7", 20.0, 0.021, 0.0),
    ("H8", 10.0, 0.022, 0.0),
    ("H11", 12.0, 0.110, 0.0),
    ("H11", 16.0, 0.110, 0.0),
    ("D9", 10.0, 0.076, 0.040),
    ("D11", 12.0, 0.160, 0.050),
    ("H12", 6.0, 0.120, 0.0),
];

/// The holes a pin cuts (`pin_holes::drill`, spec 6.2-design-calculators
/// §3.10): through a plate at the pin's nominal diameter, square to the
/// face; on a hidden work plane when the pin enters off the face's normal;
/// the fit's note carries the ISO 286 limits.
#[test]
fn pin_holes_as_cut() {
    use cadcraft3d::assembly::pin_holes::{Cut, Depth, drill};
    use cadcraft3d::kernel::Vector3;
    for &(code, d, up, lo) in PIN_FITS {
        let note = cadcraft3d::design::fit_note::note(d, code).expect("a note");
        let dev = |v: Real| {
            if v == 0.0 {
                "0".to_owned()
            } else {
                format!("{v:+.3}")
            }
        };
        let want = format!("Ø{} {code} ({} / {})", d, dev(up), dev(lo));
        assert_eq!(note, want);
    }
    for d in [6.0, 8.0, 12.0] {
        let mut p = plate();
        let v0 = volume(&p);
        let cut = Cut {
            component: DocRef::local(DocumentId::new_random()),
            path: vec![1],
            origin: Point3::new(30.0, 20.0, 20.0),
            dir: -Vector3::z(),
            depth: Depth::ThroughAll,
            entry: None,
        };
        let h = drill(&mut p, &cut, d, Some("Box1:Top")).expect("drill");
        assert!(h.plane.is_none(), "on the face");
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        let (radii, _) = faces(&p);
        assert!(has(&radii, d / 2.0), "Ø{d}: {radii:?}");
        let want = std::f64::consts::PI * d * d / 4.0 * 20.0;
        assert!(((v0 - volume(&p)) - want).abs() < 2e-3 * want);
        // Blind with a drilled point, from a work plane (the pin leans).
        let mut q = plate();
        let lean = Vector3::new(0.3, 0.0, -1.0).normalize();
        let cut = Cut {
            dir: lean,
            depth: Depth::Blind {
                depth: 12.0,
                point: true,
            },
            ..cut
        };
        let h = drill(&mut q, &cut, d, Some("Box1:Top")).expect("drill");
        assert!(h.plane.is_some(), "a leaning pin goes on a work plane");
        assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
        let (radii, _) = faces(&q);
        assert!(has(&radii, d / 2.0), "Ø{d} leaning: {radii:?}");
    }
}
