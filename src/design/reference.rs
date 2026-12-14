//! Reference cases of the calculators (spec 6.2-design-calculators §4d): the
//! worked examples of the free sources (NASA RP-1123, RP-1152, RP-1105,
//! Kimball and Barr), single numbers of manufacturers' catalogues and
//! Inventor's results for the same inputs, as data in
//! `tests/data/calc_reference/<calculator>.json`. Each case names its exact
//! source, its inputs, and per output the expected value, unit and tolerance
//! with the reason for it. [`check`] runs every case through our own
//! functions; `tests/calc_reference.rs` fails on a deviation and prints the
//! table, and the saved-calculation report shows "Checked against: …".
//!
//! A case whose expected values are not known yet (an Inventor case the owner
//! has still to run) is `pending` and not run.

use std::collections::BTreeMap;

use serde::Deserialize;

use super::explain::{BEARING, GEARS, KEY, SHAFT, SPRING};
use super::explain_calcs::{BUTT, CONE, FITS, PRESS, SCREW};
use super::explain_mech::{ANY_BRAKE, SPLIT_HUB, TOLERANCE};

/// One calculator's reference file.
#[derive(Clone, Debug, Deserialize)]
pub struct File {
    /// The generator's command id.
    pub calculator: String,
    /// The cases.
    pub cases: Vec<Case>,
}

/// One reference case.
#[derive(Clone, Debug, Deserialize)]
pub struct Case {
    /// Short id.
    pub id: String,
    /// Exact source: document, example / table / figure, page.
    pub source: String,
    /// Which of the calculator's functions it runs.
    pub calc: String,
    /// Inputs by name (mm, N, N·mm, MPa, degrees, rpm).
    #[serde(default)]
    pub inputs: BTreeMap<String, f64>,
    /// What it should give.
    #[serde(default)]
    pub expected: Vec<Expect>,
    /// Expected values still to come (not run).
    #[serde(default)]
    pub pending: bool,
}

/// One expected output.
#[derive(Clone, Debug, Deserialize)]
pub struct Expect {
    /// The output's name.
    pub output: String,
    /// The value.
    pub value: f64,
    /// Its unit.
    #[serde(default)]
    pub unit: String,
    /// Relative tolerance (0.01 = 1 %).
    pub tolerance: f64,
    /// Why this tolerance (the source's rounding, a figure read by eye, a
    /// different method).
    #[serde(default)]
    pub why: String,
}

/// One compared output.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// The case.
    pub case: String,
    /// Its source.
    pub source: String,
    /// The output.
    pub output: String,
    /// Expected.
    pub expected: f64,
    /// Ours (NaN: the calculation failed).
    pub ours: f64,
    /// Unit.
    pub unit: String,
    /// Deviation, per cent of the expected value.
    pub diff_pct: f64,
    /// The allowed deviation, per cent.
    pub allowed_pct: f64,
    /// Within the tolerance.
    pub pass: bool,
}

const FILES: &[(&str, &str)] = &[
    (
        SHAFT,
        include_str!("../../tests/data/calc_reference/shaft.json"),
    ),
    (
        GEARS,
        include_str!("../../tests/data/calc_reference/spur_gears.json"),
    ),
    (
        KEY,
        include_str!("../../tests/data/calc_reference/key.json"),
    ),
    (
        BEARING,
        include_str!("../../tests/data/calc_reference/bearing.json"),
    ),
    (
        SPRING,
        include_str!("../../tests/data/calc_reference/spring.json"),
    ),
    (
        super::record::BOLTED,
        include_str!("../../tests/data/calc_reference/bolted.json"),
    ),
    (
        BUTT,
        include_str!("../../tests/data/calc_reference/welds.json"),
    ),
    (
        PRESS,
        include_str!("../../tests/data/calc_reference/press_fit.json"),
    ),
    (
        CONE,
        include_str!("../../tests/data/calc_reference/cone_joint.json"),
    ),
    (
        SCREW,
        include_str!("../../tests/data/calc_reference/power_screw.json"),
    ),
    (
        FITS,
        include_str!("../../tests/data/calc_reference/limits_fits.json"),
    ),
    (
        TOLERANCE,
        include_str!("../../tests/data/calc_reference/tolerance.json"),
    ),
    (
        SPLIT_HUB,
        include_str!("../../tests/data/calc_reference/separated_hub.json"),
    ),
    (
        ANY_BRAKE,
        include_str!("../../tests/data/calc_reference/brakes.json"),
    ),
];

/// The reference file of `calculator` (None: it has none).
pub fn file(calculator: &str) -> Option<Result<File, String>> {
    let (_, text) = FILES.iter().find(|(k, _)| *k == calculator)?;
    Some(serde_json::from_str(text).map_err(|e| format!("{calculator}: {e}")))
}

/// Every calculator with a reference file.
pub fn calculators() -> impl Iterator<Item = &'static str> {
    FILES.iter().map(|(k, _)| *k)
}

/// Runs every case of `calculator` that is not pending.
pub fn check(calculator: &str) -> Result<Vec<Check>, String> {
    let f = file(calculator).ok_or_else(|| format!("{calculator}: no reference file"))??;
    if f.calculator != calculator {
        return Err(format!("{calculator}: the file names {}", f.calculator));
    }
    let mut out = Vec::new();
    for c in f.cases.iter().filter(|c| !c.pending) {
        let got = evaluate(calculator, c);
        for e in &c.expected {
            let ours = match &got {
                Ok(v) => v.get(&e.output).copied().unwrap_or(f64::NAN),
                Err(_) => f64::NAN,
            };
            let diff = if e.value == 0.0 {
                (ours - e.value).abs() * 100.0
            } else {
                (ours - e.value) / e.value.abs() * 100.0
            };
            out.push(Check {
                case: c.id.clone(),
                source: c.source.clone(),
                output: e.output.clone(),
                expected: e.value,
                ours,
                unit: e.unit.clone(),
                diff_pct: diff,
                allowed_pct: e.tolerance * 100.0,
                pass: ours.is_finite() && diff.abs() <= e.tolerance * 100.0 + 1e-9,
            });
        }
    }
    Ok(out)
}

/// "Checked against: …" of a calculator for the report: the cases that pass
/// (all their outputs), out of those that are run, and their sources.
pub fn summary(calculator: &str) -> Option<String> {
    let checks = check(calculator).ok()?;
    if checks.is_empty() {
        return None;
    }
    let mut cases: Vec<(&str, &str, bool)> = Vec::new();
    for c in &checks {
        match cases.iter_mut().find(|x| x.0 == c.case) {
            Some(x) => x.2 &= c.pass,
            None => cases.push((&c.case, &c.source, c.pass)),
        }
    }
    let pass = cases.iter().filter(|c| c.2).count();
    let mut sources: Vec<&str> = Vec::new();
    for c in cases.iter().filter(|c| c.2) {
        let s = short_source(c.1);
        if !sources.contains(&s) {
            sources.push(s);
        }
    }
    let pending = file(calculator)
        .and_then(Result::ok)
        .map_or(0, |f| f.cases.iter().filter(|c| c.pending).count());
    let mut s = format!(
        "Checked against: {pass} of {} reference cases pass ({})",
        cases.len(),
        sources.join("; ")
    );
    if pending > 0 {
        s.push_str(&format!(
            "; {pending} cases of Inventor's results for the same inputs pending"
        ));
    }
    Some(s)
}

/// A source's document: its text up to the first comma or colon outside
/// parentheses, without the authors in parentheses.
fn short_source(s: &str) -> &str {
    let mut depth = 0i32;
    let mut paren = None;
    for (k, ch) in s.char_indices() {
        match ch {
            '(' => {
                if depth == 0 && paren.is_none() {
                    paren = Some(k);
                }
                depth += 1;
            }
            ')' => depth -= 1,
            ',' | ':' if depth == 0 => return s[..paren.unwrap_or(k)].trim(),
            _ => {}
        }
    }
    s[..paren.unwrap_or(s.len())].trim()
}

/// The table of `checks` as text: source | output | expected | ours | diff %.
pub fn table(checks: &[Check]) -> String {
    let mut s = format!(
        "{:<22} {:<58} {:<18} {:>14} {:>14} {:>8} {:>7}\n",
        "case", "source", "output", "expected", "ours", "diff %", "allowed"
    );
    for c in checks {
        s.push_str(&format!(
            "{:<22} {:<58} {:<18} {:>14.6} {:>14.6} {:>8.3} {:>7.3}{}\n",
            c.case,
            c.source.chars().take(58).collect::<String>(),
            c.output,
            c.expected,
            c.ours,
            c.diff_pct,
            c.allowed_pct,
            if c.pass { "" } else { "  FAIL" }
        ));
    }
    s
}

type Out = Result<BTreeMap<String, f64>, String>;

/// Case `c` of `calculator` through our functions.
pub fn evaluate(calculator: &str, c: &Case) -> Out {
    let i = |k: &str| {
        c.inputs
            .get(k)
            .copied()
            .ok_or_else(|| format!("{}: input {k} missing", c.id))
    };
    let o = |k: &str, d: f64| c.inputs.get(k).copied().unwrap_or(d);
    let mut out = BTreeMap::new();
    let mut put = |k: &str, v: f64| {
        out.insert(k.to_owned(), v);
    };
    match (calculator, c.calc.as_str()) {
        (SHAFT, "eq28") => put(
            "limit",
            super::shaft_calc::limit_with_mean(
                i("sf0")?,
                i("tm")?,
                o("mm", 0.0),
                i("d")?,
                i("sy")?,
                i("su")?,
            ),
        ),
        (SHAFT, "sn_slope") => {
            let b = super::shaft_calc::sn_slope(i("coefficient")?, i("sf")?, i("nf")?);
            put("b", b);
            put("inverse_b", 1.0 / b);
        }
        (SHAFT, "eq31") => {
            let mut blocks = Vec::new();
            for k in 1..=6 {
                if let (Some(&p), Some(&t)) = (
                    c.inputs.get(&format!("share{k}")),
                    c.inputs.get(&format!("moment{k}")),
                ) {
                    blocks.push((p, t));
                }
            }
            let d = super::shaft_calc::diameter_eq31(i("fs")?, i("sf")?, i("b")?, &blocks);
            put("d", d);
            put("d3", d.powi(3));
        }
        (SHAFT, "kc") => {
            let k = i("index")? as usize;
            let r = super::shaft_calc::Reliability::ALL
                .get(k)
                .ok_or("no such reliability")?;
            put("kc", r.factor());
        }
        (SHAFT, "kb") => put("kb", super::shaft_calc::size_factor(i("d")?)),
        (SHAFT, "ke") => put("ke", super::shaft_calc::notch_factor(i("kt")?, i("q")?)),
        (SHAFT, "beam") => {
            use super::shaft::{Section, ShaftDesign};
            use super::shaft_calc::{
                Load, ShaftLoads, ShaftResults, Support, SupportKind, calculate,
            };
            let (d, l) = (i("d")?, i("length")?);
            let design = ShaftDesign {
                sections: vec![Section::cylinder(d, l)],
                ..ShaftDesign::default()
            };
            let mut loads = ShaftLoads {
                supports: vec![
                    Support {
                        z: o("support1", 0.0),
                        kind: SupportKind::Fixed,
                    },
                    Support {
                        z: o("support2", l),
                        kind: SupportKind::Free,
                    },
                ],
                loads: vec![Load::Radial {
                    z: i("at")?,
                    force: i("force")?,
                    angle: 0.0,
                }],
                use_density: false,
                ..ShaftLoads::default()
            };
            loads.material.e = o("e", loads.material.e);
            let r = calculate(&design, &loads)?;
            put(
                "reaction1",
                r.reactions.first().map_or(f64::NAN, |x| x[0].abs()),
            );
            put(
                "reaction2",
                r.reactions.get(1).map_or(f64::NAN, |x| x[0].abs()),
            );
            put("moment", ShaftResults::max_abs(&r.moment));
            put("deflection", ShaftResults::max_abs(&r.deflection));
            put("bending_stress", ShaftResults::max_abs(&r.bending_stress));
        }
        (GEARS, "geometry" | "loads" | "life") => {
            let pair = gear_pair(c)?;
            // A helical case of the book keeps its spur pair's transverse plane.
            let mut g = if o("transverse_of_spur", 0.0) > 0.5 {
                super::gear::GearPair { helix: 0.0, ..pair }.geometry()?
            } else {
                pair.geometry()?
            };
            put("pitch_radius", g.pitch[0] / 2.0);
            put("base_radius", g.base[0] / 2.0);
            put("tip_radius", g.tip[0] / 2.0);
            put("base_pitch", g.base_pitch);
            put("contact_length", g.contact_length);
            put("contact_ratio", g.contact_ratio);
            put("center_distance", g.center_distance);
            if let (Some(&p), Some(&n)) = (c.inputs.get("power_w"), c.inputs.get("rpm")) {
                let t = super::gear::torque_from_power(p, n);
                let (wt, wn) = super::gear::tooth_loads(&g, t);
                put("torque", t);
                put("tangential_load", wt);
                put("normal_load", wn);
            }
            if c.calc == "life" {
                // The source's rounded geometry where the case gives it.
                for (k, v) in [("pitch_d", 0), ("base_d", 1), ("tip_d", 2)] {
                    if let Some(&x) = c.inputs.get(k) {
                        let a = [x, x];
                        match v {
                            0 => g.pitch = a,
                            1 => g.base = a,
                            _ => g.tip = a,
                        }
                    }
                }
                if let Some(&x) = c.inputs.get("contact_length_book") {
                    g.contact_length = x;
                }
                if let Some(&x) = c.inputs.get("center_distance_book") {
                    g.center_distance = x;
                }
                if let Some(&x) = c.inputs.get("base_pitch_book") {
                    g.base_pitch = x;
                }
                g.contact_ratio = g.contact_length / g.base_pitch;
                let wn = i("wn")?;
                let face = o("life_face", pair.face[0].min(pair.face[1]));
                let life = super::gear::tooth_life(&g, &pair, wn, face, o("helical", 0.0) > 0.5)?;
                put("t10", life.t10);
                put("curvature_sum", life.curvature_sum);
                put("loaded_length", life.loaded_length);
                put("eps_c", life.eps_c);
                put("eps_l", life.eps_l);
                put("eps_h", life.eps_h);
            }
        }
        (GEARS, "j") => {
            let pair = gear_pair(c)?;
            let g = pair.geometry()?;
            let f = super::gear::geometry_factor(&pair, &g, 0, o("tip", 0.0) > 0.5)?;
            put("j", f.j);
        }
        (GEARS, "kv") => put(
            "kv",
            super::gear::dynamic_factor(i("level")? as u32, i("v")?),
        ),
        (GEARS | BEARING, "system_life") => {
            let mut parts = Vec::new();
            for k in 1..=8 {
                if let (Some(&l), Some(&e)) = (
                    c.inputs.get(&format!("life{k}")),
                    c.inputs.get(&format!("slope{k}")),
                ) {
                    parts.push((l, e));
                }
            }
            put("life", super::gear::system_life(&parts, i("reliability")?));
        }
        (BEARING, "life") => {
            use super::bearing::{Kind, equivalent_load, hours, l10, life_at};
            let kind = if o("roller", 0.0) > 0.5 {
                Kind::Roller
            } else {
                Kind::Ball
            };
            let fe = equivalent_load(i("fr")?, o("fa", 0.0), o("x", 1.0), o("y", 0.0));
            let l = l10(i("c")?, fe, kind);
            put("fe", fe);
            put("l10", l);
            if let Some(&n) = c.inputs.get("rpm") {
                put("l10_hours", hours(l, n));
            }
            if let Some(&r) = c.inputs.get("reliability") {
                put("life_at", life_at(l, r, kind));
            }
        }
        (KEY, "size") => {
            let k = super::key::size_for(i("d")?)?;
            put("b", k.b);
            put("h", k.h);
            put("t1", k.t1);
            put("t2", k.t2);
        }
        (KEY, "check") => {
            use super::key::{Ends, check, size_for};
            let d = i("d")?;
            let k = size_for(d)?;
            let ends = if o("square", 0.0) > 0.5 {
                Ends::Square
            } else {
                Ends::Rounded
            };
            let r = check(
                &k,
                d,
                i("length")?,
                ends,
                o("keys", 1.0) as u32,
                i("torque")?,
                o("allowed_shear", 1e9),
                o("allowed_pressure", 1e9),
            )?;
            put("force", r.force);
            put("bearing_length", r.bearing_length);
            put("shear", r.shear);
            put("pressure", r.pressure);
        }
        (SPRING, "check") => {
            use super::spring::{Ends, Spring};
            let wire = i("wire")?;
            let r = i("mean_radius")?;
            let g = i("g")?;
            let p = i("load")?;
            let active = match c.inputs.get("active") {
                Some(&n) => n,
                // The coils the book's eq. (2) gives for the deflection.
                None => wire.powi(4) * g * i("deflection")? / (64.0 * p * r.powi(3)),
            };
            let s = Spring {
                wire,
                mean_diameter: 2.0 * r,
                active,
                free_length: o("free_length", 1e6),
                ends: Ends::Open,
                g,
            };
            put("active", s.active);
            put("rate", s.rate());
            put("deflection", s.deflection(p));
            put("stress", s.stress(p));
        }
        (SPRING, "design") => {
            let (r, n) = super::spring::design(
                i("load")?,
                i("deflection")?,
                i("wire")?,
                i("stress")?,
                i("g")?,
            );
            put("mean_radius", r);
            put("active", n);
        }
        (super::record::BOLTED, "nut_factor") => put(
            "k",
            super::bolt::nut_factor(
                i("d")?,
                i("p")?,
                i("mu")?,
                i("mu_c")?,
                i("bearing")?,
                i("hole")?,
            ),
        ),
        (super::record::BOLTED, "preload") => {
            let t = super::bolt::thread(i("d")?, i("p")?, o("unified", 0.0) > 0.5);
            let nominal = i("fraction")? * i("fty")? * t.at;
            let (min, max) = super::bolt::preload_bounds(nominal, i("scatter")?);
            put("at", t.at);
            put("nominal", nominal);
            put("min", min);
            put("max", max);
        }
        (super::record::BOLTED, "joint_stiffness") => put(
            "kj",
            super::bolt::joint_stiffness(
                i("d")?,
                i("e")?,
                i("grip")?,
                i("bearing")?,
                i("hole")?,
                0.0,
            ),
        ),
        (super::record::BOLTED, "pullout") => {
            let t = super::bolt::thread(i("d")?, i("p")?, false);
            put(
                "load",
                super::bolt::pullout(t.d2, 0.577 * i("fty")?, i("engagement")?),
            );
        }
        (SPRING, "safe_stress") => put("stress", super::spring::safe_stress(i("wire")?)),
        (BUTT, "butt") => {
            use super::weld::{ButtDesign, ButtWeld, Strength};
            let w = ButtWeld {
                design: match o("design", 0.0) as i64 {
                    1 => ButtDesign::Oblique,
                    2 => ButtDesign::Tube,
                    _ => ButtDesign::Plate,
                },
                thickness: o("s", 10.0),
                width: o("b", 100.0),
                angle: o("angle", 90.0),
                tube_d: o("d", 60.0),
                tube_t: o("t", 4.0),
                force: o("force", 0.0),
                shear: o("shear", 0.0),
                moment_in_plane: o("m1", 0.0),
                moment_out: o("m2", 0.0) + o("torque", 0.0),
            };
            let r = w.calculate(&Strength::default())?;
            put("sigma", r.stresses.normal);
            put("tau", r.stresses.shear);
            put("reduced", r.stresses.reduced);
        }
        (BUTT, "fillet") => {
            use super::weld::{FilletWeld, Group, Strength};
            let w = FilletWeld {
                group: Group::ALL
                    .get(o("group", 0.0) as usize)
                    .copied()
                    .unwrap_or_default(),
                throat: i("a")?,
                width: o("b", 0.0),
                height: o("h", 0.0),
                diameter: o("d", 0.0),
                force: o("force", 0.0),
                arm: o("arm", 0.0),
                force_x: o("fx", 0.0),
                torque: o("torque", 0.0),
                normal: o("normal", 0.0),
                moment_x: o("mx", 0.0),
                moment_y: o("my", 0.0),
            };
            let r = w.calculate(&Strength::default())?;
            put("sigma", r.stresses.normal);
            put("tau", r.stresses.shear);
            put("area", r.area);
        }
        (PRESS, "pressure") => {
            use super::hub::{Material, PressFit};
            let m = Material {
                e: i("e")?,
                nu: i("nu")?,
                yield_strength: 1.0e12,
                alpha: 1.0e-5,
            };
            let f = PressFit {
                d: i("d")?,
                di: o("di", 0.0),
                dh: i("dh")?,
                hub: m,
                shaft: m,
                ..PressFit::default()
            };
            let p = i("delta")? / f.compliance();
            put("pressure", p);
            put("shaft_bore", f.stress_per_pressure().1 * p);
        }
        (PRESS, "heating") => put(
            "rise",
            super::hub::temperature_change(i("expand")?, i("d")?, i("alpha")?),
        ),
        (CONE, "capacity") => {
            use super::hub::{ConeJoint, ConeSize};
            let a = i("half_angle")?;
            let dm = i("dm")?;
            let c = ConeJoint {
                size: ConeSize::Angle,
                half_angle: a,
                d_large: dm + a.to_radians().tan(),
                length: 1.0,
                dh: 10.0 * dm,
                axial: i("axial")?,
                friction: i("mu")?,
                ..ConeJoint::default()
            };
            let r = c.calculate()?;
            put("torque", r.torque_capacity);
            put("force_at_radius", 2.0 * r.torque_capacity / r.dm);
        }
        (SCREW, "screw") => {
            use super::power_screw::{PowerScrew, Profile};
            let s = PowerScrew {
                profile: match o("profile", 0.0) as i64 {
                    1 => Profile::Acme,
                    2 => Profile::Square,
                    _ => Profile::Trapezoidal,
                },
                d: i("d")?,
                pitch: i("p")?,
                starts: o("starts", 1.0),
                force: i("force")?,
                friction: i("mu")?,
                collar_friction: o("collar_mu", 0.0),
                collar: o("collar", 0.0),
                length: o("length", 0.0),
                allowed_pressure: 1.0e12,
                ..PowerScrew::default()
            };
            let r = s.calculate()?;
            put("efficiency", r.efficiency);
            put("tan_lead", r.lead_angle.tan());
            put("raise", r.raise);
            put("lower", r.lower);
        }
        (FITS, "fit") => {
            use crate::drawing::fits::{HOLES, SHAFTS};
            let h = HOLES.get(i("hole")? as usize).ok_or("no such hole code")?;
            let s = SHAFTS
                .get(i("shaft")? as usize)
                .ok_or("no such shaft code")?;
            let f = super::limits_fits::fit(i("size")?, h, s)?;
            put("min_um", f.min_clearance * 1000.0);
            put("max_um", f.max_clearance * 1000.0);
        }
        (TOLERANCE, "chain" | "resultant") => {
            use super::tolerance::{Closing, Member, Method, Role, Sense, Share};
            let mut ms = Vec::new();
            for k in 1.. {
                let Some(&n) = c.inputs.get(&format!("n{k}")) else {
                    break;
                };
                let g = |s: &str| c.inputs.get(&format!("{s}{k}")).copied().unwrap_or(0.0);
                let sense = if g("s") < 0.0 {
                    Sense::Decreasing
                } else {
                    Sense::Increasing
                };
                ms.push(Member::new(&format!("A{k}"), n, g("u"), g("l"), sense));
            }
            if c.calc == "chain" {
                let st = super::tolerance::analyse(&ms)?;
                put("nominal", st.nominal);
                put("tolerance", st.tolerance);
                put("rss", st.rss_tolerance);
            } else {
                let last = ms.len().checked_sub(1).ok_or("no members")?;
                ms[last].role = Role::Resultant;
                let closing = Closing {
                    nominal: i("cn")?,
                    upper: i("cu")?,
                    lower: i("cl")?,
                };
                let d = super::tolerance::design(&ms, closing, Method::WorstCase, Share::Equal)?;
                let m = &d.members[last];
                put(&format!("t{}", last + 1), m.tolerance());
                put(&format!("u{}", last + 1), m.upper);
                put(&format!("l{}", last + 1), m.lower);
            }
        }
        (SPLIT_HUB, "hub") => {
            let h = super::clamp_hub::ClampHub {
                bolts: i("bolts")?,
                bolt_d: i("bolt_d")?,
                pitch: i("pitch")?,
                bolt_yield: i("yield")?,
                preload: i("preload")?,
                friction: i("friction")?,
                d: i("d")?,
                length: i("length")?,
                dh: i("dh")?,
                ..Default::default()
            };
            let r = h.calculate()?;
            put("clamping", r.clamping);
            put("torque_nm", r.torque_capacity / 1000.0);
            put("pressure", r.pressure);
        }
        (ANY_BRAKE, "band" | "disc" | "drum" | "cone") => {
            use super::brake::{BandScheme, Brake, Kind, Solve};
            const LB: f64 = 4.448_221_615;
            const IN: f64 = 25.4;
            match c.calc.as_str() {
                "band" => {
                    let d = i("diameter")?;
                    let b = Brake {
                        kind: Kind::Band,
                        solve: Solve::Force,
                        scheme: BandScheme::ALL
                            .get(i("scheme")? as usize)
                            .copied()
                            .unwrap_or_default(),
                        friction: i("friction")?,
                        angle: i("angle")?,
                        band_a: i("a")?,
                        band_b1: i("b1")?,
                        band_b2: o("b2", 0.0),
                        diameter: d,
                        torque: i("rim_force")? * d / 2.0,
                        ..Default::default()
                    };
                    put("force_lb", b.calculate()?.force / LB);
                }
                "disc" => {
                    let power = i("power_ftlb_min")? * 1.355_817_948 / 60.0;
                    let w = i("rpm")? * std::f64::consts::PI / 30.0;
                    let (ro, ri) = (i("outside")?, i("inside")?);
                    let b = Brake {
                        kind: Kind::Disc,
                        solve: Solve::Force,
                        friction: i("friction")?,
                        surfaces: i("surfaces")?,
                        diameter: ro,
                        inside: ri,
                        torque: power / w * 1000.0,
                        ..Default::default()
                    };
                    let r = b.calculate()?;
                    let ring = std::f64::consts::PI / 4.0 * (ro * ro - ri * ri);
                    put("force_lb", r.force / LB);
                    put("pressure_psi", r.force / ring / (LB / (IN * IN)));
                }
                "drum" => {
                    let b = Brake {
                        kind: Kind::Drum,
                        solve: Solve::Torque,
                        two_shoes: o("two_shoes", 1.0) > 0.5,
                        lever: i("lever")?,
                        shoe_arm: i("shoe_arm")?,
                        friction_arm: i("friction_arm")?,
                        friction: i("friction")?,
                        force: i("force")?,
                        diameter: i("diameter")?,
                        ..Default::default()
                    };
                    let r = b.calculate()?;
                    put("rim_force", r.torque / (b.diameter / 2.0));
                }
                _ => {
                    let a = i("angle")?.to_radians();
                    let f = i("friction")?;
                    put("friction_force", f * i("force")? / (a.sin() + f * a.cos()));
                    let b = Brake {
                        kind: Kind::Cone,
                        solve: Solve::Torque,
                        friction: f,
                        force: i("force")?,
                        cone_angle: i("angle")?,
                        diameter: i("diameter")?,
                        width: o("width", 0.0).max(1e-9),
                        ..Default::default()
                    };
                    let r = b.calculate()?;
                    put("friction_force", r.torque / r.radius);
                }
            }
        }
        _ => {
            return Err(format!(
                "{}: no calculation {} for {calculator}",
                c.id, c.calc
            ));
        }
    }
    Ok(out)
}

/// The gear pair of a case (module, teeth, faces, angles in degrees, rack).
fn gear_pair(c: &Case) -> Result<super::gear::GearPair, String> {
    let o = |k: &str, d: f64| c.inputs.get(k).copied().unwrap_or(d);
    let base = super::gear::GearPair::default();
    let module = c
        .inputs
        .get("module")
        .copied()
        .or_else(|| c.inputs.get("diametral_pitch").map(|p| 25.4 / p))
        .ok_or_else(|| format!("{}: module missing", c.id))?;
    Ok(super::gear::GearPair {
        module,
        pressure_angle: o("pressure_angle", 20.0).to_radians(),
        helix: o("helix", 0.0).to_radians(),
        teeth: [o("z1", 20.0) as u32, o("z2", 40.0) as u32],
        shift: [o("x1", 0.0), o("x2", 0.0)],
        face: [o("face1", 20.0), o("face2", o("face1", 20.0))],
        addendum: o("addendum", base.addendum),
        clearance: o("clearance", base.clearance),
        tip_radius: o("tip_radius_coefficient", base.tip_radius),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_file_reads_and_names_its_calculator() {
        for k in super::calculators() {
            let f = super::file(k).unwrap().unwrap();
            assert_eq!(f.calculator, k);
            assert!(!f.cases.is_empty());
            for c in &f.cases {
                assert!(!c.source.trim().is_empty(), "{}", c.id);
                assert!(c.pending || !c.expected.is_empty(), "{}", c.id);
                for e in &c.expected {
                    assert!(
                        e.tolerance >= 0.0 && !e.why.is_empty(),
                        "{} {}",
                        c.id,
                        e.output
                    );
                }
            }
        }
    }
}
