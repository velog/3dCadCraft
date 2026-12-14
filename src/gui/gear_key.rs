//! The Calculation pages of Spur Gears, Parallel Key, Bearing and Compression
//! Spring (spec 6.2-design-calculators §3.3–3.5): the planned panel's values
//! through `design::gear`, `design::key`, `design::bearing` and
//! `design::spring`, shown live under Calculate; OK of Spur Gears and Key
//! places their parts (`design::gear_model`).

use eframe::egui::{self, RichText};

use super::asm_planned::AsmPlanned;
use super::background::{Recipe, build_all, regenerated};
use super::panels::plabel;
use super::part_planned::{PartDialog, Planned};
use crate::assembly::elements;
use crate::assembly::relation::ASSEMBLY;
use crate::design::gear::{
    self, BendingFactors, GEAR_WEIBULL, GearPair, bending_stress, life_at, tooth_life,
};
use crate::design::gear_model as gear_parts;
use crate::design::key::{self, Ends};
use crate::design::record::{ResultRow, Status};
use crate::design::{bearing, spring};
use crate::document::{AssemblyDocument, DocumentData, DocumentId};
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

/// Whether `d` is the Spur Gears panel.
pub(super) fn is_spur(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(AsmPlanned::SpurGear)
}

/// Whether `d` is the Key panel.
pub(super) fn is_key(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(AsmPlanned::Key)
}

/// Whether `d` is the Bearing panel.
pub(super) fn is_bearing(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(AsmPlanned::Bearing)
}

/// Whether `d` is one of the spring panels.
pub(super) fn is_spring(d: &PartDialog) -> bool {
    matches!(
        d.kind,
        Planned::Asm(
            AsmPlanned::CompressionSpring
                | AsmPlanned::ExtensionSpring
                | AsmPlanned::TorsionSpring
                | AsmPlanned::BellevilleSpring
        )
    )
}

/// One result line `text` whose label is `label`, explained on hover (its
/// formula, then `numbers`: the formula with the numbers).
fn result_row(
    ui: &mut egui::Ui,
    generator: &str,
    label: &str,
    text: RichText,
    numbers: Option<&str>,
) {
    let key = result_key(generator, label);
    let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
    if crate::design::explain::result(generator, key).is_some() {
        super::explain::result_hover(r, generator, key, numbers);
    } else if let Some(n) = numbers {
        r.on_hover_text(n);
    }
}

/// A stored value as text.
pub(super) fn value_text(d: &PartDialog, v: &crate::design::ElementValue) -> String {
    match (v.num, v.index, v.check) {
        (Some(n), ..) => num(n),
        (_, Some(i), _) => d.choice_text(v.tab, &v.label, i),
        (.., Some(c)) => {
            if c {
                "on".into()
            } else {
                "off".into()
            }
        }
        _ => String::new(),
    }
}

/// The explanation's key of a result label: as it is, else without its
/// "(eq. …)" and without "Gear 1 " / "Gear 2 ".
fn result_key<'a>(generator: &str, label: &'a str) -> &'a str {
    if crate::design::explain::result(generator, label).is_some() {
        return label;
    }
    let a = label.split(" (").next().unwrap_or(label);
    a.strip_prefix("Gear 1 ")
        .or_else(|| a.strip_prefix("Gear 2 "))
        .unwrap_or(a)
}

/// Whether panel `d` is drawn in the generator's own window (Spur Gears,
/// Key, Bearing, Compression Spring; spec 6.2 §3.7).
pub(super) fn in_window(d: &PartDialog) -> bool {
    // Bolted Connection's panel stays docked: its picks are in the view.
    super::explain::generator_of(d).is_some() && !super::bolted::is_bolted(d)
}

/// The generator window's Results pane: the results of the panel's values
/// (recomputed live), their explanations on hover, then the Explanations.
pub(super) fn results_pane(d: &mut PartDialog, ui: &mut egui::Ui) {
    ui.horizontal(|ui| {
        super::calc_records::units_combo(ui);
        if ui
            .button("Save Calculation")
            .on_hover_text(
                "Keeps this calculation in the assembly's Calculations folder (OK saves one too)",
            )
            .clicked()
        {
            super::calc_records::request_save(ui.ctx());
        }
    });
    egui::CollapsingHeader::new(RichText::new("Results").strong())
        .id_salt("design_generator_results")
        .default_open(true)
        .show(ui, |ui| {
            // Compact rows: Spur Gears' twenty-odd results and the
            // Explanations fit the window's column at 1400 × 900.
            ui.spacing_mut().item_spacing.y = 0.0;
            if let (Some(l), Some(g)) = (lines_of(d), super::explain::generator_of(d)) {
                lines_body(ui, g, &l);
            }
        });
    if let Some(g) = super::explain::generator_of(d) {
        super::explain::pane(ui, g);
    }
}

/// The strip along the window's bottom (Inventor's Summary of Messages): the
/// last error of an OK, else a hint.
pub(super) fn messages_strip(
    ui: &mut egui::Ui,
    error: Option<&str>,
    note: Option<&str>,
    preview: Option<&str>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Messages").strong());
        if let Some(p) = preview {
            ui.label(RichText::new(p).weak());
        }
        match (error, note) {
            (Some(e), _) => {
                ui.colored_label(super::theme::tokens().error, e);
            }
            (None, Some(n)) => {
                ui.label(n);
            }
            (None, None) => {
                ui.label(
                    RichText::new(
                        "The results follow the values as you type; hover a result for its formula",
                    )
                    .weak(),
                );
            }
        }
    });
}

/// Why an option of Inventor's generator dialog is shown but off: its
/// logic comes later (rule 15, spec 6.2-design-calculators §3.7).
pub(super) fn row_later(d: &PartDialog, label: &str) -> Option<&'static str> {
    let later: &[&str] = match d.kind {
        Planned::Asm(AsmPlanned::SpurGear) => &[
            "Internal",
            "Size Type",
            "Helix Angle Flip",
            "Unit Correction Distribution",
            "Input Type",
            "Method of Strength Calculation",
            "Type of Strength Calculation",
            "Type of Load Calculation",
            "Efficiency",
            "Allowable Contact Stress (MPa)",
            "Modulus of Elasticity (MPa)",
            "Poisson's Ratio",
        ],
        Planned::Asm(AsmPlanned::Key) => &["Type of Strength Calculation"],
        Planned::Asm(AsmPlanned::Bearing) => {
            &["Method of Calculation", "Operating Temperature (°C)"]
        }
        Planned::Asm(AsmPlanned::CompressionSpring) => &["Type of Strength Calculation"],
        Planned::Asm(AsmPlanned::VBelts | AsmPlanned::SyncBelts | AsmPlanned::RollerChains) => {
            super::belt_window::ROWS_LATER
        }
        Planned::Asm(AsmPlanned::BeamColumn) => super::beam_window::ROWS_LATER,
        _ => &[],
    };
    if let Some(why) = super::spring_window::row_off(d, label) {
        return Some(why);
    }
    if let Some(why) = super::gear_window::rack_off(d, label) {
        return Some(why);
    }
    later
        .contains(&label)
        .then_some("Interface only: the logic comes later (spec 6.2-design-calculators §3.7)")
}

/// Whether Spur Gears' Design Guide computes row `label` of tab `ti` (the
/// field is shown, greyed: the result is in the Results).
pub(super) fn guide_computes(d: &PartDialog, ti: usize, label: &str) -> bool {
    is_spur(d)
        && ti == 0
        && !super::gear_window::is_rack(d)
        && match d.index(0, "Design Guide") {
            0 => label == "Module",
            1 => label.starts_with("Number of Teeth"),
            2 => label == "Center Distance",
            _ => label.starts_with("Unit Correction"),
        }
}

/// The pair from the Design page.
pub(super) fn pair_of(d: &PartDialog) -> GearPair {
    let n = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    let teeth = |l: &str, def: f64| n(l, def).round().max(1.0) as u32;
    let mut p = GearPair {
        module: n("Module", 2.0),
        pressure_angle: n("Pressure Angle", 20.0).to_radians(),
        helix: n("Helix Angle", 0.0).to_radians(),
        teeth: [
            teeth("Number of Teeth 1", 20.0),
            teeth("Number of Teeth 2", 40.0),
        ],
        shift: [n("Unit Correction 1", 0.0), n("Unit Correction 2", 0.0)],
        face: [n("Facewidth 1", 20.0), n("Facewidth 2", 20.0)],
        ..GearPair::default()
    };
    // The Design Guide: which value follows from the others (the centre
    // distance is the input of Module, Number of Teeth and Total Unit
    // Correction; Center Distance follows from module and teeth).
    if super::gear_window::is_rack(d) {
        // Rack and pinion: the pinion's values as typed.
        return p;
    }
    let a = n("Center Distance", 60.0);
    let share = |p: &mut GearPair| {
        if let Ok(sum) = p.shift_sum_for(a) {
            // Shared in proportion to the teeth.
            let [z1, z2] = p.teeth.map(f64::from);
            p.shift = [sum * z2 / (z1 + z2), sum * z1 / (z1 + z2)];
        }
    };
    match d.index(0, "Design Guide") {
        0 => {
            if let Ok(m) = p.module_for(a) {
                p.module = m;
            }
        }
        1 => {
            if let Ok(t) = p.teeth_for(a, n("Desired Gear Ratio", 2.0)) {
                p.teeth = t;
                share(&mut p);
            }
        }
        3 => share(&mut p),
        _ => {}
    }
    p
}

/// A generator's results as lines (GUI-free values, drawn by [`draw_lines`]
/// and saved by `calc_records` as a `design::record::Revision`).
#[derive(Clone, Debug, Default)]
pub(super) struct Lines {
    /// The results, each with its formula and numbers and its check state.
    pub rows: Vec<ResultRow>,
    /// Warnings of the calculation.
    pub warnings: Vec<String>,
    /// The error that stopped it.
    pub error: Option<String>,
    /// The method in one line (under the results).
    pub note: &'static str,
}

impl Lines {
    pub(super) fn row(
        &mut self,
        label: impl Into<String>,
        value: impl Into<String>,
    ) -> &mut ResultRow {
        self.rows.push(ResultRow::new(label, value));
        let k = self.rows.len() - 1;
        &mut self.rows[k]
    }
}

/// The lines of panel `d`'s generator (None: it does not calculate).
pub(super) fn lines_of(d: &PartDialog) -> Option<Lines> {
    if is_spur(d) {
        Some(gear_lines(d))
    } else if is_key(d) {
        Some(key_lines(d))
    } else if is_bearing(d) {
        Some(bearing_lines(d))
    } else if is_spring(d) {
        Some(spring_lines(d))
    } else if super::gear_more::is_bevel(d) {
        Some(super::gear_more::bevel_lines(d))
    } else if super::gear_more::is_worm(d) {
        Some(super::gear_more::worm_lines(d))
    } else {
        super::belt_window::which_of(d)
            .map(|w| super::belt_window::lines(w, d))
            .or_else(|| super::cam_window::lines_of(d))
            .or_else(|| super::pin_window::lines_of(d))
            .or_else(|| super::beam_window::lines_of(d))
            .or_else(|| super::bolted_calc::lines_of(d))
            .or_else(|| super::calc_window::lines_of(d))
    }
}

/// Draws `l` as the Calculate row: `label: value` lines explained on hover,
/// checks in their colours, the warnings, the error and the method's note.
pub(super) fn draw_lines(ui: &mut egui::Ui, generator: &str, l: &Lines) {
    plabel(ui, "Results");
    ui.vertical(|ui| {
        fit(ui);
        lines_body(ui, generator, l);
    });
    ui.end_row();
}

/// The lines themselves (the window's Results pane has no label column).
fn lines_body(ui: &mut egui::Ui, generator: &str, l: &Lines) {
    {
        wrap(ui);
        let tok = super::theme::tokens();
        let units = super::calc_records::units(ui.ctx());
        for r in &l.rows {
            // Shown in the interface's language; records keep the English.
            let value = crate::design::record::convert_text(&r.value, units);
            let text = RichText::new(format!(
                "{}: {}",
                super::i18n::tr(&r.label),
                super::i18n::tr_value(&value)
            ));
            let text = match r.status {
                Status::Ok => text.color(tok.ok),
                Status::Fail => text.color(tok.error),
                Status::Warning => text.color(tok.warning),
                Status::Info => text,
            };
            let f = (!r.formula.is_empty()).then_some(r.formula.as_str());
            result_row(ui, generator, &r.label, text, f);
        }
        for w in &l.warnings {
            ui.colored_label(tok.warning, super::i18n::tr_value(w));
        }
        if let Some(e) = &l.error {
            ui.colored_label(tok.error, super::i18n::tr_value(e));
        }
        if !l.note.is_empty() {
            ui.label(RichText::new(super::i18n::tr(l.note)).weak().small());
        }
    }
}

/// Spur Gears' Calculate row: geometry, loads, bending stress and life.
pub(super) fn gear_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    draw_lines(ui, crate::design::explain::GEARS, &gear_lines(d));
}

/// Spur Gears' results.
fn gear_lines(d: &PartDialog) -> Lines {
    if super::gear_window::is_rack(d) {
        return super::gear_window::rack_lines(d);
    }
    let mut l = Lines {
        note: "J from the tooth laid out by its rack (Lewis parabola, Dolan and Broghamer), \
               Kv of RP-1152 Fig. 25",
        ..Lines::default()
    };
    let pair = pair_of(d);
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let g = match pair.geometry() {
        Ok(g) => g,
        Err(e) => {
            l.error = Some(format!("Spur Gears: {e}"));
            return l;
        }
    };
    let f2 = |a: [f64; 2]| format!("{:.3} / {:.3} mm", a[0], a[1]);
    l.row(
        "Module",
        format!(
            "{:.4} mm, teeth {} / {}",
            pair.module, pair.teeth[0], pair.teeth[1]
        ),
    );
    l.row("Center Distance", format!("{:.3} mm", g.center_distance));
    l.row("Pitch Diameter", f2(g.pitch)).formula = format!(
        "d = m·z / cos β = {}·{} / cos {:.1}° = {:.3} mm",
        num(pair.module),
        pair.teeth[0],
        pair.helix.to_degrees(),
        g.pitch[0]
    );
    l.row("Outside Diameter", f2(g.tip));
    l.row("Root Diameter", f2(g.root));
    l.row("Base Circle Diameter", f2(g.base));
    l.row(
        "Unit Corrections",
        format!("{:.4} / {:.4}", pair.shift[0], pair.shift[1]),
    );
    l.row(
        "Operating Pressure Angle",
        format!("{:.3}°", g.working_pressure_angle.to_degrees()),
    );
    l.row("Contact Ratio", format!("{:.3}", g.contact_ratio));
    l.row("Overlap Ratio", format!("{:.3}", g.overlap_ratio));
    let power = n("Power (kW)", 10.0) * 1000.0;
    let rpm = n("Speed (rpm)", 1500.0);
    if power > 0.0 && rpm > 0.0 {
        let t = gear::torque_from_power(power, rpm);
        let (wt, wn) = gear::tooth_loads(&g, t);
        l.row("Torque (gear 1)", format!("{:.2} N·m", t / 1000.0))
            .formula = format!(
            "T = 9549·P / n = 9549·{:.3} / {rpm:.0} = {:.2} N·m",
            power / 1000.0,
            t / 1000.0
        );
        l.row("Tangential Force", format!("{wt:.1} N")).formula =
            format!("Wt = 2·T / d1 = 2·{:.0} / {:.3} = {wt:.1} N", t, g.pitch[0]);
        // Kv from the pitch-line speed and the accuracy level (Fig. 25).
        let level = n("Accuracy Level (AGMA)", 8.0).round().clamp(3.0, 11.0) as u32;
        let v = gear::pitch_line_velocity(g.pitch[0], rpm);
        let kv = gear::dynamic_factor(level, v);
        l.row(
            "Pitch-Line Velocity",
            format!("{v:.2} m/s, Kv {kv:.3} (level {level}, Fig. 25)"),
        );
        let tip = d.check(1, "Load at the Tip");
        let allowed = n("Allowable Bending Stress (MPa)", 250.0);
        for k in 0..2 {
            // J laid out from the tooth (spur), typed for helical gears.
            let j = match gear::geometry_factor(&pair, &g, k, tip) {
                Ok(f) => f.j,
                Err(_) => n("Geometry Factor J (helical)", 0.35),
            };
            let f = BendingFactors {
                j,
                ka: n("Application Factor Ka", 1.0),
                km: n("Load Distribution Factor Km", 1.3),
                kv,
            };
            let sb = bending_stress(wt, pair.face[k], pair.module, &f);
            let need = n("Minimal Safety Factor (bending)", 1.5);
            let fs = allowed / sb;
            let r = l.row(
                format!("Gear {} Bending Stress (eq. 53)", k + 1),
                format!(
                    "J {j:.3}, {sb:.1} MPa, safety {fs:.2} {} {need:.2}",
                    if fs >= need { "≥" } else { "< (too weak)" }
                ),
            );
            r.status = if fs >= need { Status::Ok } else { Status::Fail };
            r.formula = format!(
                "σb = Wt·Ka·Ks·Km / (Kv·b·m·J) = {wt:.1}·{}·{:.3}·{} / ({kv:.3}·{}·{}·{j:.3}) = {sb:.1} MPa",
                f.ka,
                gear::size_factor(pair.module),
                f.km,
                pair.face[k],
                num(pair.module)
            );
        }
        let helical = pair.helix.abs() > 1e-9 && g.overlap_ratio > 2.0;
        let face = pair.face[0].min(pair.face[1]);
        match tooth_life(&g, &pair, wn, face, helical) {
            Ok(life) => {
                let factor = n("Life Factor (material)", 1.0);
                let rel = (n("Reliability (%)", 90.0) / 100.0).clamp(0.01, 0.99999);
                let t10 = life.t10 * factor;
                let g10 = gear::gear_life(t10, pair.teeth[0]);
                let hours = |cycles_m: f64| cycles_m * 1e6 / rpm / 60.0;
                l.row(
                    "Tooth Life L10",
                    format!("{t10:.4e} million cycles, {:.0} h", hours(t10)),
                );
                let life_h = hours(life_at(g10, rel, GEAR_WEIBULL));
                let need_h = n("Required Life (h)", 10000.0);
                l.row(
                    "Gear 1 Life (eq. 67, 70)",
                    format!(
                        "{life_h:.0} h at {:.2} % {} {need_h:.0} h required",
                        rel * 100.0,
                        if life_h >= need_h {
                            "≥"
                        } else {
                            "< (too short)"
                        }
                    ),
                )
                .status = if life_h >= need_h {
                    Status::Ok
                } else {
                    Status::Fail
                };
            }
            Err(e) => {
                l.row("Surface Life", e);
            }
        }
    }
    l.warnings = g.warnings.iter().map(|w| format!("Warning: {w}")).collect();
    l
}

/// Key's Calculate row: the DIN 6885 size and the check.
pub(super) fn key_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    draw_lines(ui, crate::design::explain::KEY, &key_lines(d));
}

/// Key's results.
fn key_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Kimball & Barr, Elements of Machine Design, §69",
        ..Lines::default()
    };
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let dia = n("Shaft Diameter", 40.0);
    let ends = if d.index(0, "Groove") == 1 {
        Ends::Square
    } else {
        Ends::Rounded
    };
    let keys = d.num(0, "Number of Keys").unwrap_or(1.0).round().max(1.0) as u32;
    let k = match key::size_for(dia) {
        Ok(k) => k,
        Err(e) => {
            l.error = Some(format!("Key: {e}"));
            return l;
        }
    };
    let t = n("Torque (N·m)", 100.0) * 1000.0;
    let len = n("Key Length", 50.0);
    let (ts, tp) = (
        n("Allowed Shear (MPa)", 80.0),
        n("Allowed Pressure (MPa)", 150.0),
    );
    l.row(
        "Key (DIN 6885 A)",
        format!(
            "{} × {}, shaft groove {} deep, hub groove {} deep",
            k.b, k.h, k.t1, k.t2
        ),
    );
    match key::check(&k, dia, len, ends, keys, t, ts, tp) {
        Ok(c) => {
            l.row("Force at the shaft", format!("{:.0} N", c.force))
                .formula = format!("F = 2·T / d = 2·{t:.0} / {dia} = {:.0} N", c.force);
            l.row("Bearing length", format!("{:.1} mm", c.bearing_length));
            let lt = c.bearing_length;
            let st = |s: f64| if s >= 1.0 { Status::Ok } else { Status::Fail };
            let r = l.row(
                "Shear (eq. 1)",
                format!("{:.1} MPa, safety {:.2}", c.shear, c.shear_safety),
            );
            r.status = st(c.shear_safety);
            r.formula = format!(
                "τ = F / (b·lt) = {:.0} / ({}·{lt:.1}) = {:.1} MPa (per key share)",
                c.force, k.b, c.shear
            );
            let r = l.row(
                "Pressure (eq. 3)",
                format!("{:.1} MPa, safety {:.2}", c.pressure, c.pressure_safety),
            );
            r.status = st(c.pressure_safety);
            r.formula = format!(
                "p = F / ((h − t1)·lt) = {:.0} / (({} − {})·{lt:.1}) = {:.1} MPa (per key share)",
                c.force, k.h, k.t1, c.pressure
            );
            let hub = n("Allowed Pressure Hub (MPa)", 100.0);
            let hs = c.hub_safety(hub);
            let r = l.row(
                "Hub pressure",
                format!("{:.1} MPa against {hub} MPa, safety {hs:.2}", c.pressure),
            );
            r.status = st(hs);
            r.formula = format!(
                "the same p on the hub's groove wall: safety = pH,all / p = {hub} / {:.1} = {hs:.2}",
                c.pressure
            );
            if let Some(min) = key::shortest_length(&k, dia, ends, keys, t, tp.min(hub)) {
                l.row(
                    "Shortest standard length",
                    format!("{min} mm (for the pressure)"),
                );
            }
        }
        Err(e) => l.error = Some(format!("Key: {e}")),
    }
    l
}

/// The Bearing panel's Calculate row: equivalent load, L10 and the adjusted life.
pub(super) fn bearing_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    draw_lines(ui, crate::design::explain::BEARING, &bearing_lines(d));
}

/// The Bearing's results.
fn bearing_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Hamrock and Anderson, Rolling-Element Bearings, NASA RP-1105, §12",
        ..Lines::default()
    };
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let kind = if d.index(1, "Bearing Type") == 1 {
        bearing::Kind::Roller
    } else {
        bearing::Kind::Ball
    };
    let need = n("Required Life (h)", 10000.0);
    let extra = n("Factor of Additional Forces", 1.0);
    match bearing::check(
        n("Radial Load (N)", 2000.0) * extra,
        n("Axial Load (N)", 0.0) * extra,
        n("Radial Factor X", 1.0),
        n("Axial Factor Y", 0.0),
        n("Basic Dynamic Load Rating C (N)", 14000.0),
        n("Speed (rpm)", 1500.0),
        kind,
        n("Life Adjustment Factors (D·E·F·G·H)", 1.0),
        n("Required Reliability (%)", 90.0) / 100.0,
        need,
    ) {
        Ok(b) => {
            let m = kind.exponent();
            l.row("Equivalent Load Fe", format!("{:.1} N", b.fe))
                .formula = format!(
                "Fe = X·Fr + Y·Fa = {}·{} + {}·{} = {:.1} N (loads × {extra})",
                n("Radial Factor X", 1.0),
                n("Radial Load (N)", 2000.0) * extra,
                n("Axial Factor Y", 0.0),
                n("Axial Load (N)", 0.0) * extra,
                b.fe
            );
            l.row(
                "Basic Life L10",
                format!("{:.2} million revolutions, {:.0} h", b.l10, b.l10_hours),
            )
            .formula = format!(
                "L10 = (C / Fe)^m = ({} / {:.1})^{m:.3} = {:.2} million revolutions",
                n("Basic Dynamic Load Rating C (N)", 14000.0),
                b.fe,
                b.l10
            );
            l.row("Required C", format!("{:.0} N", b.required_c));
            l.row(
                "Adjusted life",
                format!(
                    "{:.0} h at the reliability (required {need:.0} h)",
                    b.adjusted_hours
                ),
            )
            .status = if b.adjusted_hours >= need {
                Status::Ok
            } else {
                Status::Fail
            };
        }
        Err(e) => l.error = Some(format!("Bearing: {e}")),
    }
    if let Some(c) = &d.bearing.seat {
        for (name, text, ok) in &c.rows {
            l.row(*name, text.clone()).status = if *ok { Status::Ok } else { Status::Fail };
        }
        l.warnings.extend(c.warnings.iter().cloned());
    }
    if d.bearing.no_od {
        l.warnings.push(
            "no bearing of the library has the housing bore's outside diameter; every size is listed"
                .into(),
        );
    }
    l
}

/// A spring panel's Calculate row: rate, deflection, stress and lengths.
pub(super) fn spring_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    let g = super::explain::generator_of(d).unwrap_or(crate::design::explain::SPRING);
    draw_lines(ui, g, &spring_lines(d));
}

/// The spring's results.
fn spring_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Kimball and Barr, Elements of Machine Design, §43 (torsion of the wire, no \
               curvature correction); allowed stress by eq. 12 unless typed",
        ..Lines::default()
    };
    if let Some(other) = super::spring_window::lines(d) {
        return other;
    }
    let n1 = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let s = spring_of(d);
    let model = model_of(d);
    if let Err(e) = model.validate() {
        l.error = Some(format!("Compression Spring: {e}"));
        return l;
    }
    let wire = s.wire;
    let pitch = model.pitch().unwrap_or(0.0);
    let solid = model.solid_length();
    let travel = model.free_length - solid;
    let p = n1("Working Load (N)", 100.0);
    let typed = n1("Allowed Stress (MPa)", 0.0);
    let allowed = if typed > 0.0 {
        typed
    } else {
        spring::safe_stress(wire)
    };
    let defl = s.deflection(p);
    let stress = s.stress(p);
    let (dd, dm) = (s.wire, s.mean_diameter);
    l.row("Rate", format!("{:.3} N/mm", s.rate())).formula = format!(
        "k = d⁴·G / (8·D³·n) = {dd}⁴·{} / (8·{dm}³·{}) = {:.3} N/mm",
        s.g,
        s.active,
        s.rate()
    );
    l.row("Deflection (eq. 2)", format!("{defl:.3} mm")).formula =
        format!("δ = P / k = {p} / {:.3} = {defl:.3} mm", s.rate());
    l.row("Working Length", format!("{:.3} mm", s.free_length - defl));
    l.row("Solid Length", format!("{solid:.3} mm")).formula = format!(
        "Ls = d·(nt + 1 − ground ends / 2) = {dd}·({} + 1 − {}) = {solid:.3} mm",
        model.total_coils(),
        model.ends.iter().filter(|e| e.kind.ground()).count() as f64 / 2.0,
    );
    l.row(
        "Pitch",
        format!("{pitch:.3} mm, {} coils in all", model.total_coils()),
    )
    .formula =
        format!("L0 = z0 + Σ closed·d + Σ transition·(d + t)/2 + n·t + z1 → t = {pitch:.3} mm");
    l.row("Stress (eq. 4)", format!("{stress:.1} MPa")).formula =
        format!("p = 8·P·D / (π·d³) = 8·{p}·{dm} / (π·{dd}³) = {stress:.1} MPa");
    l.row(
        "Deflection at the Allowed Stress (eq. 7)",
        format!("{:.3} mm", s.deflection_at_stress(allowed)),
    );
    spring_extra(d, &s, &model, &mut l);
    let ok = stress <= allowed && defl <= travel;
    let why = if defl > travel {
        "the spring goes solid before the load".to_owned()
    } else {
        format!("stress {stress:.0} of {allowed:.0} MPa allowed")
    };
    l.row("Check", why).status = if ok { Status::Ok } else { Status::Fail };
    l
}

/// Keeps a cell inside the Properties panel.
fn fit(ui: &mut egui::Ui) {
    super::bolted::fit_cell(ui);
}

/// Wraps the text of a cell of results.
fn wrap(ui: &mut egui::Ui) {
    ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
}

impl super::CadCraftApp {
    /// Spur Gears OK: each gear whose model is Component becomes a part (its
    /// teeth extruded, a bore the size of its picked cylinder) placed on its
    /// axis; without picks gear 1 stands at the origin and gear 2 beside it
    /// at the centre distance, turned half a pitch so the teeth mesh. The
    /// teeth are built on a worker (`generator_job`); one Undo step when they
    /// are placed; nothing is made on an error (rule 5). Returns false: the
    /// job closes the panel.
    pub(super) fn gear_ok(&mut self, d: &PartDialog) -> bool {
        let r = if d.element_edit.is_empty() {
            self.gear_make(d)
        } else {
            self.gear_rebuild(d)
        };
        if let Err(e) = r {
            self.file_status = Some(Err(format!("Spur Gears: {e}")));
        }
        false
    }

    fn gear_make(&mut self, d: &PartDialog) -> Result<(), String> {
        let layout = self.gear_layout(d)?;
        let mut todo: Vec<Recipe> = Vec::new();
        let mut rest = Vec::new();
        for (k, place, bore, rack) in layout.items.clone() {
            let mut element = crate::design::Element {
                command: GEAR_ID.into(),
                index: k,
                values: d.values(),
                ..Default::default()
            };
            element.extra.insert("bore".into(), bore);
            // The teeth are extruded on the worker (the builder runs the kernel).
            let l = layout.clone();
            todo.push(Box::new(move || {
                let mut part = super::gear_window::build_part(&l, k, bore, rack.as_ref())?;
                part.element = Some(element);
                regenerated(part)
            }));
            rest.push((place, k, None));
        }
        // Feature: the teeth cut into a copy of the picked part (of this
        // file, inside a subassembly or in a linked file).
        for f in layout.features.clone() {
            let mut part = (*f.part).clone();
            let (pair, g) = (layout.pair, layout.geometry.clone());
            let n = f.k + 1;
            let (local, k, radius) = (f.local, f.k, f.radius);
            todo.push(Box::new(move || {
                gear_parts::cut_gear_teeth(&mut part, &local, &pair, &g, k, radius)
                    .map_err(|e| format!("gear {n} as a feature: {e} (Flip {n} turns its side)"))?;
                Ok(part)
            }));
            rest.push((f.local, f.k, Some(f)));
        }
        self.generator_job(
            "Spur Gears",
            d,
            move || build_all(todo),
            move |app, d, built| {
                let parts = built
                    .into_iter()
                    .zip(rest)
                    .map(|(p, (t, k, f))| (p, t, k, f))
                    .collect();
                app.gear_place(d, parts)
            },
        );
        Ok(())
    }

    /// The rest of Spur Gears' OK once the gears are built: placed where the
    /// layout put them (gear 2 turned to mesh), seated, the pair's motion
    /// link (a rack: held by three planes, its slide linked to the pinion's
    /// turn). One Undo step.
    fn gear_place(&mut self, d: &PartDialog, parts: Vec<GearBuilt>) -> Result<String, String> {
        let layout = self.gear_layout(d)?;
        let (pair, g) = (layout.pair, layout.geometry.clone());
        let rack = super::gear_window::is_rack(d);
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let mut occs = Vec::new();
        let mut mates: [Option<u32>; 2] = [None, None];
        let mut rack_slide = None;
        let mut cut = 0;
        // Nothing picked for either gear: both sit on one free carrier, so
        // the pair moves as one and meshes as it turns.
        let free_pair = !rack
            && parts.len() == 2
            && parts.iter().all(|p| p.3.is_none())
            && nothing_picked(d, &super::gear_window::GEAR_KEYS);
        let carrier = if free_pair {
            let places: Vec<Transform3> = parts.iter().map(|p| p.1).collect();
            Some(elements::carrier_seats(&mut trial, asm_id, "Spur Gears Carrier", &places)?.1)
        } else {
            None
        };
        let mut lk = (*self.linked()).clone();
        let mut made_mates = 0;
        for (i, (part, place, k, feature)) in parts.into_iter().enumerate() {
            if let Some(f) = feature {
                // The teeth cut into the picked part; the Mate its turn is
                // read by drives the pair's link.
                crate::assembly::generated::put_part(&mut trial, &mut lk, f.component, part)?;
                let (m, made) = elements::with_linked(std::rc::Rc::new(lk.clone()), || {
                    elements::existing_axis(&mut trial, asm_id, &f.pick, &f.place)
                })?;
                mates[k.min(1)] = Some(m);
                made_mates += usize::from(made);
                cut += 1;
                continue;
            }
            let name = if rack && k == 1 {
                "Rack".to_owned()
            } else {
                format!("Spur Gear {}", k + 1)
            };
            let occ = self.place_generated(&mut trial, part, &name, place)?;
            if rack && k == 1 {
                rack_slide = Some(elements::rack_seat(&mut trial, asm_id, occ, &place)?);
            } else if let Some((z, xy)) = carrier.as_ref().and_then(|c| c.get(i)).cloned() {
                let mut a = asm_copy(&trial, asm_id)?;
                let seat = elements::seat(&trial, &mut a, occ, z, xy)?;
                put_asm(&mut trial, asm_id, a);
                mates[k.min(1)] = Some(seat.axis);
            } else {
                let keys = super::gear_window::GEAR_KEYS[k];
                let seat = seat_on(&mut trial, asm_id, d, occ, keys.0, keys.1, &place)?;
                mates[k.min(1)] = Some(seat.axis);
            }
            occs.push(occ);
        }
        // Existing: the picked part is the gear; nothing is made for it.
        let mut stand = 0;
        for f in &layout.existing {
            let (m, made) = elements::with_linked(std::rc::Rc::new(lk.clone()), || {
                elements::existing_axis(&mut trial, asm_id, &f.pick, &f.place)
            })?;
            mates[f.k.min(1)] = Some(m);
            made_mates += usize::from(made);
            stand += 1;
        }
        if let [Some(m1), Some(m2)] = mates
            && !rack
        {
            let mut a = asm_copy(&trial, asm_id)?;
            elements::gear_link(&trial, &mut a, m1, m2, pair.teeth)?;
            put_asm(&mut trial, asm_id, a);
        }
        if let (Some(m1), Some(slide)) = (mates[0], rack_slide) {
            let mut a = asm_copy(&trial, asm_id)?;
            let r = g.pitch[0] / 2.0;
            elements::rack_link(&trial, &mut a, m1, slide, r)?;
            put_asm(&mut trial, asm_id, a);
        }
        self.history.break_coalescing();
        self.checkpoint("Spur Gears");
        self.project = trial;
        self.history.break_coalescing();
        self.asm.libs.forget_linked();
        self.note_linked_bases();
        self.asm_solve(None);
        self.asm.sel = occs.clone();
        self.asm.sub.clear();
        self.scene_dirty = true;
        let mut text = if rack {
            format!(
                "Spur Gears: {} placed, rack and pinion, {:.3} mm of rack per turn",
                occs.len(),
                std::f64::consts::PI * g.pitch[0]
            )
        } else {
            format!(
                "Spur Gears: {} placed, centre distance {:.3} mm",
                occs.len(),
                g.center_distance
            )
        };
        if occs.len() + cut + stand == 2 && !rack {
            text.push_str(&format!(", ratio {} : {}", pair.teeth[0], pair.teeth[1]));
        }
        if cut > 0 {
            text.push_str(&format!(", {cut} cut as a feature"));
        }
        if stand > 0 {
            text.push_str(&format!(", {stand} existing"));
        }
        if made_mates > 0 {
            text.push_str(
                " (an existing part's axis was held on a coordinate system to turn by the link)",
            );
        }
        if occs.len() + cut + stand == 0 {
            text = "Spur Gears: calculation only (No Model: nothing placed, no BOM row)".into();
        }
        if let Some(w) = layout.warning {
            text.push_str(&format!(" (Warning: {w})"));
        }
        Ok(text)
    }

    /// Edit Spur Gears' OK: each edited gear's part rebuilt from the panel
    /// (its document, name and occurrences stay); a gear seated on a
    /// coordinate system of the assembly moves to the new centre distance,
    /// turned to mesh, and the pair's motion link takes the new ratio. One
    /// Undo step.
    fn gear_rebuild(&mut self, d: &PartDialog) -> Result<(), String> {
        let (pair, g) = super::gear_window::calc_pair(d)?;
        let rack = super::gear_window::is_rack(d);
        let mut todo = Vec::new();
        for &(_, doc) in &d.element_edit {
            let old = element_in(&self.project, doc).ok_or("the gear's part no longer exists")?;
            let k = old.index.min(1);
            let was_rack = old
                .values
                .iter()
                .any(|v| v.label == "Gear 2 Type" && v.index == Some(1));
            if was_rack != rack {
                return Err(
                    "Gear 2 Type cannot change in Edit: delete the gears and generate them again"
                        .into(),
                );
            }
            if rack && k == 1 {
                let s = super::gear_window::rack_shape(d, &pair_of(d));
                let element = crate::design::Element {
                    values: d.values(),
                    ..old
                };
                todo.push(Box::new(move || {
                    let mut part = gear_parts::rack_part(&s)?;
                    part.element = Some(element);
                    regenerated(part)
                }) as Recipe);
                continue;
            }
            let bore = old.extra.get("bore").copied().unwrap_or(0.0);
            let hub = match (old.extra.get("hub_b"), old.extra.get("hub_t2")) {
                (Some(&b), Some(&t)) => Some((b, t)),
                _ => None,
            };
            let element = crate::design::Element {
                values: d.values(),
                ..old
            };
            let gg = g.clone();
            todo.push(Box::new(move || {
                let mut part = gear_parts::gear_part_keyed(&pair, &gg, k, bore, hub)?;
                part.element = Some(element);
                regenerated(part)
            }) as Recipe);
        }
        self.generator_job("Spur Gears", d, move || build_all(todo), Self::gear_replace);
        Ok(())
    }

    /// The rest of Edit Spur Gears' OK once the gears are rebuilt (`parts`
    /// in the order of `d.element_edit`). One Undo step.
    fn gear_replace(&mut self, d: &PartDialog, parts: Vec<PartDocument>) -> Result<String, String> {
        let (pair, g) = super::gear_window::calc_pair(d)?;
        if super::gear_window::is_rack(d) {
            return self.rack_replace(d, parts, &pair);
        }
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let mut by_index: [Option<u32>; 2] = [None, None];
        for (&(occ, doc), part) in d.element_edit.iter().zip(parts) {
            let k = part.element.as_ref().map_or(0, |e| e.index.min(1));
            if let Some(x) = trial.document_mut(doc) {
                x.data = DocumentData::Part(part);
            }
            by_index[k] = Some(occ);
        }
        if let [Some(o1), Some(o2)] = by_index {
            let a = asm_copy(&trial, asm_id)?;
            let t1 = a.find(o1).ok_or("gear 1 is gone")?.transform;
            let t2 = a.find(o2).ok_or("gear 2 is gone")?.transform;
            let m2 = elements::axis_mate(&a, o2);
            if let Some((seat, ucs)) = m2.and_then(|m| elements::seat_ucs(&trial, &a, m)) {
                // Along the old centre line, at the new distance.
                let (c1, c2) = (t1 * Point3::origin(), t2 * Point3::origin());
                let dir = (c2 - c1)
                    .try_normalize(1e-12)
                    .unwrap_or_else(|| t1 * Vector3::x());
                let mut t = t2;
                t.translation.vector = (c1 + dir * g.center_distance).coords;
                let t = elements::mesh_turn(&t1, &t, pair.teeth);
                elements::move_seat_ucs(&mut trial, asm_id, seat, &ucs, &t)?;
                let mut a = asm_copy(&trial, asm_id)?;
                if let Some(o) = a.find_mut(o2) {
                    o.transform = t;
                }
                put_asm(&mut trial, asm_id, a);
            }
            // The link takes the new ratio, meshing where the gears stand.
            let mut a = asm_copy(&trial, asm_id)?;
            let (m1, m2) = (elements::axis_mate(&a, o1), elements::axis_mate(&a, o2));
            if let (Some(m1), Some(m2)) = (m1, m2) {
                a.motion
                    .links
                    .retain(|l| !(l.driver == m1 && l.driven == m2));
                for c in [m1, m2] {
                    if let Some(c) = a.constraint_mut(c) {
                        c.locked = false;
                    }
                }
                elements::gear_link(&trial, &mut a, m1, m2, pair.teeth)?;
            }
            put_asm(&mut trial, asm_id, a);
        }
        self.history.break_coalescing();
        self.checkpoint("Edit Spur Gears");
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = d.element_edit.iter().map(|e| e.0).collect();
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(format!(
            "Spur Gears: rebuilt, centre distance {:.3} mm",
            g.center_distance
        ))
    }

    /// The generated element occurrence `occ` of the active assembly places
    /// (a part of this file made by a planned-panel generator): its document
    /// and stored input.
    pub(super) fn element_of(&self, occ: u32) -> Option<(DocumentId, crate::design::Element)> {
        let a = self.assembly()?;
        let o = a.find(occ)?;
        if o.component.library.is_some() {
            return None;
        }
        let doc = o.component.base().document;
        let e = element_in(&self.project, doc)?;
        // A carrier of free gears holds no input of its own.
        (e.command != elements::CARRIER).then_some((doc, e))
    }

    /// The first of `ids` when every one is a part the same generator made
    /// (one element, or the gears one OK placed and selected together).
    pub(super) fn element_set(&self, ids: &[u32]) -> Option<u32> {
        let first = *ids.first()?;
        let (_, e) = self.element_of(first)?;
        ids.iter()
            .all(|&i| {
                self.element_of(i)
                    .is_some_and(|(_, x)| x.command == e.command)
            })
            .then_some(first)
    }

    /// The right-click menu's label to edit a generated element (Inventor:
    /// Edit using Design Accelerator): `Edit <generator>...` for every
    /// generator whose OK can rebuild what it made.
    pub(super) fn element_menu_label(&self, occ: u32) -> Option<String> {
        let (_, e) = self.element_of(occ)?;
        let kind = editable(&e.command)?;
        Some(format!("Edit {}...", Planned::Asm(kind).title()))
    }

    /// Edit using the generator (Inventor: Edit using Design Accelerator): the
    /// generator's panel opens on the element's stored values; a gear brings
    /// its partner (the other gear of its motion link) along.
    pub(super) fn element_edit(&mut self, occ: u32) {
        let Some((doc, e)) = self.element_of(occ) else {
            return;
        };
        let Some(kind) = editable(&e.command) else {
            return;
        };
        let mut d = PartDialog::new(kind);
        d.set_values(&e.values);
        d.element_edit.push((occ, doc));
        if matches!(
            kind,
            AsmPlanned::SpurGear | AsmPlanned::BevelGear | AsmPlanned::WormGear
        ) && let Some(a) = self.assembly()
            && let Some(m) = elements::axis_mate(a, occ).or_else(|| elements::rack_slide(a, occ))
        {
            let other = a.motion.links.iter().find_map(|l| {
                if l.driver == m {
                    Some(l.driven)
                } else if l.driven == m {
                    Some(l.driver)
                } else {
                    None
                }
            });
            let partner = other
                .and_then(|c| a.constraint(c))
                .map(|c| c.a.occurrence())
                .filter(|&o| o != occ);
            if let Some(o) = partner
                && let Some((pdoc, pe)) = self.element_of(o)
                && pe.command == e.command
            {
                d.element_edit.push((o, pdoc));
            }
        }
        d.active = None;
        let occs: Vec<u32> = d.element_edit.iter().map(|e| e.0).collect();
        self.seat_picks(&mut d, &occs);
        self.belt_edit_picks(&mut d);
        // What no relationship tells (an Existing gear's or pulley's part, a
        // Feature's cylinder) comes from the run's kept picks.
        self.run_picks_for(&mut d, occ);
        if kind == AsmPlanned::SpurGear {
            super::gear_window::picks_seen(&mut d);
        } else {
            super::spring_window::picks_seen(&d);
        }
        self.part_planned = Some(d);
    }

    /// Edit: the selectors show what the element was seated on, read back from
    /// its relationships (its Z axis with the picked axis, its XY plane with
    /// the start plane). A hidden coordinate system of an element placed
    /// without picks shows nothing; a key's shaft is held by its frame, not by
    /// a pick, so only its start plane shows.
    pub(super) fn seat_picks(&self, d: &mut PartDialog, occs: &[u32]) {
        use crate::assembly::relation::OriginItem;
        let Some(a) = self.assembly() else {
            return;
        };
        let tools = a.features.as_ref().map(|f| f.occurrence);
        for &occ in occs {
            let (axis, start): (Option<&'static str>, &'static str) = match d.kind {
                Planned::Asm(AsmPlanned::SpurGear) => {
                    let k = self.element_of(occ).map_or(0, |(_, e)| e.index.min(1));
                    let (c, s) = super::gear_window::GEAR_KEYS[k];
                    (Some(c), s)
                }
                Planned::Asm(AsmPlanned::Bearing) => (Some("cyl"), "start"),
                Planned::Asm(AsmPlanned::Key) => (None, "start"),
                // Pulleys keep their shafts and plane through `belt_old_drive`.
                Planned::Asm(
                    AsmPlanned::VBelts | AsmPlanned::SyncBelts | AsmPlanned::RollerChains,
                ) => return,
                _ => (Some("axis"), "start"),
            };
            for (item, key) in [
                (OriginItem::ZAxis, axis),
                (OriginItem::XyPlane, Some(start)),
            ] {
                let Some(key) = key else { continue };
                let me = elements::origin(occ, item);
                let other = a.constraints.iter().find_map(|c| {
                    if c.a == me {
                        Some(c.b.clone())
                    } else if c.b == me {
                        Some(c.a.clone())
                    } else {
                        None
                    }
                });
                if let Some(g) =
                    other.filter(|g| g.occurrence() != occ && Some(g.occurrence()) != tools)
                {
                    let label = self.geom_label(&g);
                    d.set_ref(key, label, g);
                }
            }
        }
    }

    /// Key OK: the DIN 6885 key for the shaft (the picked cylinder, else the
    /// Shaft Diameter) placed in its groove: on the axis, its bottom at the
    /// groove's floor, from the start plane. The key and a hub's groove are
    /// built on a worker (`generator_job`); one Undo step when they are
    /// placed. Returns false: the job closes the panel.
    pub(super) fn key_ok(&mut self, d: &PartDialog) -> bool {
        let r = if d.element_edit.is_empty() {
            self.key_make(d)
        } else {
            self.key_rebuild(d)
        };
        if let Err(e) = r {
            self.file_status = Some(Err(format!("Key: {e}")));
        }
        false
    }

    fn key_make(&mut self, d: &PartDialog) -> Result<(), String> {
        let (mut place, radius) = self.axis_placement(d, "shaft", "start", false)?;
        let dia = radius.map_or_else(|| d.num(1, "Shaft Diameter").unwrap_or(40.0), |r| 2.0 * r);
        let k = key::size_for(dia)?;
        let l = d.num(1, "Key Length").unwrap_or(50.0);
        let ends = key_ends(d);
        let keys = key_count(d);
        let mut element = crate::design::Element {
            command: KEY_ID.into(),
            values: d.values(),
            ..Default::default()
        };
        element.extra.insert("dia".into(), dia);
        // The key's X along the shaft part's X (inside a subassembly too): a
        // generated shaft's keyway lies on its +X side.
        if let Some(r) = d
            .refs
            .get("shaft")
            .and_then(|v| v.first())
            .filter(|r| r.occurrence() != ASSEMBLY)
            && let Some(a) = self.assembly()
            && let Some(o) = a.find(r.occurrence())
        {
            let x_ref = crate::assembly::GeomRef::Origin {
                occurrence: r.occurrence(),
                sub: r.sub().to_vec(),
                item: crate::assembly::relation::OriginItem::XAxis,
            };
            if let Ok(g) = self.asm_local_in(a, &x_ref) {
                place = elements::align_x(&place, g.moved(&o.transform).direction());
            }
        }
        // Flip Key: the key and its groove run the other way from the start
        // plane (a half turn about the key's X keeps it on the groove's side).
        if d.check(0, "Flip Key") {
            place *= Transform3::new(Vector3::zeros(), Vector3::x() * std::f64::consts::PI);
        }
        // The hub's groove, built with the key (Hub Groove Option Create New).
        let hub = match d.refs.get("hub").and_then(|v| v.first()) {
            Some(h) if d.index(0, "Hub Groove Option") == 0 => {
                let hub_radius = self.axis_placement(d, "hub", "", false)?.1;
                Some(self.hub_groove_work(h, &k, place, hub_radius)?)
            }
            _ => None,
        };
        // The shaft's groove (Shaft Groove Option Create New): one per key,
        // cut into a copy of the picked shaft's part on the worker.
        let mut note = None;
        let shaft = match d.refs.get("shaft").and_then(|v| v.first()) {
            Some(s) if d.index(0, "Shaft Groove Option") == 0 && s.occurrence() != ASSEMBLY => {
                let r = radius.ok_or("pick the shaft's cylindrical face to cut its groove")?;
                let a = self.assembly().ok_or("no assembly is open")?;
                let linked = self.linked();
                let t = crate::assembly::generated::cut_target(&self.project, &linked, a, s)
                    .map_err(|e| format!("the shaft's groove: {e}"))?;
                let locals: Vec<Transform3> = (0..keys)
                    .map(|n| t.world.inverse() * place * key_turn(n))
                    .collect();
                Some((t.component, t.part, locals, r))
            }
            None if d.index(0, "Shaft Groove Option") == 0 => {
                note = Some("no shaft picked: the key is placed without a groove");
                None
            }
            _ => None,
        };
        let work_hub = hub.as_ref().map(|h| h.work.clone());
        let work_shaft = shaft.as_ref().map(|s| (s.1.clone(), s.2.clone(), s.3));
        let shaft_ref = shaft.map(|s| s.0);
        self.generator_job(
            "Parallel Key",
            d,
            move || {
                crate::part::progress::stage("the key");
                let mut part = crate::design::gear_model::key_part(&k, l, ends)?;
                part.element = Some(element);
                let mut built = vec![regenerated(part)?];
                if let Some(w) = work_hub {
                    crate::part::progress::stage("the hub groove");
                    built.push(w.build(&k)?);
                }
                if let Some((mut part, locals, r)) = work_shaft {
                    crate::part::progress::stage("the shaft groove");
                    for at in &locals {
                        crate::design::gear_model::cut_shaft_keyway(
                            &mut part, at, r, k.b, k.t1, l, ends,
                        )
                        .map_err(|e| format!("the shaft's groove: {e}"))?;
                    }
                    built.push(part);
                }
                Ok(built)
            },
            move |app, d, built| {
                let mut text = app.key_place(d, built, place, dia, k, l, hub, shaft_ref)?;
                if let Some(n) = note {
                    text.push_str(&format!(" (Note: {n})"));
                }
                Ok(text)
            },
        );
        Ok(())
    }

    /// The rest of Key's OK once the key (and the hub's grooved part) are
    /// built: the keys placed and held in the shaft's frame, the hub's part
    /// replaced. One Undo step.
    #[allow(clippy::too_many_arguments)]
    fn key_place(
        &mut self,
        d: &PartDialog,
        built: Vec<PartDocument>,
        place: Transform3,
        dia: f64,
        k: key::KeySize,
        l: f64,
        hub: Option<HubGroove>,
        shaft: Option<crate::document::DocRef>,
    ) -> Result<String, String> {
        let mut built = built.into_iter();
        let part = built.next().ok_or("the key was not built")?;
        let asm_id = self.part_id;
        let keys = key_count(d);
        let mut lk = (*self.linked()).clone();
        let shaft_ref = d.refs.get("shaft").and_then(|v| v.first()).cloned();
        let start_ref = d.refs.get("start").and_then(|v| v.first()).cloned();
        let shaft_occ = shaft_ref
            .as_ref()
            .map(|r| r.occurrence())
            .filter(|&o| o != ASSEMBLY);
        let mut trial = self.project.clone();
        let mut occs = Vec::new();
        for n in 0..keys {
            // A second key opposite the first.
            let turn = key_turn(n);
            let floor = Transform3::new(Vector3::new(dia / 2.0 - k.t1, 0.0, 0.0), Vector3::zeros());
            occs.push(self.place_generated(
                &mut trial,
                part.clone(),
                "Key",
                place * turn * floor,
            )?);
        }
        // Held in the shaft's frame, its start on the start plane.
        let mut notes = Vec::new();
        if let Some(shaft) = shaft_ref.clone().filter(|r| r.occurrence() != ASSEMBLY) {
            let start = match start_ref {
                Some(s) => s,
                None => elements::ucs_seat(&mut trial, asm_id, &place)?.1,
            };
            let mut a = asm_copy(&trial, asm_id)?;
            for &o in &occs {
                if elements::hold_key(&trial, &mut a, o, &shaft, start.clone())?.is_none() {
                    notes.push("the shaft's axis is not its own Z: the key is placed without relationships");
                    break;
                }
            }
            put_asm(&mut trial, asm_id, a);
        }
        // The hub's groove: a gear made by Spur Gears gets it in its bore and
        // turns with the shaft.
        let grooved_hub = hub.is_some();
        if let Some(h) = hub {
            let hub_part = built.next().ok_or("the hub's groove was not built")?;
            let hub_occ = h.occ;
            self.hub_groove_place(&mut trial, &mut lk, h, hub_part, shaft_occ, place)?;
            if let Some(DocumentData::Part(p)) = trial
                .document_mut(part_doc_of(&trial, asm_id, occs[0])?)
                .map(|x| &mut x.data)
                && let Some(e) = &mut p.element
            {
                e.extra.insert("hub".into(), f64::from(hub_occ));
            }
        }
        // The shaft's grooves, cut into its part where it is.
        let grooved_shaft = shaft.is_some();
        if let Some(r) = shaft {
            let grooved = built.next().ok_or("the shaft's groove was not built")?;
            crate::assembly::generated::put_part(&mut trial, &mut lk, r, grooved)?;
        }
        self.history.break_coalescing();
        self.checkpoint("Parallel Key");
        self.project = trial;
        self.history.break_coalescing();
        self.asm.libs.forget_linked();
        self.note_linked_bases();
        self.asm_solve(None);
        self.asm.sel = occs;
        self.asm.sub.clear();
        self.scene_dirty = true;
        let mut text = format!(
            "Key: DIN 6885 A {} × {} × {l} placed for a Ø{dia:.1} shaft",
            k.b, k.h
        );
        match (grooved_shaft, grooved_hub) {
            (true, true) => text.push_str(", shaft and hub grooves cut"),
            (true, false) => text.push_str(", shaft groove cut"),
            (false, true) => text.push_str(", hub groove cut"),
            (false, false) => {}
        }
        for n in notes {
            text.push_str(&format!(" (Note: {n})"));
        }
        Ok(text)
    }

    /// What the hub groove of key `k` needs, read on the main thread: the hub
    /// occurrence `hub`'s part — a gear made by Spur Gears is rebuilt with the
    /// groove in its bore; any other part gets the groove cut through all, on
    /// a UCS at the key's place in the hub's coordinates.
    fn hub_groove_work(
        &self,
        pick: &crate::assembly::GeomRef,
        k: &key::KeySize,
        key_place: Transform3,
        hub_radius: Option<f64>,
    ) -> Result<HubGroove, String> {
        let asm_id = self.part_id;
        let hub = pick.occurrence();
        let gear_doc = if pick.sub().is_empty() {
            part_doc_of(&self.project, asm_id, hub).ok()
        } else {
            None
        };
        let gear = gear_doc.and_then(|doc| {
            element_in(&self.project, doc)
                .filter(|e| e.command == GEAR_ID)
                .map(|e| (doc, e))
        });
        let Some((doc, old)) = gear else {
            // Any other part (of this file, in a subassembly or a linked
            // file): the groove cut through it.
            let a = self.assembly().ok_or("no assembly is open")?;
            let r = hub_radius.ok_or("pick the hub's bore (a cylindrical face)")?;
            let linked = self.linked();
            let t = crate::assembly::generated::cut_target(&self.project, &linked, a, pick)
                .map_err(|e| format!("the hub's groove: {e}"))?;
            return Ok(HubGroove {
                occ: hub,
                component: t.component,
                gear: false,
                work: HubWork::Cut {
                    part: Box::new(t.part),
                    at: t.world.inverse() * key_place,
                    r,
                },
            });
        };
        let bore = old.extra.get("bore").copied().unwrap_or(0.0);
        if bore <= 0.0 {
            return Err(
                "the gear has no bore for the key (place it on the shaft's cylinder)".into(),
            );
        }
        let probe = PartDialog::from_values(AsmPlanned::SpurGear, &old.values);
        let pair = pair_of(&probe);
        let g = pair.geometry()?;
        let index = old.index.min(1);
        let mut e = old;
        e.extra.insert("hub_b".into(), k.b);
        e.extra.insert("hub_t2".into(), k.t2);
        Ok(HubGroove {
            occ: hub,
            component: crate::document::DocRef::local(doc),
            gear: true,
            work: HubWork::Gear {
                pair,
                g: Box::new(g),
                index,
                bore,
                element: Box::new(e),
            },
        })
    }

    /// Puts the hub's grooved part (`hub_groove_work`, built) into `trial`; a
    /// gear is turned so the groove sits on the key at `key_place`, its turn
    /// on the shaft held, a motion link on its turn moved to the shaft's own
    /// axis Mate.
    fn hub_groove_place(
        &self,
        trial: &mut crate::document::Project,
        lk: &mut crate::assembly::tree::Linked,
        h: HubGroove,
        part: PartDocument,
        shaft: Option<u32>,
        key_place: Transform3,
    ) -> Result<(), String> {
        let asm_id = self.part_id;
        let hub = h.occ;
        crate::assembly::generated::put_part(trial, lk, h.component, part)
            .map_err(|e| format!("the hub's part: {e}"))?;
        if !h.gear {
            return Ok(());
        }
        let mut a = asm_copy(trial, asm_id)?;
        // The groove (+X of the gear) onto the key's side.
        if let Some(o) = a.find_mut(hub) {
            let t = o.transform;
            let n = t * Vector3::z();
            let (gx, kx) = (t * Vector3::x(), key_place * Vector3::x());
            let turn = n.cross(&gx).dot(&kx).atan2(gx.dot(&kx));
            o.transform = t * Transform3::new(Vector3::zeros(), Vector3::z() * turn);
        }
        if let Some(m) = elements::axis_mate(&a, hub) {
            let v = a.constraint(m).and_then(|c| elements::value(trial, &a, c));
            if let (Some(v), Some(c)) = (v, a.constraint_mut(m)) {
                c.locked = true;
                c.value = v;
            }
            if let Some(s) = shaft.and_then(|s| elements::axis_mate(&a, s)) {
                elements::move_links(trial, &mut a, m, s)?;
            }
        }
        put_asm(trial, asm_id, a);
        Ok(())
    }

    /// Edit Key's OK: the key's part rebuilt for the new size and length (its
    /// occurrences stay, their floor moved to the new groove depth); a gear
    /// it grooved gets the new groove.
    fn key_rebuild(&mut self, d: &PartDialog) -> Result<(), String> {
        let &(_, doc) = d.element_edit.first().ok_or("nothing to edit")?;
        let old = element_in(&self.project, doc).ok_or("the key's part no longer exists")?;
        let dia = old.extra.get("dia").copied().unwrap_or(40.0);
        let k = key::size_for(dia)?;
        let l = d.num(1, "Key Length").unwrap_or(50.0);
        let ends = key_ends(d);
        let element = crate::design::Element {
            values: d.values(),
            ..old
        };
        self.generator_job(
            "Parallel Key",
            d,
            move || {
                let mut part = crate::design::gear_model::key_part(&k, l, ends)?;
                part.element = Some(element);
                Ok(vec![regenerated(part)?])
            },
            move |app, d, built| {
                let part = built.into_iter().next().ok_or("the key was not built")?;
                app.key_replace(d, doc, part, &k, l)
            },
        );
        Ok(())
    }

    /// The rest of Edit Key's OK once the key is rebuilt. One Undo step.
    fn key_replace(
        &mut self,
        d: &PartDialog,
        doc: DocumentId,
        part: PartDocument,
        k: &key::KeySize,
        l: f64,
    ) -> Result<String, String> {
        let mut trial = self.project.clone();
        if let Some(x) = trial.document_mut(doc) {
            x.data = DocumentData::Part(part);
        }
        self.history.break_coalescing();
        self.checkpoint("Edit Key");
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = d.element_edit.iter().map(|e| e.0).collect();
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(format!("Key: rebuilt, {} × {} × {l}", k.b, k.h))
    }
}

/// A hub's groove for Key's OK (`hub_groove_work`): which part, and how it
/// is built on the worker.
struct HubGroove {
    /// The hub's top occurrence.
    occ: u32,
    /// Its part (in the top file's terms).
    component: crate::document::DocRef,
    /// Whether it is a gear made by Spur Gears (turned onto the key).
    gear: bool,
    work: HubWork,
}

/// How a hub's grooved part is built.
#[derive(Clone)]
enum HubWork {
    /// A Spur Gears part rebuilt with the groove in its bore (gear `index`
    /// of `pair`, its stored input `element`).
    Gear {
        pair: GearPair,
        g: Box<gear::Geometry>,
        index: usize,
        bore: f64,
        element: Box<crate::design::Element>,
    },
    /// Any other part: the groove cut through all at `at` (the key's place
    /// in the part's coordinates) from a bore of radius `r`.
    Cut {
        part: Box<PartDocument>,
        at: Transform3,
        r: f64,
    },
}

impl HubWork {
    /// The grooved part (on the worker).
    fn build(self, k: &key::KeySize) -> Result<PartDocument, String> {
        match self {
            Self::Gear {
                pair,
                g,
                index,
                bore,
                element,
            } => {
                let mut part =
                    gear_parts::gear_part_keyed(&pair, &g, index, bore, Some((k.b, k.t2)))?;
                part.element = Some(*element);
                regenerated(part)
            }
            Self::Cut { mut part, at, r } => {
                gear_parts::cut_hub_groove(&mut part, &at, r, k.b, k.t2)?;
                Ok(*part)
            }
        }
    }
}

/// The number of keys (1 or 2, the second opposite the first).
fn key_count(d: &PartDialog) -> u32 {
    d.num(0, "Number of Keys")
        .unwrap_or(1.0)
        .round()
        .clamp(1.0, 2.0) as u32
}

/// Key `n`'s turn about the shaft from the first (the second opposite it).
fn key_turn(n: u32) -> Transform3 {
    Transform3::new(
        Vector3::zeros(),
        Vector3::z() * (std::f64::consts::PI * f64::from(n)),
    )
}

/// The groove ends chosen on the panel.
fn key_ends(d: &PartDialog) -> Ends {
    if d.index(0, "Groove") == 1 {
        Ends::Square
    } else {
        Ends::Rounded
    }
}

/// The command ids of the planned-panel generators (`design::Element::command`).
/// The generator whose OK rebuilds what it made (Edit) for an element's
/// command; belts and chains have no Edit yet.
pub(super) fn editable(command: &str) -> Option<AsmPlanned> {
    super::calc_records::planned_of(command)
}

pub(super) const GEAR_ID: &str = "design.spur_gear";
pub(super) const KEY_ID: &str = "design.key";
pub(super) const SPRING_ID: &str = "design.compression_spring";

/// The stored input of part document `doc`, when a generator made it.
pub(super) fn element_in(
    p: &crate::document::Project,
    doc: DocumentId,
) -> Option<crate::design::Element> {
    match &p.document(doc)?.data {
        DocumentData::Part(part) => part.element.clone(),
        _ => None,
    }
}

/// A copy of assembly `id` of `p`.
pub(super) fn asm_copy(
    p: &crate::document::Project,
    id: DocumentId,
) -> Result<AssemblyDocument, String> {
    match p.document(id).map(|x| &x.data) {
        Some(DocumentData::Assembly(a)) => Ok(a.clone()),
        _ => Err("no assembly is open".into()),
    }
}

/// Puts assembly `a` back as document `id` of `p`.
pub(super) fn put_asm(p: &mut crate::document::Project, id: DocumentId, a: AssemblyDocument) {
    if let Some(x) = p.document_mut(id) {
        x.data = DocumentData::Assembly(a);
    }
}

/// The part document occurrence `occ` of assembly `asm` places (this file's).
fn part_doc_of(
    p: &crate::document::Project,
    asm: DocumentId,
    occ: u32,
) -> Result<DocumentId, String> {
    let a = match p.document(asm).map(|x| &x.data) {
        Some(DocumentData::Assembly(a)) => a,
        _ => return Err("no assembly is open".into()),
    };
    let o = a.find(occ).ok_or("the component no longer exists")?;
    if o.component.library.is_some() {
        return Err("the component is a library part".into());
    }
    Ok(o.component.base().document)
}

/// Whether none of the selectors `keys` (axis, start plane) holds a pick.
pub(super) fn nothing_picked(d: &PartDialog, keys: &[(&str, &str)]) -> bool {
    keys.iter()
        .flat_map(|(a, b)| [*a, *b])
        .all(|k| d.refs.get(k).is_none_or(|v| v.is_empty()))
}

/// Seats occurrence `occ` of assembly `asm` on the picks of selectors
/// `axis_key` / `start_key` (relationships held as it stands at `place`); a
/// selector left empty takes a coordinate system of the assembly at `place`.
pub(super) fn seat_on(
    trial: &mut crate::document::Project,
    asm: DocumentId,
    d: &PartDialog,
    occ: u32,
    axis_key: &str,
    start_key: &str,
    place: &Transform3,
) -> Result<elements::Seated, String> {
    let axis = d.refs.get(axis_key).and_then(|v| v.first()).cloned();
    let start = d.ref_of(start_key).cloned();
    let (ax, st) = match (axis, start) {
        (Some(a), Some(s)) => (a, s),
        (a, s) => {
            let (ua, us) = elements::ucs_seat(trial, asm, place)?;
            (a.unwrap_or(ua), s.unwrap_or(us))
        }
    };
    let mut a = asm_copy(trial, asm)?;
    let s = elements::seat(trial, &mut a, occ, ax, st)?;
    put_asm(trial, asm, a);
    Ok(s)
}

/// The Bearing panel's list of the library's bearings that fit the shaft
/// (`Catalog::bearings_for`), found again when the diameter or the category
/// changes.
#[derive(Clone, Debug, Default)]
pub struct BearingList {
    /// What the rows were found for: (diameter, housing bore in µm, category).
    key: Option<(i64, i64, usize)>,
    /// The seat's check and what it was made for (picks, bearing chosen).
    pub seat: Option<crate::design::bearing::SeatCheck>,
    seat_key: String,
    /// No bearing of the library has the housing bore's outside diameter.
    pub no_od: bool,
    /// The library they come from.
    catalog: Option<std::sync::Arc<crate::components::catalog::Catalog>>,
    /// (family, member, d, D, B, label, category).
    rows: Vec<BearingRow>,
    /// The row chosen.
    pub chosen: usize,
}

/// One bearing of [`BearingList`].
#[derive(Clone, Debug)]
struct BearingRow {
    family: usize,
    member: usize,
    /// Outside diameter and width.
    size: (f64, f64),
    label: String,
    category: String,
}

/// The fitting bearings with their icon (rule 23) under the Note row; a click
/// chooses one.
pub(super) fn bearing_list_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    plabel(ui, "Bearing");
    ui.vertical(|ui| {
        fit(ui);
        if d.bearing.rows.is_empty() {
            ui.label(
                RichText::new(format!(
                    "No bearing of the library has a Ø{} bore in this category",
                    d.num(0, "Diameter").unwrap_or(0.0)
                ))
                .weak()
                .italics(),
            );
            return;
        }
        let side = 18.0;
        for (i, r) in d.bearing.rows.iter().enumerate() {
            let on = i == d.bearing.chosen;
            let resp = ui
                .horizontal(|ui| {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(side, side), egui::Sense::hover());
                    super::icons::paint_category(ui.painter(), rect, &r.category);
                    ui.selectable_label(on, &r.label)
                })
                .inner;
            if resp.clicked() {
                d.bearing.chosen = i;
            }
        }
    });
    ui.end_row();
}

impl super::CadCraftApp {
    /// Once a frame while a generator's panel is open: a picked cylinder gives
    /// the diameter its calculation and its list read (Bearing: Diameter and
    /// the library's fitting bearings; Key: Shaft Diameter).
    pub(super) fn design_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let (sel, row, tab) = match d.kind {
            Planned::Asm(AsmPlanned::Bearing) => ("cyl", "Diameter", 0),
            Planned::Asm(AsmPlanned::Key) if d.element_edit.is_empty() => {
                ("shaft", "Shaft Diameter", 1)
            }
            _ => return,
        };
        let radius = if d.refs.get(sel).is_some_and(|v| !v.is_empty()) {
            self.axis_placement(d, sel, "", false)
                .ok()
                .and_then(|(_, r)| r)
        } else {
            None
        };
        let housing = d
            .ref_of("housing")
            .and_then(|r| self.bolt_world(r))
            .and_then(|g| match g {
                crate::assembly::relation::Geom::Cylinder { r, .. } => Some(2.0 * r),
                _ => None,
            });
        // Key: a newly picked shaft made by the Shaft Generator with a keyway
        // proposes Select Existing (its groove is there); any other shaft
        // Create New. Once per pick: the user's choice stands after it.
        let shaft_seen = if d.kind == Planned::Asm(AsmPlanned::Key) {
            let pick = d.ref_of("shaft").cloned();
            let seen = format!("{pick:?}");
            (seen != d.gear.picks).then(|| {
                let has_keyway = pick.as_ref().is_some_and(|r| {
                    self.assembly()
                        .and_then(|a| {
                            let linked = self.linked();
                            crate::assembly::generated::cut_target(&self.project, &linked, a, r)
                                .ok()
                        })
                        .is_some_and(|t| {
                            matches!(&t.part.generator, Some(crate::design::Generator::Shaft { design, .. })
                                if design.sections.iter().any(|s| s.keyway.is_some()))
                        })
                });
                (seen, pick.is_some(), has_keyway)
            })
        } else {
            None
        };
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        if let Some((seen, picked, has_keyway)) = shaft_seen {
            d.gear.picks = seen;
            if picked {
                d.set_index(0, "Shaft Groove Option", usize::from(has_keyway));
            }
        }
        if let Some(r) = radius
            && d.num(tab, row).is_some_and(|v| (v - 2.0 * r).abs() > 1e-6)
        {
            d.set_num(tab, row, 2.0 * r);
        }
        if d.kind != Planned::Asm(AsmPlanned::Bearing) {
            return;
        }
        let dia = d.num(0, "Diameter").unwrap_or(0.0);
        let category = d.index(0, "Category");
        let key = (
            (dia * 1000.0).round() as i64,
            housing.map_or(-1, |h| (h * 1000.0).round() as i64),
            category,
        );
        self.bearing_seat_follow();
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        // The chosen bearing's sizes on show.
        if let Some(&BearingRow { size: (od, w), .. }) = d.bearing.rows.get(d.bearing.chosen) {
            for (row, v) in [("Outside Diameter", od), ("Width", w)] {
                if d.num(0, row).is_some_and(|x| (x - v).abs() > 1e-9) {
                    d.set_num(0, row, v);
                }
            }
        }
        if d.bearing.key == Some(key) {
            return;
        }
        let catalog = match &d.bearing.catalog {
            Some(c) => c.clone(),
            None => {
                let Some(root) = crate::components::root_dir() else {
                    return;
                };
                std::sync::Arc::new(crate::components::catalog::Catalog::load(&root))
            }
        };
        let mut found = catalog.bearings_for(dia, category);
        // A picked housing bore keeps the bearings of its outside diameter.
        let mut no_od = false;
        if let Some(h) = housing {
            let fits: Vec<_> = found
                .iter()
                .copied()
                .filter(|x| (x.3 - h).abs() < 0.01)
                .collect();
            if fits.is_empty() {
                no_od = !found.is_empty();
            } else {
                found = fits;
            }
        }
        let rows = found
            .into_iter()
            .map(|(f, m, b, od, w)| {
                let fam = &catalog.families[f];
                BearingRow {
                    family: f,
                    member: m,
                    size: (od, w),
                    label: format!(
                        "{} ({}): {} × {} × {}",
                        fam.members[m].size,
                        fam.name,
                        num(b),
                        num(od),
                        num(w)
                    ),
                    category: fam.category.clone(),
                }
            })
            .collect();
        d.bearing = BearingList {
            key: Some(key),
            catalog: Some(catalog),
            rows,
            chosen: 0,
            seat: d.bearing.seat.take(),
            seat_key: String::new(),
            no_od,
        };
    }

    /// The Bearing's seat check (spec 6.2-design-calculators §3.5), found
    /// again when the picks or the bearing chosen change: the start face's
    /// diameters about the bearing's axis and the housing bore against the
    /// outer ring.
    fn bearing_seat_follow(&mut self) {
        use crate::assembly::relation::Geom;
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let (dia, od, w) = match d.bearing.rows.get(d.bearing.chosen) {
            Some(r) => (d.num(0, "Diameter").unwrap_or(0.0), r.size.0, r.size.1),
            None => (
                d.num(0, "Diameter").unwrap_or(0.0),
                d.num(0, "Outside Diameter").unwrap_or(0.0),
                d.num(0, "Width").unwrap_or(0.0),
            ),
        };
        let key = format!(
            "{:?}|{:?}|{:?}|{dia}|{od}|{w}",
            d.ref_of("cyl"),
            d.ref_of("start"),
            d.ref_of("housing")
        );
        if d.bearing.seat_key == key {
            return;
        }
        let world = |k: &str| d.ref_of(k).and_then(|r| self.bolt_world(r));
        let line = |g: Option<Geom>| match g {
            Some(Geom::Cylinder { p, d, .. }) => Some((p, d.normalize())),
            _ => None,
        };
        let shaft = line(world("cyl"));
        let housing = world("housing");
        let axis = shaft.or_else(|| line(housing));
        let shoulder = match (axis, d.ref_of("start")) {
            (Some((p, u)), Some(r)) => {
                let pts = self.face_world_points(r);
                let radial = |q: &crate::kernel::Point3| {
                    let v = q - p;
                    (v - u * u.dot(&v)).norm()
                };
                let lo = pts.iter().map(radial).fold(f64::INFINITY, f64::min);
                let hi = pts.iter().map(radial).fold(0.0, f64::max);
                lo.is_finite().then_some((2.0 * lo, 2.0 * hi))
            }
            _ => None,
        };
        let bore = match (housing, shaft) {
            (Some(Geom::Cylinder { p, d: v, r }), shaft) => {
                let off = shaft.map_or(0.0, |(q, u)| {
                    let v = v.normalize();
                    let dq = p - q;
                    let across = (dq - u * u.dot(&dq)).norm();
                    across + v.cross(&u).norm() * w
                });
                Some((2.0 * r, off))
            }
            _ => None,
        };
        let check = (shoulder.is_some() || bore.is_some())
            .then(|| crate::design::bearing::seat_check(dia, od, shoulder, bore));
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        d.bearing.seat = check;
        d.bearing.seat_key = key;
    }

    /// The display triangles' corners of a picked face, in assembly
    /// coordinates (inside subassemblies too).
    pub(super) fn face_world_points(
        &self,
        g: &crate::assembly::GeomRef,
    ) -> Vec<crate::kernel::Point3> {
        let crate::assembly::GeomRef::Face { name, .. } = g else {
            return Vec::new();
        };
        let Some((component, t)) = self.geom_part(g) else {
            return Vec::new();
        };
        let Some(mesh) = self.asm_mesh(component) else {
            return Vec::new();
        };
        let ids: Vec<crate::kernel::FaceId> = self
            .with_part(component, |p| {
                p.body
                    .faces()
                    .filter(|(_, f)| f.name.as_deref() == Some(name.as_str()))
                    .map(|(id, _)| id)
                    .collect()
            })
            .unwrap_or_default();
        mesh.triangles()
            .iter()
            .filter(|(f, _)| ids.contains(f))
            .flat_map(|(_, c)| c.iter().map(|q| t * q))
            .collect()
    }

    /// Bearing OK: the bearing chosen from the library (linked, so the
    /// assembly must be saved) placed on the shaft's cylinder from the start
    /// plane, held there by an axis Mate and its start plane. One Undo step.
    pub(super) fn bearing_ok(&mut self, d: &PartDialog) -> bool {
        match self.bearing_make(d) {
            Ok(text) => {
                self.file_status = Some(Ok(text));
                true
            }
            Err(e) => {
                self.file_status = Some(Err(format!("Bearing: {e}")));
                false
            }
        }
    }

    fn bearing_make(&mut self, d: &PartDialog) -> Result<String, String> {
        if self.file_path.trim().is_empty() {
            return Err(
                "save the assembly first (the bearing is linked from the library by a path relative to it)"
                    .into(),
            );
        }
        let row = d.bearing.rows.get(d.bearing.chosen).ok_or(
            "no bearing of the library fits; pick the shaft's cylinder or change the Diameter",
        )?;
        let catalog = d
            .bearing
            .catalog
            .as_ref()
            .ok_or("the library is not loaded")?;
        let path = catalog.member_file_at(
            row.family,
            row.member,
            crate::components::samples::Detail::Standard,
        )?;
        let file = self.part_file_pub(&path).map_err(|e| e.to_string())?;
        let doc = file
            .documents()
            .iter()
            .find(|x| matches!(x.data, DocumentData::Part(_)))
            .map(|x| x.id)
            .ok_or("the bearing's file holds no part")?;
        // On the shaft; without one, in the housing's bore.
        let axis_key = if d.ref_of("cyl").is_none() && d.ref_of("housing").is_some() {
            "housing"
        } else {
            "cyl"
        };
        let (place, _) = self.axis_placement(d, axis_key, "start", false)?;
        let asm_id = self.part_id;
        let owner = std::path::PathBuf::from(self.file_path.trim());
        let mut trial = self.project.clone();
        let mut resolver = crate::document::Resolver::new();
        let r = resolver
            .link(&mut trial, &owner, &path, doc)
            .map_err(|e| e.to_string())?;
        let name = catalog.families[row.family].members[row.member]
            .size
            .clone();
        let mut a = asm_copy(&trial, asm_id)?;
        let first = a.occurrences.is_empty();
        let picked = [axis_key, "start"]
            .iter()
            .any(|k| d.refs.get(k).is_some_and(|v| !v.is_empty()));
        let occ = a.place(r, &name, place, first && !picked);
        put_asm(&mut trial, asm_id, a);
        if picked {
            // The linked part's origin is read through the app's cache.
            seat_on(&mut trial, asm_id, d, occ, axis_key, "start", &place)?;
        }
        self.history.break_coalescing();
        self.checkpoint("Bearing");
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = vec![occ];
        self.asm.sub.clear();
        self.scene_dirty = true;
        let mut text = format!("Bearing: {} placed", row.label);
        if let Some(w) = d.bearing.seat.as_ref().and_then(|c| c.warnings.first()) {
            text.push_str(&format!(" (Warning: {w})"));
        }
        Ok(text)
    }

    /// Compression Spring OK: the spring's part (its wire as a mesh body, `spring_model`) on
    /// its axis from the start plane (Edit: rebuilt in place), built on a
    /// worker (`generator_job`). One Undo step. Returns false: the job closes
    /// the panel.
    pub(super) fn spring_ok(&mut self, d: &PartDialog) -> bool {
        let model = model_of(d);
        let element = crate::design::Element {
            command: SPRING_ID.into(),
            values: d.values(),
            ..Default::default()
        };
        self.generator_job(
            "Compression Spring",
            d,
            move || {
                let mut part = crate::design::spring_model::spring_part(&model)?;
                part.element = Some(element);
                Ok(vec![regenerated(part)?])
            },
            |app, d, built| {
                let part = built.into_iter().next().ok_or("the spring was not built")?;
                app.spring_place(d, part)
            },
        );
        false
    }

    /// The rest of Compression Spring's OK once the spring is built.
    fn spring_place(&mut self, d: &PartDialog, part: PartDocument) -> Result<String, String> {
        let s = spring_of(d);
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let occs: Vec<u32> = if d.element_edit.is_empty() {
            let (place, _) = self.axis_placement(d, "axis", "start", false)?;
            let occ = self.place_generated(&mut trial, part, "Compression Spring", place)?;
            if ["axis", "start"]
                .iter()
                .any(|k| d.refs.get(k).is_some_and(|v| !v.is_empty()))
            {
                seat_on(&mut trial, asm_id, d, occ, "axis", "start", &place)?;
            }
            vec![occ]
        } else {
            for &(_, doc) in &d.element_edit {
                if let Some(x) = trial.document_mut(doc) {
                    x.data = DocumentData::Part(part.clone());
                }
            }
            d.element_edit.iter().map(|e| e.0).collect()
        };
        self.history.break_coalescing();
        self.checkpoint("Compression Spring");
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = occs;
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(format!(
            "Compression Spring: Ø{} wire, {} active coils, {} mm free length",
            num(s.wire),
            num(s.active),
            num(s.free_length)
        ))
    }
}

/// The spring's ends and coils from the panel (spec 6.2 §3.5a).
/// The spring the Compression Spring panel builds (for its picture).
pub(super) fn spring_model_of(d: &PartDialog) -> crate::design::spring_model::SpringModel {
    model_of(d)
}

pub(super) fn model_of(d: &PartDialog) -> crate::design::spring_model::SpringModel {
    use crate::design::spring_model::{End, EndType, SpringModel};
    let n0 = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    let wire = n0("Wire Diameter", 2.0);
    let end = |kind: &str, closed: &str, transition: &str| End {
        kind: EndType::ALL
            .get(d.index(0, kind))
            .copied()
            .unwrap_or_default(),
        closed_coils: n0(closed, 1.0),
        transition: n0(transition, 0.5),
    };
    SpringModel {
        wire,
        mean_diameter: n0("Outer Diameter", 20.0) - wire,
        active: n0("Active Coils", 6.0),
        free_length: n0("Free Length", 50.0),
        ends: [
            end(
                "Spring Start",
                "Closed Coils Start",
                "Transition Coils Start",
            ),
            end("Spring End", "Closed Coils End", "Transition Coils End"),
        ],
    }
}

/// The spring of the panel's Design and Calculation values.
fn spring_of(d: &PartDialog) -> spring::Spring {
    let n0 = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    let wire = n0("Wire Diameter", 2.0);
    spring::Spring {
        wire,
        mean_diameter: n0("Outer Diameter", 20.0) - wire,
        // The rate counts the active coils and half of each transition.
        active: model_of(d).springing_coils(),
        free_length: n0("Free Length", 50.0),
        ends: spring::Ends::Open,
        g: d.num(1, "Shear Modulus G (MPa)")
            .unwrap_or(spring::G_SPRING_STEEL),
    }
}

/// A number without trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The spring's assembly lengths (spec 6.2 §3.5a, Inventor's Installed Length
/// and Minimum Load): an installed length gives the load it is preloaded
/// with, a minimum load the length it is installed at, both by the rate of
/// Kimball and Barr §43 eq. (2) (δ = P / k); the stroke between it and the
/// working load.
fn spring_extra(
    d: &PartDialog,
    s: &spring::Spring,
    model: &crate::design::spring_model::SpringModel,
    l: &mut Lines,
) {
    let k = s.rate();
    if k <= 0.0 {
        return;
    }
    let l0 = s.free_length;
    let solid = model.solid_length();
    let p = d.num(1, "Working Load (N)").unwrap_or(100.0);
    let installed = d.num(1, "Installed Length (mm)").unwrap_or(0.0);
    let fmin = d.num(1, "Minimum Load (N)").unwrap_or(0.0);
    let (l1, f1) = if installed > 0.0 {
        let f1 = k * (l0 - installed);
        let r = l.row("Minimum Load F1", format!("{f1:.1} N"));
        r.formula = format!(
            "F1 = k·(L0 − L1) = {k:.3}·({} − {}) = {f1:.1} N",
            num(l0),
            num(installed)
        );
        if installed >= l0 {
            r.status = Status::Warning;
            l.warnings
                .push("Warning: the installed length is not shorter than the free length".into());
        }
        if fmin > 0.0 {
            l.warnings.push(format!(
                "The Minimum Load follows from the Installed Length (the typed {} N is not used)",
                num(fmin)
            ));
        }
        (installed, f1)
    } else if fmin > 0.0 {
        let l1 = l0 - fmin / k;
        l.row("Installed Length L1", format!("{l1:.3} mm")).formula = format!(
            "L1 = L0 − F1 / k = {} − {} / {k:.3} = {l1:.3} mm",
            num(l0),
            num(fmin)
        );
        (l1, fmin)
    } else {
        return;
    };
    let l8 = l0 - p / k;
    let r = l.row("Working Stroke", format!("{:.3} mm", l1 - l8));
    r.formula = format!(
        "h = L1 − L8 = (L0 − F1 / k) − (L0 − F8 / k) = {l1:.3} − {l8:.3} = {:.3} mm",
        l1 - l8
    );
    if l1 <= solid {
        r.status = Status::Fail;
        l.warnings
            .push("The installed length is at or below the solid length".into());
    } else if f1 > p {
        r.status = Status::Warning;
        l.warnings
            .push("Warning: the minimum load is larger than the working load".into());
    }
}

/// A built gear part, its place, which gear it is (0 / 1) and, for a
/// Feature, the occurrence and document whose part it replaces.
type GearBuilt = (
    PartDocument,
    Transform3,
    usize,
    Option<super::gear_window::FeatureTarget>,
);

/// The gear mesh check (gap report 6.2 §2.1, "moving the shafts"): after the
/// gears' shafts moved, every generated gear pair of the active assembly is
/// checked against what its generator asks of the axes (centre distance,
/// shaft angle; `elements::mesh_fault`). Inventor re-checks only at Edit; we
/// warn in the status bar and mark both gears in the browser. Worked out
/// again only when the gears' places, the pairs or the history change (rule
/// 20): reading the key is a walk over the motion links.
#[derive(Clone, Debug, Default)]
pub(super) struct MeshWatch {
    /// What the faults were worked out for.
    key: u64,
    /// Each faulty gear's occurrence and why (both gears of a pair).
    pub faults: Vec<(u32, String)>,
    /// The status-bar warning last given (cleared with the fault).
    said: Option<String>,
}

/// What generator element `e` (a spur, bevel or worm gear) asks of its pair's
/// axes; `None` for anything else.
fn mesh_need(e: &crate::design::Element) -> Option<elements::MeshNeed> {
    use crate::design::explain::{BEVEL, GEARS, WORM};
    let with = |kind: AsmPlanned| {
        let mut d = PartDialog::new(kind);
        d.set_values(&e.values);
        d
    };
    match e.command.as_str() {
        GEARS => {
            let d = with(AsmPlanned::SpurGear);
            if super::gear_window::is_rack(&d) {
                return None;
            }
            let g = pair_of(&d).geometry().ok()?;
            Some(elements::MeshNeed::Parallel {
                distance: g.center_distance,
            })
        }
        BEVEL => Some(elements::MeshNeed::Meeting {
            angle: super::gear_more::bevel_of(&with(AsmPlanned::BevelGear)).shaft_angle,
        }),
        WORM => {
            let g = super::gear_more::worm_of(&with(AsmPlanned::WormGear))
                .geometry()
                .ok()?;
            Some(elements::MeshNeed::Crossed {
                distance: g.center_distance,
                angle: std::f64::consts::FRAC_PI_2,
            })
        }
        _ => None,
    }
}

impl super::CadCraftApp {
    /// Once a frame in an assembly: the gear pairs' mesh, worked out again
    /// only when their key changed ([`MeshWatch`]); a new fault is said in the
    /// status bar, a mended one takes its warning away.
    pub(super) fn gear_mesh_tick(&mut self) {
        use std::hash::{Hash, Hasher};
        let Some(a) = self.assembly() else {
            if !self.gear_mesh.faults.is_empty() {
                self.gear_mesh.faults.clear();
                self.gear_mesh.key = 0;
            }
            return;
        };
        let is_gear = |o: u32| {
            a.find(o).is_some_and(|x| {
                x.component.library.is_none()
                    && matches!(
                        self.project.document(x.component.base().document).map(|d| &d.data),
                        Some(DocumentData::Part(p)) if p.element.as_ref().is_some_and(|e| {
                            matches!(
                                e.command.as_str(),
                                crate::design::explain::GEARS
                                    | crate::design::explain::BEVEL
                                    | crate::design::explain::WORM
                            )
                        })
                    )
            })
        };
        let pairs = elements::mesh_pairs(a, is_gear);
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.part_id.hash(&mut h);
        self.history.generation().hash(&mut h);
        pairs.hash(&mut h);
        for p in &pairs {
            for o in p.occs {
                if let Some(x) = a.find(o) {
                    for v in x.transform.to_homogeneous().iter() {
                        v.to_bits().hash(&mut h);
                    }
                }
            }
        }
        let key = h.finish() | 1;
        if key == self.gear_mesh.key {
            return;
        }
        let mut faults = Vec::new();
        for p in &pairs {
            let Some(need) = self.element_of(p.occs[0]).and_then(|(_, e)| mesh_need(&e)) else {
                continue;
            };
            if let Ok(Some(why)) = elements::mesh_fault(&self.project, a, p, need) {
                for o in p.occs {
                    faults.push((o, why.clone()));
                }
            }
        }
        let first = faults.first().map(|(o, why)| {
            let name = a.find(*o).map_or(String::new(), |x| x.name.clone());
            format!("Warning: the gears at {name} no longer mesh: {why} (Edit the gears to fix it)")
        });
        self.gear_mesh.key = key;
        self.gear_mesh.faults = faults;
        match first {
            Some(text) if self.gear_mesh.said.as_ref() != Some(&text) => {
                self.file_status = Some(Err(text.clone()));
                self.gear_mesh.said = Some(text);
            }
            Some(_) => {}
            None => {
                if let Some(old) = self.gear_mesh.said.take()
                    && self
                        .file_status
                        .as_ref()
                        .is_some_and(|s| s.as_ref().err() == Some(&old))
                {
                    self.file_status = None;
                }
            }
        }
    }

    /// Why occurrence `occ` (a gear) no longer meshes, for its browser row.
    pub(super) fn gear_mesh_fault(&self, occ: u32) -> Option<&str> {
        self.gear_mesh
            .faults
            .iter()
            .find(|(o, _)| *o == occ)
            .map(|(_, why)| why.as_str())
    }
}
