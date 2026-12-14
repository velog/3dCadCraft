//! Engineer's Handbook (spec 6.2-mechanical-calculators §3.7): one window
//! over what our calculators use — each calculator's method, formulas with
//! their sources and limits — and the tables they read (friction factors,
//! heat a brake sheds, ISO tolerance grades, bolt core sections). Every text
//! comes from our explanation modules (`design::explain*`) or is computed;
//! nothing is copied from another handbook.

use eframe::egui::{self, RichText};

use crate::design::explain;

/// The window's state.
#[derive(Default)]
pub(super) struct HandbookUi {
    /// Shown.
    pub open: bool,
    /// The topic shown (an index into [`topics`]).
    pub topic: usize,
    /// The search text.
    pub find: String,
}

/// A topic: a calculator (its generator id) or a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Topic {
    /// A calculator's method and formulas.
    Calculator(&'static str),
    /// Friction factors of brakes and clutches.
    Friction,
    /// The heat a brake sheds.
    Heat,
    /// ISO 286 tolerance grades.
    Grades,
    /// Bolt core sections.
    Bolts,
}

const CALCULATORS: &[&str] = &[
    explain::SHAFT,
    explain::GEARS,
    explain::BEVEL,
    explain::WORM,
    explain::KEY,
    explain::BEARING,
    explain::SPRING,
    crate::design::explain_springs::EXTENSION,
    crate::design::explain_springs::TORSION,
    crate::design::explain_springs::BELLEVILLE,
    crate::design::explain_cams::DISC,
    crate::design::explain_cams::LINEAR,
    crate::design::explain_cams::CYLINDRICAL,
    crate::design::explain_cams::CLEVIS,
    crate::design::explain_belts::V_BELTS,
    crate::design::explain_belts::SYNC_BELTS,
    crate::design::explain_belts::CHAINS,
    crate::design::explain_beam::BEAM,
    crate::design::record::BOLTED,
    crate::design::explain_calcs::BUTT,
    crate::design::explain_calcs::FILLET_PLANE,
    crate::design::explain_calcs::FILLET_SPATIAL,
    crate::design::explain_calcs::PLUG,
    crate::design::explain_calcs::SPOT,
    crate::design::explain_calcs::PRESS,
    crate::design::explain_calcs::CONE,
    crate::design::explain_calcs::SCREW,
    crate::design::explain_calcs::FITS,
    crate::design::explain_mech::TOLERANCE,
    crate::design::explain_mech::STACK,
    crate::design::explain_mech::SPLIT_HUB,
    crate::design::explain_mech::SLOTTED_HUB,
    crate::design::explain_mech::DRUM,
    crate::design::explain_mech::DISC,
    crate::design::explain_mech::CONE_BRAKE,
    crate::design::explain_mech::BAND,
    crate::design::explain_mech::BEARING_CALC,
];

/// Every topic, in the list's order.
pub(super) fn topics() -> Vec<Topic> {
    let mut v: Vec<Topic> = CALCULATORS.iter().map(|g| Topic::Calculator(g)).collect();
    v.extend([Topic::Friction, Topic::Heat, Topic::Grades, Topic::Bolts]);
    v
}

/// A topic's title.
pub(super) fn title(t: Topic) -> &'static str {
    match t {
        Topic::Calculator(g) => match g {
            explain::SHAFT => "Shaft Generator",
            crate::design::record::BOLTED => "Bolted Connection",
            g => super::calc_records::planned_of(g).map_or(g, |p| p.title()),
        },
        Topic::Friction => "Friction Factors (table)",
        Topic::Heat => "Heat a Brake Sheds (table)",
        Topic::Grades => "ISO Tolerance Grades (table)",
        Topic::Bolts => "Bolt Core Sections (table)",
    }
}

/// Friction factors: material pair, factor, source.
pub(super) const FRICTION: &[(&str, &str, &str)] = &[
    (
        "Cast iron on cast iron",
        "0.25–0.30",
        "Kimball and Barr (1909) p. 363; Machinery's Handbook (1924) p. 566",
    ),
    (
        "Leather on cast iron",
        "0.30",
        "Kimball and Barr (1909) p. 363",
    ),
    (
        "Cork on cast iron",
        "0.35",
        "Kimball and Barr (1909) p. 363",
    ),
    (
        "Wood on cast iron (clutch)",
        "0.20",
        "Kimball and Barr (1909) §164",
    ),
    (
        "Wood on iron (brake blocks)",
        "0.25–0.60",
        "Machinery's Handbook (1924) p. 566",
    ),
    (
        "Steel on steel, oiled",
        "0.07",
        "Machinery's Handbook (1924) p. 570, disc brake example",
    ),
];

/// Bolt core section A3 = π/4 (d − 1.2269 P)² of the coarse metric series.
pub(super) fn bolt_cores() -> Vec<(String, f64)> {
    [
        (6.0, 1.0),
        (8.0, 1.25),
        (10.0, 1.5),
        (12.0, 1.75),
        (16.0, 2.0),
        (20.0, 2.5),
        (24.0, 3.0),
    ]
    .iter()
    .map(|&(d, p)| {
        let d3: f64 = d - 1.2269 * p;
        (format!("M{d} × {p}"), std::f64::consts::PI / 4.0 * d3 * d3)
    })
    .collect()
}

/// The sizes the grade table shows.
const SIZES: [f64; 7] = [6.0, 18.0, 30.0, 50.0, 80.0, 120.0, 250.0];

fn calculator_ui(ui: &mut egui::Ui, g: &'static str) {
    let method = explain::method(g);
    if !method.is_empty() {
        ui.label(RichText::new(super::i18n::tr("Method")).strong());
        ui.label(method);
        ui.add_space(6.0);
    }
    ui.label(RichText::new(super::i18n::tr("Formulas")).strong());
    let mut any = false;
    for f in explain::formulas(g) {
        any = true;
        ui.group(|ui| {
            ui.label(RichText::new(f.id).strong());
            ui.label(RichText::new(f.formula).monospace());
            if !f.symbols.is_empty() {
                ui.label(RichText::new(f.symbols).weak());
            }
            if !f.limits.is_empty() && f.limits != "—" {
                ui.label(format!("{}: {}", super::i18n::tr("Limits"), f.limits));
            }
            ui.label(RichText::new(f.source).italics().weak());
        });
    }
    if !any {
        ui.label(
            RichText::new(super::i18n::tr(
                "The calculator's results show their formulas",
            ))
            .weak(),
        );
    }
}

fn table_ui(ui: &mut egui::Ui, t: Topic) {
    let grid = |ui: &mut egui::Ui, id: &str, f: &mut dyn FnMut(&mut egui::Ui)| {
        egui::Grid::new(id).striped(true).show(ui, |ui| f(ui));
    };
    match t {
        Topic::Friction => grid(ui, "hb_friction", &mut |ui| {
            for h in ["Pair", "f", "Source"] {
                ui.label(RichText::new(super::i18n::tr(h)).strong());
            }
            ui.end_row();
            for (pair, f, src) in FRICTION {
                ui.label(super::i18n::tr(pair));
                ui.label(*f);
                ui.label(RichText::new(*src).weak());
                ui.end_row();
            }
        }),
        Topic::Heat => {
            ui.label(super::i18n::tr(
                "Wooden blocks on iron drums shed 200 to 250 ft·lb a minute per square inch of friction surface in steady braking (Machinery's Handbook 1924 p. 570):",
            ));
            let w = crate::design::brake::WOOD_ON_IRON_HEAT;
            ui.label(RichText::new(format!("{w:.4} … {:.4} W/mm²", w * 1.25)).monospace());
            ui.label(super::i18n::tr(
                "A short stop stores its energy in the drum first; compare the calculator's Specific Braking Power with it for repeated braking.",
            ));
        }
        Topic::Grades => grid(ui, "hb_grades", &mut |ui| {
            ui.label(RichText::new("mm").strong());
            for g in 5..=11 {
                ui.label(RichText::new(format!("IT{g}")).strong());
            }
            ui.end_row();
            for d in SIZES {
                ui.label(super::cam_picture::fmt(d));
                for g in 5..=11 {
                    let v = crate::drawing::fits::it(g, d)
                        .map_or("—".to_owned(), |v| format!("{v:.0} µm"));
                    ui.label(v);
                }
                ui.end_row();
            }
        }),
        Topic::Bolts => {
            ui.label(super::i18n::tr(
                "Core section of a 60° thread from its basic profile: A3 = π/4 (d − 1.2269 P)²",
            ));
            grid(ui, "hb_bolts", &mut |ui| {
                for (name, a) in bolt_cores() {
                    ui.label(name);
                    ui.label(format!("{a:.1} mm²"));
                    ui.end_row();
                }
            });
        }
        Topic::Calculator(_) => {}
    }
}

impl super::CadCraftApp {
    /// The Engineer's Handbook window.
    pub(super) fn handbook_window(&mut self, ctx: &egui::Context) {
        if !self.handbook.open {
            return;
        }
        let mut open = true;
        let w = egui::Window::new(super::i18n::tr("Engineer's Handbook"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([760.0, 520.0]);
        let hb = &mut self.handbook;
        let all = topics();
        self.layout
            .place("handbook", ctx.content_rect(), true, w)
            .show(ctx, |ui| {
                egui::Panel::left(egui::Id::new("handbook_topics"))
                    .resizable(true)
                    .default_size(230.0)
                    .show(ui, |ui| {
                        ui.add(
                            egui::TextEdit::singleline(&mut hb.find)
                                .hint_text(super::i18n::tr("Find")),
                        );
                        egui::ScrollArea::vertical().show(ui, |ui| {
                            let find = hb.find.to_lowercase();
                            for (i, t) in all.iter().enumerate() {
                                let name = super::i18n::tr(title(*t));
                                if !find.is_empty() && !name.to_lowercase().contains(&find) {
                                    continue;
                                }
                                if ui.selectable_label(hb.topic == i, name).clicked() {
                                    hb.topic = i;
                                }
                            }
                        });
                    });
                let t = all.get(hb.topic).copied().unwrap_or(Topic::Friction);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.heading(super::i18n::tr(title(t)));
                    match t {
                        Topic::Calculator(g) => calculator_ui(ui, g),
                        t => table_ui(ui, t),
                    }
                });
            });
        if !open {
            self.handbook.open = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every calculator topic has a title and a method or formulas.
    #[test]
    fn every_topic_has_content() {
        for t in topics() {
            assert!(!title(t).is_empty());
            if let Topic::Calculator(g) = t {
                assert!(
                    !explain::method(g).is_empty() || explain::formulas(g).next().is_some(),
                    "{g}"
                );
                assert!(!title(t).starts_with("design."), "{g} has no title");
            }
        }
        let m10 = bolt_cores()[2].1;
        assert!((m10 - 52.3).abs() < 0.1, "{m10}");
    }
}
