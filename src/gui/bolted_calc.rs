//! Bolted Connection's Calculation and Fatigue Calculation tabs (spec 6.2
//! §3.7): the joint read from the panel's stack (diameter, plates and their
//! materials, washers, nut or tapped part), the loads and the bolt from the
//! tabs' rows, [`crate::design::bolt`]'s results as the Calculate row, the
//! design modes' proposal with a Use button. Checks only warn: OK is never
//! blocked by them.

use eframe::egui;

use super::bolted::{self, Role};
use super::part_planned::PartDialog;
use crate::design::bolt::{self as calc, Bolt, BoltCase, Fatigue, Joint, Layer, Loads, Mode};
use crate::part::standards::Standards;

/// The Calculation tab.
pub(super) const CALC: usize = 1;
/// The Fatigue Calculation tab.
pub(super) const FATIGUE: usize = 2;

/// The Bolt Material list, in [`calc::GRADES`]' order.
pub(super) const GRADE_NAMES: &[&str] = &[
    "4.6",
    "4.8",
    "5.6",
    "5.8",
    "6.8",
    "8.8",
    "9.8",
    "10.9",
    "12.9",
    "SAE Grade 8",
    "A-286",
    "300 Series CRES",
];

/// The material library the plates' materials come from (tests never read
/// the user's folder).
fn library() -> &'static crate::materials::Library {
    #[cfg(test)]
    {
        crate::materials::builtin()
    }
    #[cfg(not(test))]
    {
        crate::materials::with_user()
    }
}

/// The Plates Material list: From the parts, then the library's metals and
/// anything else with a modulus.
pub(super) fn plate_materials() -> Vec<String> {
    std::iter::once("From the parts".to_owned())
        .chain(
            library()
                .materials
                .iter()
                .filter(|m| m.youngs_modulus.is_some())
                .map(|m| m.name.clone()),
        )
        .collect()
}

/// A plate of the material named `name` (steel when it is unknown or has no
/// modulus).
fn layer_of(name: Option<&str>, thickness: f64) -> Layer {
    let m = name.and_then(|n| library().material(n));
    Layer {
        thickness,
        e: m.and_then(|m| m.youngs_modulus)
            .map_or(210_000.0, |g| g * 1000.0),
        re: m.and_then(|m| m.yield_strength).unwrap_or(235.0),
        washer: false,
    }
}

/// The steel of a washer (its hardness keeps the head off the plate).
fn washer(thickness: f64) -> Layer {
    Layer {
        thickness,
        e: calc::STEEL_E,
        re: 640.0,
        washer: true,
    }
}

fn num(d: &PartDialog, ti: usize, label: &str, def: f64) -> f64 {
    d.num(ti, label).unwrap_or(def)
}

/// The tabs' inputs and the panel's joint as a case. `Err` says what the
/// stack still lacks.
pub(super) fn case_of(d: &PartDialog) -> Result<BoltCase, String> {
    if !bolted::is_bolted(d) {
        return Err("not a bolted connection".into());
    }
    let (size, h) = bolted::holes(d).ok_or("choose a thread and a diameter")?;
    let thread = bolted::choice(d, "Thread").unwrap_or_default();
    let plates = d
        .bolt
        .plates
        .first()
        .filter(|p| !p.is_empty())
        .ok_or("pick the start plane: the plates along the bolt give the joint")?;
    let blind = bolted::kind(d) == crate::assembly::bolted::BoltKind::Blind;
    let chosen = d.index(CALC, "Material");
    let library_choice = (chosen > 0)
        .then(|| plate_materials().get(chosen).cloned())
        .flatten();
    let plate = |r: &super::bolted::PlateRow| {
        layer_of(
            library_choice.as_deref().or(r.material.as_deref()),
            r.thickness,
        )
    };
    let view = d.bolt.view.as_ref().and_then(|v| v.as_ref().ok());
    // Washers from the stack's seats: an item's thickness is the gap to the
    // item above it (head side) or below it (nut side).
    let mut head_washers = Vec::new();
    let mut nut_washers = Vec::new();
    let mut nut_height = None;
    if let Some(v) = view {
        for (i, it) in d.bolt.head.iter().enumerate().skip(1) {
            if it.role == Role::Washer
                && let (Some(a), Some(b)) = (v.head_seats.get(i - 1), v.head_seats.get(i))
            {
                head_washers.push(washer((a - b).max(0.0)));
            }
        }
        for (i, it) in d.bolt.nut.iter().enumerate() {
            let below = v.nut_seats.get(i + 1).copied().unwrap_or(v.nut_end);
            let Some(at) = v.nut_seats.get(i) else {
                continue;
            };
            let t = (below - at).max(0.0);
            match it.role {
                Role::Washer => nut_washers.push(washer(t)),
                Role::Nut => nut_height = Some(t),
                Role::Bolt => {}
            }
        }
    }
    let (clamped, tapped, engagement) = if blind {
        let (last, rest) = plates.split_last().ok_or("no plates")?;
        let grip: f64 = rest.iter().map(|r| r.thickness).sum();
        let under_head = view
            .map(|v| v.length - v.head_seats.first().copied().unwrap_or(0.0))
            .unwrap_or(grip + 1.5 * h.major);
        let into = (under_head - grip).clamp(0.0, last.thickness);
        (rest.to_vec(), Some(plate(last)), into)
    } else {
        // ISO 4032 nuts are about 0.84 d high.
        (plates.clone(), None, nut_height.unwrap_or(0.84 * h.major))
    };
    let mut layers = head_washers;
    layers.extend(clamped.iter().map(plate));
    if !blind {
        layers.extend(nut_washers);
    }
    let grade_i = d.index(CALC, "Bolt Material");
    let grade = calc::GRADES
        .get(grade_i)
        .copied()
        .unwrap_or(calc::GRADES[5]);
    let factors = [0.3, 0.5, 0.7, 1.0];
    Ok(BoltCase {
        mode: Mode::from_index(d.index(CALC, "Type of Strength Calculation")),
        loads: Loads {
            axial: num(d, CALC, "Max. Axial Force", 2000.0),
            tangential: num(d, CALC, "Max. Tangent Force", 0.0),
            tightness: num(d, CALC, "Tightness Factor", 1.0),
            input_factor: factors
                .get(d.index(CALC, "Force Input Factor"))
                .copied()
                .unwrap_or(0.5),
            joint_friction: num(d, CALC, "Joint Friction Factor", 0.15),
            safety: num(d, CALC, "Required Safety Factor", 1.5),
            scatter: num(d, CALC, "Preload Scatter", 25.0) / 100.0,
        },
        joint: Joint {
            size,
            d: h.major,
            p: h.pitch,
            unified: thread == crate::part::standards::ANSI_UNIFIED,
            layers,
            bearing: 1.5 * h.major,
            hole: h.clearance,
            engagement,
            tapped,
            width: num(d, CALC, "Functional Width", 0.0),
        },
        bolt: Bolt {
            count: num(d, CALC, "Number of Bolts", 1.0).round().max(1.0) as u32,
            grade: grade.name.to_owned(),
            rm: num(d, CALC, "Tensile Strength", grade.rm),
            re: num(d, CALC, "Yield Strength", grade.re),
            e: grade.e,
            allowed_pressure: num(d, CALC, "Allowable Thread Pressure", 160.0),
            thread_friction: num(d, CALC, "Thread Friction Factor", 0.15),
            head_friction: num(d, CALC, "Head Friction Factor", 0.15),
        },
        fatigue: Fatigue {
            on: d.check(FATIGUE, "Fatigue Calculation"),
            alternating: d.index(FATIGUE, "Load Type") == 1,
            limit: num(d, FATIGUE, "Fatigue Limit", 0.5 * grade.rm),
            kf: num(d, FATIGUE, "Fatigue Stress Concentration", 3.0),
            safety: num(d, FATIGUE, "Required Fatigue Safety", 1.5),
        },
    })
}

/// The sizes a Bolt Diameter Design chooses from.
fn sizes_of(d: &PartDialog) -> Vec<calc::Size> {
    let Some(thread) = bolted::choice(d, "Thread") else {
        return Vec::new();
    };
    crate::assembly::bolted::calc_sizes(Standards::global(), &thread, bolted::fit(d))
}

/// The results as the Calculate row's lines.
pub(super) fn lines_of(d: &PartDialog) -> Option<super::gear_key::Lines> {
    if !bolted::is_bolted(d) {
        return None;
    }
    let mut l = super::gear_key::Lines {
        rows: Vec::new(),
        warnings: Vec::new(),
        error: None,
        note: calc::NOTE,
    };
    match case_of(d).and_then(|c| calc::analyse(&c).map(|a| (c, a))) {
        Ok((c, a)) => {
            let (rows, warnings) = calc::rows(&c, &a);
            l.rows = rows;
            l.warnings = warnings;
            if let Some((row, w)) = calc::proposal(&c, &sizes_of(d)) {
                l.rows.insert(0, row);
                l.warnings.extend(w);
            }
        }
        Err(e) => l.error = Some(e),
    }
    Some(l)
}

/// What a design mode proposes, as the change Use makes.
enum Proposal {
    Diameter(String),
    Number(u32),
    Material(usize),
}

fn proposal_of(d: &PartDialog) -> Option<Proposal> {
    let c = case_of(d).ok()?;
    match c.mode {
        Mode::Check => None,
        Mode::Diameter => {
            let sizes = sizes_of(d);
            calc::design_diameter(&c, &sizes)
                .filter(|s| s.name != c.joint.size)
                .map(|s| Proposal::Diameter(s.name.clone()))
        }
        Mode::Number => calc::design_number(&c, 100)
            .filter(|&z| z != c.bolt.count)
            .map(Proposal::Number),
        Mode::Material => calc::design_material(&c)
            .filter(|g| g.name != c.bolt.grade)
            .and_then(|g| GRADE_NAMES.iter().position(|n| *n == g.name))
            .map(Proposal::Material),
    }
}

/// The Calculate row: the results, then Use for a design mode's proposal.
pub(super) fn calc_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    if let Some(l) = lines_of(d) {
        super::gear_key::draw_lines(ui, crate::design::record::BOLTED, &l);
    }
    let Some(p) = proposal_of(d) else {
        return;
    };
    super::panels::plabel(ui, "");
    let text = match &p {
        Proposal::Diameter(s) => format!("Use {s}"),
        Proposal::Number(z) => format!("Use {z} bolts"),
        Proposal::Material(i) => format!("Use {}", GRADE_NAMES[*i]),
    };
    if ui
        .button(super::i18n::tr_value(&text))
        .on_hover_text(super::i18n::tr(
            "Sets the panel to the proposal of the design mode",
        ))
        .clicked()
    {
        apply(d, p);
    }
    ui.end_row();
}

fn apply(d: &mut PartDialog, p: Proposal) {
    match p {
        Proposal::Diameter(s) => {
            if let Some(i) =
                bolted::combo(d, 0, "Diameter").and_then(|v| v.iter().position(|x| *x == s))
            {
                d.set_index(0, "Diameter", i);
            }
        }
        Proposal::Number(z) => d.set_num(CALC, "Number of Bolts", f64::from(z)),
        Proposal::Material(i) => d.set_index(CALC, "Bolt Material", i),
    }
}

/// Once a frame: a new Bolt Material fills the strength rows and the
/// fatigue limit; a new count of axes fills Number of Bolts.
pub(super) fn follow(d: &mut PartDialog) {
    if !bolted::is_bolted(d) {
        return;
    }
    let gi = d.index(CALC, "Bolt Material");
    if d.bolt.grade_for != Some(gi) {
        if d.bolt.grade_for.is_some()
            && let Some(g) = calc::GRADES.get(gi)
        {
            d.set_num(CALC, "Yield Strength", g.re);
            d.set_num(CALC, "Tensile Strength", g.rm);
            d.set_num(FATIGUE, "Fatigue Limit", 0.5 * g.rm);
        }
        d.bolt.grade_for = Some(gi);
    }
    let axes = match &d.bolt.axes {
        Some(Ok(v)) if !v.is_empty() => Some(v.len()),
        _ => None,
    };
    if let Some(n) = axes
        && d.bolt.count_for != Some(n)
    {
        if d.bolt.editing.is_none() || d.bolt.count_for.is_some() {
            d.set_num(CALC, "Number of Bolts", n as f64);
        }
        d.bolt.count_for = Some(n);
    }
}

/// The calculation of `case` as a record revision.
pub(super) fn revision(case: &BoltCase) -> crate::design::record::Revision {
    let sizes = crate::assembly::bolted::calc_sizes(
        Standards::global(),
        if case.joint.unified {
            crate::part::standards::ANSI_UNIFIED
        } else {
            crate::part::standards::ISO_METRIC
        },
        crate::part::hole::FastenerFit::Normal,
    );
    calc::revision(case, serde_json::to_value(case).unwrap_or_default(), &sizes)
}

/// Puts the stored calculation's values back into the panel (Edit).
pub(super) fn load(d: &mut PartDialog, c: &BoltCase) {
    let mode = match c.mode {
        Mode::Diameter => 0,
        Mode::Number => 1,
        Mode::Material => 2,
        Mode::Check => 3,
    };
    d.set_index(CALC, "Type of Strength Calculation", mode);
    let l = &c.loads;
    d.set_num(CALC, "Max. Axial Force", l.axial);
    d.set_num(CALC, "Max. Tangent Force", l.tangential);
    d.set_num(CALC, "Tightness Factor", l.tightness);
    let fi = [0.3, 0.5, 0.7, 1.0]
        .iter()
        .position(|x| (x - l.input_factor).abs() < 1e-9)
        .unwrap_or(1);
    d.set_index(CALC, "Force Input Factor", fi);
    d.set_num(CALC, "Joint Friction Factor", l.joint_friction);
    d.set_num(CALC, "Required Safety Factor", l.safety);
    d.set_num(CALC, "Preload Scatter", l.scatter * 100.0);
    d.set_num(CALC, "Functional Width", c.joint.width);
    let b = &c.bolt;
    d.set_num(CALC, "Number of Bolts", f64::from(b.count));
    if let Some(i) = GRADE_NAMES.iter().position(|n| *n == b.grade) {
        d.set_index(CALC, "Bolt Material", i);
        d.bolt.grade_for = Some(i);
    }
    d.set_num(CALC, "Yield Strength", b.re);
    d.set_num(CALC, "Tensile Strength", b.rm);
    d.set_num(CALC, "Allowable Thread Pressure", b.allowed_pressure);
    d.set_num(CALC, "Thread Friction Factor", b.thread_friction);
    d.set_num(CALC, "Head Friction Factor", b.head_friction);
    let f = &c.fatigue;
    d.set_check(FATIGUE, "Fatigue Calculation", f.on);
    d.set_index(FATIGUE, "Load Type", usize::from(f.alternating));
    d.set_num(FATIGUE, "Fatigue Limit", f.limit);
    d.set_num(FATIGUE, "Fatigue Stress Concentration", f.kf);
    d.set_num(FATIGUE, "Required Fatigue Safety", f.safety);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::asm_planned::AsmPlanned;
    use crate::gui::part_planned::Planned;

    fn plate(name: &str, t: f64, material: Option<&str>) -> super::super::bolted::PlateRow {
        super::super::bolted::PlateRow {
            name: name.into(),
            thickness: t,
            path: vec![1],
            from: 0.0,
            solid: true,
            component: crate::document::DocRef::local(crate::document::DocumentId(
                uuid::Uuid::nil(),
            )),
            face: None,
            local: crate::kernel::Point3::origin(),
            material: material.map(str::to_owned),
        }
    }

    fn panel() -> PartDialog {
        let mut d = PartDialog::new(Planned::Asm(AsmPlanned::BoltedConnection));
        bolted::start(&mut d);
        d
    }

    /// Without plates the tab says what is missing; with two plates the
    /// results come from the stack, every check is listed and a design mode
    /// proposes something Use applies.
    #[test]
    fn the_tabs_calculate_from_the_stack() {
        let mut d = panel();
        let l = lines_of(&d).unwrap();
        assert!(l.error.is_some());
        d.bolt.plates = vec![vec![
            plate("A", 10.0, None),
            plate("B", 12.0, Some("Aluminium 6061-T6")),
        ]];
        let c = case_of(&d).unwrap();
        assert_eq!(c.joint.size, "M8");
        assert!((c.joint.layers.iter().map(|x| x.thickness).sum::<f64>() - 22.0).abs() < 1e-9);
        assert!(c.joint.tapped.is_none());
        let l = lines_of(&d).unwrap();
        assert!(l.error.is_none(), "{:?}", l.error);
        assert!(l.rows.iter().any(|r| r.label == "Tightening Moment"));
        // A heavy load in Bolt Diameter Design proposes a larger size.
        d.set_num(CALC, "Max. Axial Force", 40_000.0);
        d.set_index(CALC, "Type of Strength Calculation", 0);
        let Some(Proposal::Diameter(s)) = proposal_of(&d) else {
            panic!("no proposal")
        };
        apply(&mut d, Proposal::Diameter(s.clone()));
        assert_eq!(bolted::choice(&d, "Diameter").as_deref(), Some(s.as_str()));
        // A new Bolt Material fills the strengths.
        follow(&mut d);
        d.set_index(CALC, "Bolt Material", 7);
        follow(&mut d);
        assert_eq!(d.num(CALC, "Yield Strength"), Some(900.0));
        // Edit puts a stored case back.
        let c = case_of(&d).unwrap();
        let mut e = panel();
        e.bolt.plates = d.bolt.plates.clone();
        load(&mut e, &c);
        let mut back = case_of(&e).unwrap();
        back.joint = c.joint.clone();
        assert_eq!(back, c);
    }

    /// Every result label and every row of the two tabs is explained.
    #[test]
    fn results_are_explained() {
        let mut d = panel();
        d.bolt.plates = vec![vec![plate("A", 10.0, None)]];
        d.set_check(FATIGUE, "Fatigue Calculation", true);
        d.set_index(CALC, "Type of Strength Calculation", 1);
        for r in lines_of(&d).unwrap().rows {
            assert!(
                crate::design::explain::result(crate::design::record::BOLTED, &r.label).is_some(),
                "{}",
                r.label
            );
        }
    }
}
