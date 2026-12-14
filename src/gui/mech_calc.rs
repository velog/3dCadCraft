//! The mechanical calculators of spec 6.2-mechanical-calculators and the
//! assembly's Tolerance Analysis (spec 3.5a-tolerance-analysis): their pages,
//! the values read from the panel, results and checks. They place nothing;
//! OK keeps the calculation in the Calculations folder (`calc_window`'s OK).
//! The dimension chain of the Tolerance Calculator and of Tolerance
//! Analysis is a list of the panel ([`ChainList`], `PartDialog::chain`),
//! saved in the record's `Element::extra`.

use eframe::egui::{self, RichText};

use super::calc_window::{Calc, Values};
use super::part_planned::Row::{self, Check, Combo, Head, Note, Num, Radio, Sel};
use super::part_planned::{Page, PartDialog};
use crate::command::flow::PickKind;
use crate::design::brake::{BandScheme, Brake, Kind as BrakeKind, Solve, WOOD_ON_IRON_HEAT};
use crate::design::clamp_hub::{ClampHub, HubKind, Mode as HubMode};
use crate::design::record::{ResultRow, Status};
use crate::design::tolerance::{self, Closing, Member, Method, Role, Sense, Share};

/// The list row of the chains.
pub(super) const CHAIN: &str = "Chain Members";

const CYLINDER: &[PickKind] = &[PickKind::Face, PickKind::Edge];
const PLANAR: &[PickKind] = &[PickKind::PlanarFace, PickKind::Face];

const METHODS: &[&str] = &["Worst Case", "Statistical (RSS)"];

const TOLERANCE_CALC: &[Row] = &[
    Head("Calculation"),
    Radio(
        "Type of Calculation",
        &["Check Calculation", "Design Calculation"],
        0,
    ),
    Radio("Method", METHODS, 0),
    Radio(
        "Tolerance Sharing",
        &["Equal Tolerances", "Equal Precision"],
        1,
    ),
    Head("Closing Dimension"),
    Num("Closing Nominal", 0.5, " mm"),
    Num("Closing Upper Deviation", 0.3, " mm"),
    Num("Closing Lower Deviation", 0.0, " mm"),
    Head("Dimensions"),
    Note(CHAIN),
];

/// Tolerance Calculator's pages.
pub(super) const TOLERANCE_PAGES: &[Page] = &[Page("Calculation", TOLERANCE_CALC)];

const STACK_CALC: &[Row] = &[
    Sel(
        "stack",
        "Faces",
        "select the gap's first face, the parallel faces of the stack in order, then the gap's other face",
        PLANAR,
    ),
    Head("Stack"),
    Radio("Method", METHODS, 0),
    Check("Tolerances from Part Dimensions", false),
    Num("Default Upper Deviation", 0.1, " mm"),
    Num("Default Lower Deviation", -0.1, " mm"),
    Head("Required Gap"),
    Num("Closing Nominal", 0.5, " mm"),
    Num("Closing Upper Deviation", 0.4, " mm"),
    Num("Closing Lower Deviation", -0.4, " mm"),
    Head("Members"),
    Note(CHAIN),
];

/// Tolerance Analysis' pages.
pub(super) const STACK_PAGES: &[Page] = &[Page("Analysis", STACK_CALC)];

macro_rules! hub_rows {
    ($($extra:expr),*) => {
        &[
            Head("Type of Strength Calculation"),
            Radio(
                "Type of Strength Calculation",
                &["Hub Length Design", "Shaft Diameter Design", "Check Calculation"],
                2,
            ),
            Sel(
                "shaft",
                "Shaft",
                "select the shaft's or the bore's cylindrical face (optional: the diameter)",
                CYLINDER,
            ),
            Head("Loads"),
            Num("Torque (N·m)", 300.0, " N·m"),
            Num("Axial Force (N)", 0.0, " N"),
            Num("Safety Factor", 1.5, ""),
            Head("Dimensions"),
            Num("Shaft Diameter", 40.0, " mm"),
            Num("Hub Length", 60.0, " mm"),
            Num("Hub Outer Diameter", 90.0, " mm"),
            $($extra,)*
            Head("Joint Properties"),
            Num("Friction Factor", 0.15, ""),
            Num("Allowable Pressure (MPa)", 60.0, " MPa"),
            Head("Bolt Properties"),
            Num("Number of Joint Bolts", 4.0, ""),
            Num("Bolt Diameter", 10.0, " mm"),
            Num("Pitch", 1.5, " mm"),
            Num("Bolt Yield Strength (MPa)", 640.0, " MPa"),
            Num("Bolt Preload (% of Yield)", 60.0, ""),
        ]
    };
}

const SPLIT_CALC: &[Row] = hub_rows!();
const SLOTTED_CALC: &[Row] = hub_rows!(Num("Bolt Distance from Axis", 32.0, " mm"));

/// Separated Hub Calculator's pages.
pub(super) const SPLIT_PAGES: &[Page] = &[Page("Calculation", SPLIT_CALC)];
/// Slotted Hub Calculator's pages.
pub(super) const SLOTTED_PAGES: &[Page] = &[Page("Calculation", SLOTTED_CALC)];

/// The force section's choices (the order of `Solve::ALL`).
const SOLVE: &[&str] = &[
    "Input Force",
    "Friction Factor",
    "Brake Torque",
    "Outside Diameter",
];

/// Band arrangements (the order of `BandScheme::ALL`).
pub(super) const BAND_SCHEMES: &[&str] = &[
    "Slack End on Lever",
    "Tight End on Lever",
    "Differential",
    "Summing",
];

macro_rules! brake_rows {
    ([$($force:expr),*], [$($schema:expr),*], $length:expr, $speed:expr) => {
        &[
            Head("Force"),
            Radio("Calculate", SOLVE, 2),
            Num("Friction Factor", 0.35, ""),
            Num("Brake Torque (N·m)", 100.0, " N·m"),
            Num("Input Force (N)", 500.0, " N"),
            Num("Outside Diameter", 300.0, " mm"),
            $($force,)*
            Num("Number of Brakes", 1.0, ""),
            Head("Schema"),
            $($schema,)*
            Head("Pressure"),
            Num("Width", 60.0, " mm"),
            $length,
            Num("Allowable Pressure (MPa)", 1.0, " MPa"),
            Num("Allowable p·v (MPa·m/s)", 2.0, ""),
            Head("Energy"),
            Radio(
                "Energy Calculation",
                &["Brake Time from Torque", "Brake Torque from Time"],
                0,
            ),
            Num("Moment of Inertia (kg·m²)", 2.0, ""),
            Num("Start Speed (rpm)", $speed, " rpm"),
            Num("End Speed (rpm)", 0.0, " rpm"),
            Num("Brake Time (s)", 3.0, ""),
        ]
    };
}

const DRUM_CALC: &[Row] = brake_rows!(
    [],
    [
        Check("Two Shoes", true),
        Num("Lever Length", 400.0, " mm"),
        Num("Shoe Arm", 150.0, " mm"),
        Num("Friction Arm", 40.0, " mm")
    ],
    Num("Length by Angle", 100.0, "°"),
    1000.0
);
const DISC_CALC: &[Row] = brake_rows!(
    [Num("Inside Diameter", 150.0, " mm")],
    [Num("Friction Surfaces", 2.0, "")],
    Num("Length by Angle", 60.0, "°"),
    1000.0
);
const CONE_CALC: &[Row] = brake_rows!(
    [],
    [Num("Cone Half Angle", 12.5, "°")],
    Num("Length by Angle", 360.0, "°"),
    1000.0
);
const BAND_CALC: &[Row] = brake_rows!(
    [],
    [
        Combo("Band Arrangement", BAND_SCHEMES, 0),
        Num("Lever Length a", 600.0, " mm"),
        Num("Arm b1", 300.0, " mm"),
        Num("Arm b2", 300.0, " mm")
    ],
    Num("Wrap Angle", 240.0, "°"),
    200.0
);

/// Drum Brake Calculator's pages.
pub(super) const DRUM_PAGES: &[Page] = &[Page("Calculation", DRUM_CALC)];
/// Disc Brake Calculator's pages.
pub(super) const DISC_PAGES: &[Page] = &[Page("Calculation", DISC_CALC)];
/// Cone Brake Calculator's pages.
pub(super) const CONE_PAGES: &[Page] = &[Page("Calculation", CONE_CALC)];
/// Band Brake Calculator's pages.
pub(super) const BAND_PAGES: &[Page] = &[Page("Calculation", BAND_CALC)];

const BEARING_CALC: &[Row] = &[
    Head("Calculation"),
    Radio(
        "Type of Calculation",
        &["Check Calculation", "Required Capacity"],
        0,
    ),
    Combo("Bearing Type", &["Ball", "Roller"], 0),
    Head("Loads"),
    Num("Radial Load (N)", 2000.0, " N"),
    Num("Axial Load (N)", 0.0, " N"),
    Num("Speed (rpm)", 1500.0, " rpm"),
    Num("Factor of Additional Forces", 1.0, ""),
    Head("Bearing"),
    Num("Basic Dynamic Load Rating C (N)", 20300.0, " N"),
    Num("Basic Static Load Rating C0 (N)", 11200.0, " N"),
    Num("Radial Factor X", 1.0, ""),
    Num("Axial Factor Y", 0.0, ""),
    Num("Static Radial Factor X0", 1.0, ""),
    Num("Static Axial Factor Y0", 0.0, ""),
    Head("Requirements"),
    Num("Life Adjustment Factors (D·E·F·G·H)", 1.0, ""),
    Num("Required Reliability (%)", 90.0, " %"),
    Num("Required Life (h)", 10000.0, " h"),
    Num("Required Static Safety", 1.0, ""),
];

/// Bearing Calculator's pages.
pub(super) const BEARING_PAGES: &[Page] = &[Page("Calculation", BEARING_CALC)];

// ---------------------------------------------------------------- the chain

/// One member of a chain in the panel.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChainRow {
    /// Nominal size, mm.
    pub nominal: f64,
    /// Upper deviation, mm.
    pub upper: f64,
    /// Lower deviation, mm.
    pub lower: f64,
    /// Increasing (else decreasing).
    pub increasing: bool,
    /// An ISO 286 tolerance class in place of the typed deviations: an
    /// index into [`FIT_CODES`] (0 = typed).
    pub fit: usize,
    /// The member the design calculation finds.
    pub resultant: bool,
}

/// The tolerance classes a member can take (0: the deviations as typed).
pub(super) fn fit_codes() -> Vec<&'static str> {
    let mut v = vec!["Typed"];
    v.extend(crate::drawing::fits::HOLES);
    v.extend(crate::drawing::fits::SHAFTS);
    v
}

/// The chain of the panel.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct ChainList {
    /// Members in order.
    pub rows: Vec<ChainRow>,
    /// What the Tolerance Analysis' faces last gave (its key).
    pub seen: String,
}

impl Default for ChainList {
    fn default() -> Self {
        let r = |nominal, upper, lower, increasing| ChainRow {
            nominal,
            upper,
            lower,
            increasing,
            fit: 0,
            resultant: false,
        };
        ChainList {
            rows: vec![
                r(60.0, 0.1, -0.1, true),
                r(20.0, 0.05, -0.05, false),
                r(39.5, 0.05, -0.05, false),
            ],
            seen: String::new(),
        }
    }
}

impl ChainList {
    /// The members as the core reads them.
    pub(super) fn members(&self) -> Result<Vec<Member>, String> {
        let codes = fit_codes();
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let name = format!("A{}", i + 1);
                let sense = if r.increasing {
                    Sense::Increasing
                } else {
                    Sense::Decreasing
                };
                let mut m = Member::new(&name, r.nominal, r.upper, r.lower, sense);
                if r.fit > 0
                    && let Some(code) = codes.get(r.fit)
                {
                    m = m.with_fit(code).ok_or_else(|| {
                        format!("{name}: {code} has no limits at {} mm", r.nominal)
                    })?;
                }
                if r.resultant {
                    m.role = Role::Resultant;
                }
                Ok(m)
            })
            .collect()
    }

    /// The list as numbers for a saved input (`design::Element::extra`).
    pub(super) fn to_extra(&self) -> std::collections::BTreeMap<String, f64> {
        let mut m = std::collections::BTreeMap::new();
        for (i, r) in self.rows.iter().enumerate() {
            m.insert(format!("m{i}.n"), r.nominal);
            m.insert(format!("m{i}.u"), r.upper);
            m.insert(format!("m{i}.l"), r.lower);
            m.insert(format!("m{i}.inc"), if r.increasing { 1.0 } else { 0.0 });
            m.insert(format!("m{i}.fit"), r.fit as f64);
            m.insert(format!("m{i}.res"), if r.resultant { 1.0 } else { 0.0 });
        }
        m
    }

    /// The list of a saved input (`None`: it holds no members).
    pub(super) fn from_extra(m: &std::collections::BTreeMap<String, f64>) -> Option<ChainList> {
        let mut rows = Vec::new();
        for i in 0.. {
            let Some(&nominal) = m.get(&format!("m{i}.n")) else {
                break;
            };
            let g = |s: &str| m.get(&format!("m{i}.{s}")).copied().unwrap_or(0.0);
            rows.push(ChainRow {
                nominal,
                upper: g("u"),
                lower: g("l"),
                increasing: g("inc") > 0.5,
                fit: g("fit").max(0.0) as usize,
                resultant: g("res") > 0.5,
            });
        }
        (!rows.is_empty()).then_some(ChainList {
            rows,
            seen: String::new(),
        })
    }

    /// Each member as an input line of the report.
    pub(super) fn input_lines(&self) -> Vec<(String, String)> {
        let codes = fit_codes();
        self.rows
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let tol = if r.fit > 0 {
                    codes.get(r.fit).copied().unwrap_or("").to_owned()
                } else {
                    format!("{:+.3} / {:+.3}", r.upper, r.lower)
                };
                (
                    format!("A{}", i + 1),
                    format!(
                        "{} {} mm {tol}{}",
                        if r.increasing { "+" } else { "−" },
                        fmt(r.nominal),
                        if r.resultant { " (resultant)" } else { "" }
                    ),
                )
            })
            .collect()
    }
}

fn fmt(v: f64) -> String {
    super::cam_picture::fmt(v)
}

/// Whether panel `d` holds a chain.
pub(super) fn has_chain(d: &PartDialog) -> bool {
    matches!(
        super::calc_window::which_of(d),
        Some(Calc::Tolerance | Calc::Stack)
    )
}

/// The chain list's rows (the `Note(CHAIN)` row of the panel).
pub(super) fn chain_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    let stack = super::calc_window::which_of(d) == Some(Calc::Stack);
    let design = !stack && d.index(0, "Type of Calculation") == 1;
    let g = if stack {
        crate::design::explain_mech::STACK
    } else {
        crate::design::explain_mech::TOLERANCE
    };
    super::explain::plabel_help(ui, CHAIN, Some(g));
    let codes = fit_codes();
    let tr = super::i18n::tr;
    let (du, dl) = (
        d.num(0, "Default Upper Deviation").unwrap_or(0.1),
        d.num(0, "Default Lower Deviation").unwrap_or(-0.1),
    );
    let list = &mut d.chain;
    let mut drop = None;
    let mut res = None;
    ui.vertical(|ui| {
        if stack && list.rows.is_empty() {
            ui.label(
                RichText::new(tr(
                    "Select the faces of the stack in order (each two make a member)",
                ))
                .weak(),
            );
        }
        for (i, r) in list.rows.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.label(format!("A{}", i + 1));
                if stack {
                    ui.label(format!(
                        "{} {} mm",
                        if r.increasing { "+" } else { "−" },
                        fmt(r.nominal)
                    ))
                    .on_hover_text(tr("Measured between the picked faces"));
                } else {
                    let sign = if r.increasing { "+" } else { "−" };
                    if ui
                        .small_button(sign)
                        .on_hover_text(tr(
                            "Increasing (+) or decreasing (−): click to turn the member round",
                        ))
                        .clicked()
                    {
                        r.increasing = !r.increasing;
                    }
                    ui.add(super::valuefield::ExprValue::new(&mut r.nominal).suffix(" mm"));
                }
                egui::ComboBox::from_id_salt(("chain_fit", i))
                    .selected_text(tr(codes.get(r.fit).copied().unwrap_or("Typed")))
                    .width(64.0)
                    .show_ui(ui, |ui| {
                        for (k, c) in codes.iter().enumerate() {
                            ui.selectable_value(&mut r.fit, k, tr(c));
                        }
                    });
                if design
                    && ui
                        .radio(r.resultant, "")
                        .on_hover_text(tr("The design finds the limits of the resultant member"))
                        .clicked()
                {
                    res = Some(i);
                }
                if !stack && ui.small_button("x").on_hover_text(tr("Delete")).clicked() {
                    drop = Some(i);
                }
            });
            if r.fit == 0 {
                ui.horizontal(|ui| {
                    ui.label("    es");
                    ui.add(super::valuefield::ExprValue::new(&mut r.upper).suffix(" mm"));
                    ui.label("ei");
                    ui.add(super::valuefield::ExprValue::new(&mut r.lower).suffix(" mm"));
                });
            }
        }
        if !stack
            && ui
                .small_button(format!("+ {}", tr("Add Dimension")))
                .clicked()
        {
            list.rows.push(ChainRow {
                nominal: 10.0,
                upper: du.max(0.05),
                lower: dl.min(-0.05),
                increasing: true,
                fit: 0,
                resultant: false,
            });
        }
    });
    ui.end_row();
    if let Some(i) = drop {
        list.rows.remove(i);
    }
    if let Some(i) = res {
        let on = !list.rows[i].resultant;
        for (k, r) in list.rows.iter_mut().enumerate() {
            r.resultant = on && k == i;
        }
    }
}

// ---------------------------------------------------------------- reading

fn n(v: &dyn Values, label: &str, default: f64) -> f64 {
    v.num(0, label).filter(|x| x.is_finite()).unwrap_or(default)
}

/// The brake kind of calculator `c`.
fn brake_kind(c: Calc) -> Option<BrakeKind> {
    Some(match c {
        Calc::Drum => BrakeKind::Drum,
        Calc::Disc => BrakeKind::Disc,
        Calc::ConeBrake => BrakeKind::Cone,
        Calc::Band => BrakeKind::Band,
        _ => return None,
    })
}

/// The brake of a panel.
pub(super) fn brake_of(c: Calc, v: &dyn Values) -> Brake {
    let kind = brake_kind(c).unwrap_or_default();
    let angle = if kind == BrakeKind::Band {
        n(v, "Wrap Angle", 240.0)
    } else {
        n(v, "Length by Angle", 100.0)
    };
    Brake {
        kind,
        solve: Solve::ALL
            .get(v.index(0, "Calculate"))
            .copied()
            .unwrap_or_default(),
        friction: n(v, "Friction Factor", 0.35),
        torque: n(v, "Brake Torque (N·m)", 100.0) * 1000.0,
        force: n(v, "Input Force (N)", 500.0),
        diameter: n(v, "Outside Diameter", 300.0),
        inside: n(v, "Inside Diameter", 150.0),
        count: n(v, "Number of Brakes", 1.0),
        surfaces: n(v, "Friction Surfaces", 2.0),
        lever: n(v, "Lever Length", 400.0),
        shoe_arm: n(v, "Shoe Arm", 150.0),
        friction_arm: n(v, "Friction Arm", 40.0),
        two_shoes: v.check(0, "Two Shoes"),
        cone_angle: n(v, "Cone Half Angle", 12.5),
        scheme: BandScheme::ALL
            .get(v.index(0, "Band Arrangement"))
            .copied()
            .unwrap_or_default(),
        band_a: n(v, "Lever Length a", 600.0),
        band_b1: n(v, "Arm b1", 300.0),
        band_b2: n(v, "Arm b2", 300.0),
        width: n(v, "Width", 60.0),
        angle,
        allowed_pressure: n(v, "Allowable Pressure (MPa)", 1.0),
        allowed_pv: n(v, "Allowable p·v (MPa·m/s)", 2.0),
        inertia: n(v, "Moment of Inertia (kg·m²)", 2.0),
        start_speed: n(v, "Start Speed (rpm)", 1000.0),
        end_speed: n(v, "End Speed (rpm)", 0.0),
        time: n(v, "Brake Time (s)", 3.0),
        torque_from_time: v.index(0, "Energy Calculation") == 1,
    }
}

/// The clamped hub of a panel.
pub(super) fn hub_of(c: Calc, v: &dyn Values) -> ClampHub {
    ClampHub {
        kind: if c == Calc::SlottedHub {
            HubKind::Slotted
        } else {
            HubKind::Separated
        },
        mode: match v.index(0, "Type of Strength Calculation") {
            0 => HubMode::HubLength,
            1 => HubMode::ShaftDiameter,
            _ => HubMode::Check,
        },
        torque: n(v, "Torque (N·m)", 300.0) * 1000.0,
        axial: n(v, "Axial Force (N)", 0.0),
        safety: n(v, "Safety Factor", 1.5),
        d: n(v, "Shaft Diameter", 40.0),
        length: n(v, "Hub Length", 60.0),
        dh: n(v, "Hub Outer Diameter", 90.0),
        bolt_distance: n(v, "Bolt Distance from Axis", 32.0),
        friction: n(v, "Friction Factor", 0.15),
        allowed_pressure: n(v, "Allowable Pressure (MPa)", 60.0),
        bolts: n(v, "Number of Joint Bolts", 4.0),
        bolt_d: n(v, "Bolt Diameter", 10.0),
        pitch: n(v, "Pitch", 1.5),
        bolt_yield: n(v, "Bolt Yield Strength (MPa)", 640.0),
        preload: n(v, "Bolt Preload (% of Yield)", 60.0),
    }
}

/// The closing dimension a panel requires.
pub(super) fn closing_of(v: &dyn Values) -> Closing {
    Closing {
        nominal: n(v, "Closing Nominal", 0.5),
        upper: n(v, "Closing Upper Deviation", 0.3),
        lower: n(v, "Closing Lower Deviation", 0.0),
    }
}

fn method_of(v: &dyn Values) -> Method {
    if v.index(0, "Method") == 1 {
        Method::Statistical
    } else {
        Method::WorstCase
    }
}

// ---------------------------------------------------------------- the panel

/// Whether row `label` is hidden in calculator `c`.
pub(super) fn hidden(c: Calc, v: &dyn Values, label: &str) -> bool {
    match c {
        Calc::Tolerance => {
            let check = v.index(0, "Type of Calculation") == 0;
            match label {
                "Closing Dimension"
                | "Closing Nominal"
                | "Closing Upper Deviation"
                | "Closing Lower Deviation"
                | "Tolerance Sharing" => check,
                _ => false,
            }
        }
        Calc::Drum | Calc::Disc | Calc::ConeBrake | Calc::Band => {
            let band = brake_of(c, v);
            match label {
                "Brake Time (s)" => !band.torque_from_time,
                "Arm b2" => !matches!(band.scheme, BandScheme::Differential | BandScheme::Summing),
                _ => false,
            }
        }
        _ => false,
    }
}

/// Rows shown disabled: the value the calculation finds, and options
/// without their logic.
pub(super) fn row_off(c: Calc, v: &dyn Values, label: &str) -> Option<&'static str> {
    const FOUND: &str = "Found by the calculation (see the results)";
    match c {
        Calc::Stack if label == "Tolerances from Part Dimensions" => Some(
            "Our parts keep tolerances on sketch dimensions, not on the distances between faces of an assembly: type each member's deviations (spec 3.5a §3)",
        ),
        Calc::Drum | Calc::Disc | Calc::ConeBrake | Calc::Band => {
            let solved = match brake_of(c, v).solve {
                Solve::Force => "Input Force (N)",
                Solve::Friction => "Friction Factor",
                Solve::Torque => "Brake Torque (N·m)",
                Solve::Diameter => "Outside Diameter",
            };
            (label == solved).then_some(FOUND)
        }
        Calc::SplitHub | Calc::SlottedHub => {
            let mode = hub_of(c, v).mode;
            let off = match mode {
                HubMode::HubLength => label == "Hub Length",
                HubMode::ShaftDiameter => matches!(label, "Hub Length" | "Shaft Diameter"),
                HubMode::Check => false,
            };
            off.then_some(FOUND)
        }
        _ => None,
    }
}

/// The values calculator `c` solves for in its current mode, by the label
/// of the disabled field that shows them ([`row_off`]'s FOUND rows); empty
/// when the calculation fails or nothing is solved.
pub(super) fn solved_values(c: Calc, v: &dyn Values) -> Vec<(&'static str, f64)> {
    match c {
        Calc::Drum | Calc::Disc | Calc::ConeBrake | Calc::Band => {
            let b = brake_of(c, v);
            let Ok(r) = b.calculate() else {
                return Vec::new();
            };
            vec![match b.solve {
                Solve::Force => ("Input Force (N)", r.force),
                Solve::Friction => ("Friction Factor", r.friction),
                Solve::Torque => ("Brake Torque (N·m)", r.torque / 1000.0),
                Solve::Diameter => ("Outside Diameter", r.diameter),
            }]
        }
        Calc::SplitHub | Calc::SlottedHub => {
            let h = hub_of(c, v);
            let Ok(r) = h.calculate() else {
                return Vec::new();
            };
            match h.mode {
                HubMode::HubLength => vec![("Hub Length", r.length)],
                HubMode::ShaftDiameter => vec![("Shaft Diameter", r.d), ("Hub Length", r.length)],
                HubMode::Check => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

/// Writes the solved values into their disabled fields, so a field the
/// calculation fills never shows a stale number (rounded to what the
/// results show, so the field does not flicker in the last digits).
pub(super) fn sync_solved(c: Calc, d: &mut PartDialog) {
    for (label, x) in solved_values(c, &*d) {
        if !x.is_finite() {
            continue;
        }
        let x = (x * 1e4).round() / 1e4;
        if d.num(0, label).is_none_or(|old| (old - x).abs() > 1e-9) {
            d.set_num(0, label, x);
        }
    }
}

fn status(ok: bool) -> Status {
    if ok { Status::Ok } else { Status::Fail }
}

fn mm(v: f64) -> String {
    format!("{v:.3} mm")
}

type Rows<'a> = (&'a mut Vec<ResultRow>, &'a mut Vec<String>);

/// The results of calculator `c` (a calculator of this module).
pub(super) fn rows(c: Calc, v: &dyn Values, out: Rows) -> Result<(), String> {
    match c {
        Calc::Tolerance | Calc::Stack => chain_rows(c, v, out),
        Calc::SplitHub | Calc::SlottedHub => hub_rows(c, v, out),
        Calc::Drum | Calc::Disc | Calc::ConeBrake | Calc::Band => brake_rows(c, v, out),
        Calc::BearingLife => bearing_rows(v, out),
        _ => Ok(()),
    }
}

fn limits_row(rows: &mut Vec<ResultRow>, label: &str, nominal: f64, lim: (f64, f64)) {
    rows.push(ResultRow::new(
        label,
        format!(
            "{:.3} … {:.3} mm ({:+.3} / {:+.3})",
            lim.1,
            lim.0,
            lim.0 - nominal,
            lim.1 - nominal
        ),
    ));
}

fn chain_rows(c: Calc, v: &dyn Values, (rows, warn): Rows) -> Result<(), String> {
    let default = ChainList::default();
    let list = v.chain().unwrap_or(&default);
    if c == Calc::Stack && list.rows.is_empty() {
        return Err(
            "select at least two parallel faces: the gap's, and the stack's between".into(),
        );
    }
    let members = list.members()?;
    let method = method_of(v);
    let design = c == Calc::Tolerance && v.index(0, "Type of Calculation") == 1;
    let (members, stack) = if design {
        let share = if v.index(0, "Tolerance Sharing") == 1 {
            Share::Precision
        } else {
            Share::Equal
        };
        let d = tolerance::design(&members, closing_of(v), method, share)?;
        for (i, m) in d.members.iter().enumerate() {
            let grade = d.grades[i].map_or_else(String::new, |g| format!(", within IT{g}"));
            rows.push(
                ResultRow::new(
                    format!("{} Limits", m.name),
                    format!(
                        "{} {:+.3} / {:+.3} mm (T {:.3}{grade})",
                        fmt(m.nominal),
                        m.upper,
                        m.lower,
                        d.tolerances[i]
                    ),
                )
                .formula(if list.rows.get(i).is_some_and(|r| r.resultant) {
                    "Tr = Tc − Σ T (worst case), √(Tc² − Σ T²) (statistical)".to_owned()
                } else {
                    "Ti = Tc · ii / Σ i".to_owned()
                }),
            );
        }
        (d.members, d.stack)
    } else {
        let s = tolerance::analyse(&members)?;
        (members, s)
    };
    rows.push(
        ResultRow::new("Closing Dimension", mm(stack.nominal))
            .formula("Nc = Σ N increasing − Σ N decreasing".to_owned()),
    );
    limits_row(
        rows,
        "Worst Case Limits",
        stack.nominal,
        (stack.max, stack.min),
    );
    rows.push(
        ResultRow::new("Worst Case Tolerance", mm(stack.tolerance)).formula("Tc = Σ T".to_owned()),
    );
    limits_row(
        rows,
        "Statistical Limits",
        stack.nominal,
        stack.rss_limits(),
    );
    rows.push(
        ResultRow::new("Statistical Tolerance", mm(stack.rss_tolerance))
            .formula("Tc,s = √Σ T²".to_owned()),
    );
    let shares: Vec<String> = members
        .iter()
        .zip(&stack.contributions)
        .map(|(m, (w, s))| format!("{} {w:.0} % / {s:.0} %", m.name))
        .collect();
    rows.push(ResultRow::new("Contributions", shares.join(", ")));
    if c == Calc::Stack || design {
        let need = closing_of(v);
        let (hi, lo) = (need.nominal + need.upper, need.nominal + need.lower);
        let (max, min) = match method {
            Method::WorstCase => (stack.max, stack.min),
            Method::Statistical => stack.rss_limits(),
        };
        let ok = min >= lo - 1e-9 && max <= hi + 1e-9;
        rows.push(
            ResultRow::new(
                "Within the Required Limits",
                format!(
                    "{} (required {lo:.3} … {hi:.3} mm)",
                    if ok { "Yes" } else { "No" }
                ),
            )
            .status(status(ok)),
        );
        if !ok {
            warn.push(format!(
                "the closing dimension {min:.3} … {max:.3} mm leaves the required {lo:.3} … {hi:.3} mm"
            ));
        }
    }
    if stack.min < 0.0 && stack.max > 0.0 {
        warn.push("the closing dimension can be a clearance or an interference".into());
    }
    Ok(())
}

fn hub_rows(c: Calc, v: &dyn Values, (rows, warn): Rows) -> Result<(), String> {
    let h = hub_of(c, v);
    let r = h.calculate()?;
    rows.push(
        ResultRow::new("Bolt Force", format!("{:.0} N", r.bolt_force))
            .formula(format!("Fb = k Sy,b A3, A3 = {:.1} mm²", r.core)),
    );
    rows.push(
        ResultRow::new("Clamping Force", format!("{:.0} N", r.clamping)).formula(
            if c == Calc::SlottedHub {
                "W = z Fb (c + Dh/2) / (Dh/2)"
            } else {
                "W = z Fb"
            }
            .to_owned(),
        ),
    );
    match h.mode {
        HubMode::HubLength => rows.push(
            ResultRow::new("Hub Length", format!("{:.1} mm", r.length))
                .formula("L = W / (d pA)".to_owned()),
        ),
        HubMode::ShaftDiameter => {
            rows.push(
                ResultRow::new("Shaft Diameter", format!("{:.1} mm", r.d))
                    .formula("d = 2T / √((μπW / nS)² − Fa²)".to_owned()),
            );
            rows.push(ResultRow::new("Hub Length", format!("{:.1} mm", r.length)));
        }
        HubMode::Check => {}
    }
    let p_ok = r.pressure <= h.allowed_pressure * (1.0 + 1e-9);
    rows.push(
        ResultRow::new("Bore Pressure", format!("{:.1} MPa", r.pressure))
            .formula("p = W / (d L)".to_owned())
            .status(status(p_ok)),
    );
    rows.push(
        ResultRow::new(
            "Torque Capacity",
            format!("{:.1} N·m", r.torque_capacity / 1000.0),
        )
        .formula("Tf = μ π W d / 2".to_owned()),
    );
    rows.push(ResultRow::new(
        "Axial Capacity",
        format!("{:.0} N", r.axial_capacity),
    ));
    let s_ok = r.slip_safety >= h.safety * (1.0 - 1e-9);
    rows.push(
        ResultRow::new(
            "Slip Safety",
            if r.slip_safety.is_finite() {
                format!("{:.2} (required {})", r.slip_safety, fmt(h.safety))
            } else {
                "∞".into()
            },
        )
        .formula("s = μ π W / √((2T/d)² + Fa²)".to_owned())
        .status(status(s_ok)),
    );
    rows.push(ResultRow::new(
        "Shortest Hub",
        format!("{:.1} mm", r.min_length),
    ));
    if r.min_d.is_finite() {
        rows.push(ResultRow::new(
            "Smallest Shaft",
            format!("{:.1} mm", r.min_d),
        ));
    }
    if !p_ok {
        warn.push(format!(
            "the bore pressure {:.1} MPa exceeds the allowable {:.1} MPa",
            r.pressure, h.allowed_pressure
        ));
    }
    if !s_ok {
        warn.push("the hub slips: more or larger bolts, a longer lever or more friction".into());
    }
    if h.preload > 80.0 {
        warn.push(
            "a preload above 80 % of the yield leaves nothing for the tightening torsion".into(),
        );
    }
    Ok(())
}

fn brake_rows(c: Calc, v: &dyn Values, (rows, warn): Rows) -> Result<(), String> {
    let b = brake_of(c, v);
    let r = b.calculate()?;
    let formula = crate::design::explain::formula(generator(c), "Brake Torque")
        .map_or("", |f| f.formula)
        .to_owned();
    let found = |s: Solve| {
        if b.solve == s {
            Status::Ok
        } else {
            Status::Info
        }
    };
    rows.push(
        ResultRow::new("Brake Torque", format!("{:.1} N·m", r.torque / 1000.0))
            .formula(formula)
            .status(found(Solve::Torque)),
    );
    rows.push(
        ResultRow::new("Input Force", format!("{:.1} N", r.force)).status(found(Solve::Force)),
    );
    rows.push(
        ResultRow::new("Friction Factor", format!("{:.3}", r.friction))
            .status(found(Solve::Friction)),
    );
    rows.push(
        ResultRow::new("Outside Diameter", format!("{:.1} mm", r.diameter))
            .status(found(Solve::Diameter)),
    );
    match b.kind {
        BrakeKind::Drum => {
            for (i, nf) in r.normal.iter().enumerate() {
                rows.push(ResultRow::new(
                    format!("Shoe {} Normal Force", i + 1),
                    format!("{nf:.0} N"),
                ));
            }
        }
        BrakeKind::Disc => rows.push(
            ResultRow::new("Friction Radius", format!("{:.1} mm", r.radius))
                .formula("rf = 2/3 (R³ − r³)/(R² − r²)".to_owned()),
        ),
        BrakeKind::Cone => rows.push(ResultRow::new(
            "Normal Force",
            format!("{:.0} N", r.normal.first().copied().unwrap_or(0.0)),
        )),
        BrakeKind::Band => {
            if let Some((t1, t2)) = r.tensions {
                rows.push(
                    ResultRow::new("Band Tensions", format!("T1 {t1:.0} N, T2 {t2:.0} N"))
                        .formula("T1 / T2 = e^(fθ)".to_owned()),
                );
            }
        }
    }
    let p_ok = r.pressure <= b.allowed_pressure * (1.0 + 1e-9);
    rows.push(
        ResultRow::new("Lining Pressure", format!("{:.3} MPa", r.pressure)).status(status(p_ok)),
    );
    rows.push(ResultRow::new("Rim Speed", format!("{:.2} m/s", r.speed)));
    let pv_ok = r.pv <= b.allowed_pv * (1.0 + 1e-9);
    rows.push(ResultRow::new("p·v", format!("{:.2} MPa·m/s", r.pv)).status(status(pv_ok)));
    rows.push(
        ResultRow::new("Energy", format!("{:.0} J", r.energy))
            .formula("E = J (ω1² − ω2²) / 2".to_owned()),
    );
    if b.torque_from_time {
        rows.push(
            ResultRow::new(
                "Torque Needed",
                format!("{:.1} N·m in {} s", r.torque_needed / 1000.0, fmt(b.time)),
            )
            .formula("T = J (ω1 − ω2) / t".to_owned())
            .status(status(r.torque_needed <= r.torque * (1.0 + 1e-9))),
        );
        if r.torque_needed > r.torque * (1.0 + 1e-9) {
            warn.push(format!(
                "the brake gives {:.1} N·m; stopping in {} s needs {:.1} N·m",
                r.torque / 1000.0,
                fmt(b.time),
                r.torque_needed / 1000.0
            ));
        }
    } else {
        rows.push(
            ResultRow::new(
                "Brake Time",
                if r.time.is_finite() {
                    format!("{:.2} s", r.time)
                } else {
                    "∞".into()
                },
            )
            .formula("t = J (ω1 − ω2) / T".to_owned()),
        );
    }
    rows.push(
        ResultRow::new(
            "Specific Braking Power",
            format!("{:.4} W/mm²", r.specific_power),
        )
        .formula(format!(
            "q = E / (t A); steady braking about {WOOD_ON_IRON_HEAT:.4} W/mm² (wood on iron)"
        )),
    );
    if !p_ok {
        warn.push(format!(
            "the lining pressure {:.3} MPa exceeds the allowable {:.3} MPa",
            r.pressure, b.allowed_pressure
        ));
    }
    if !pv_ok {
        warn.push(format!(
            "p·v {:.2} exceeds the allowable {:.2} MPa·m/s",
            r.pv, b.allowed_pv
        ));
    }
    if r.self_locking {
        warn.push("the brake locks itself: it grabs without the input force".into());
    }
    if b.kind == BrakeKind::Cone && b.cone_angle < 10.0 {
        warn.push("a cone under 10° may stick (Kimball and Barr §164)".into());
    }
    Ok(())
}

fn bearing_rows(v: &dyn Values, (rows, warn): Rows) -> Result<(), String> {
    use crate::design::bearing;
    let kind = if v.index(0, "Bearing Type") == 1 {
        bearing::Kind::Roller
    } else {
        bearing::Kind::Ball
    };
    let extra = n(v, "Factor of Additional Forces", 1.0);
    let (fr, fa) = (
        n(v, "Radial Load (N)", 2000.0) * extra,
        n(v, "Axial Load (N)", 0.0) * extra,
    );
    let need = n(v, "Required Life (h)", 10000.0);
    let b = bearing::check(
        fr,
        fa,
        n(v, "Radial Factor X", 1.0),
        n(v, "Axial Factor Y", 0.0),
        n(v, "Basic Dynamic Load Rating C (N)", 20300.0),
        n(v, "Speed (rpm)", 1500.0),
        kind,
        n(v, "Life Adjustment Factors (D·E·F·G·H)", 1.0),
        n(v, "Required Reliability (%)", 90.0) / 100.0,
        need,
    )?;
    let required = v.index(0, "Type of Calculation") == 1;
    rows.push(
        ResultRow::new("Equivalent Load Fe", format!("{:.1} N", b.fe))
            .formula("Fe = X Fr + Y Fa".to_owned()),
    );
    rows.push(
        ResultRow::new("Required C", format!("{:.0} N", b.required_c)).status(if required {
            Status::Ok
        } else {
            Status::Info
        }),
    );
    if !required {
        rows.push(
            ResultRow::new(
                "Basic Life L10",
                format!("{:.2} million revolutions, {:.0} h", b.l10, b.l10_hours),
            )
            .formula("L10 = (C / Fe)^m".to_owned()),
        );
        let ok = b.adjusted_hours >= need;
        rows.push(
            ResultRow::new(
                "Adjusted Life",
                format!("{:.0} h (required {need:.0} h)", b.adjusted_hours),
            )
            .status(status(ok)),
        );
        if !ok {
            warn.push(format!(
                "the bearing lasts {:.0} h, {need:.0} h are required",
                b.adjusted_hours
            ));
        }
    }
    let p0 = fr
        .max(n(v, "Static Radial Factor X0", 1.0) * fr + n(v, "Static Axial Factor Y0", 0.0) * fa);
    let c0 = n(v, "Basic Static Load Rating C0 (N)", 11200.0);
    if p0 > 0.0 && c0 > 0.0 {
        let s0 = c0 / p0;
        let need0 = n(v, "Required Static Safety", 1.0);
        let ok = s0 >= need0;
        rows.push(
            ResultRow::new(
                "Static Safety",
                format!("{s0:.2} (required {})", fmt(need0)),
            )
            .formula("s0 = C0 / P0, P0 = max(Fr, X0 Fr + Y0 Fa)".to_owned())
            .status(status(ok)),
        );
        if !ok {
            warn.push(format!("the static safety {s0:.2} is below {}", fmt(need0)));
        }
    }
    Ok(())
}

/// The generator id (explanations, records) of calculator `c`.
pub(super) fn generator(c: Calc) -> &'static str {
    use crate::design::explain_mech as ex;
    match c {
        Calc::Tolerance => ex::TOLERANCE,
        Calc::Stack => ex::STACK,
        Calc::SplitHub => ex::SPLIT_HUB,
        Calc::SlottedHub => ex::SLOTTED_HUB,
        Calc::Drum => ex::DRUM,
        Calc::Disc => ex::DISC,
        Calc::ConeBrake => ex::CONE_BRAKE,
        Calc::Band => ex::BAND,
        _ => ex::BEARING_CALC,
    }
}

impl super::CadCraftApp {
    /// Once a frame while Tolerance Analysis is open: the picked faces make
    /// the stack's members (their positions along the first face's normal),
    /// keeping each member's typed deviations.
    pub(super) fn stack_follow(&mut self) {
        if let Some(d) = self.part_planned.as_mut()
            && let Some(c) = super::calc_window::which_of(d)
        {
            sync_solved(c, d);
        }
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        if super::calc_window::which_of(d) != Some(Calc::Stack) {
            return;
        }
        let refs: Vec<crate::assembly::GeomRef> = d.refs.get("stack").cloned().unwrap_or_default();
        let key = format!("{refs:?}");
        if d.chain.seen == key {
            return;
        }
        let Some(a) = self.assembly() else {
            return;
        };
        let mut planes = Vec::new();
        for g in &refs {
            let Some(o) = a.find(g.occurrence()) else {
                continue;
            };
            if let Ok(crate::assembly::relation::Geom::Plane { p, n }) =
                self.asm_local_in(a, g).map(|x| x.moved(&o.transform))
            {
                planes.push((p, n));
            }
        }
        let (du, dl) = (
            d.num(0, "Default Upper Deviation").unwrap_or(0.1),
            d.num(0, "Default Lower Deviation").unwrap_or(-0.1),
        );
        let old = d.chain.rows.clone();
        let mut warn = None;
        let rows = if let Some(&(_, n0)) = planes.first() {
            let dir = n0.normalize();
            let mut pos: Vec<f64> = planes.iter().map(|(p, _)| p.coords.dot(&dir)).collect();
            // Measured from the first face towards the last: the gap comes
            // out positive.
            if pos.last().zip(pos.first()).is_some_and(|(l, f)| l < f) {
                pos.iter_mut().for_each(|v| *v = -*v);
            }
            if planes
                .iter()
                .any(|(_, n)| n.normalize().cross(&dir).norm() > 1e-3)
            {
                warn = Some("Tolerance Analysis: the faces must be parallel".to_owned());
            }
            let tols: Vec<(f64, f64)> = (0..pos.len())
                .map(|k| old.get(k).map_or((du, dl), |r| (r.upper, r.lower)))
                .collect();
            tolerance::from_positions(&pos, &tols)
                .map(|ms| {
                    ms.iter()
                        .enumerate()
                        .map(|(k, m)| ChainRow {
                            nominal: (m.nominal * 1e4).round() / 1e4,
                            upper: m.upper,
                            lower: m.lower,
                            increasing: m.sense == Sense::Increasing,
                            fit: old.get(k).map_or(0, |r| r.fit),
                            resultant: false,
                        })
                        .collect()
                })
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        if let Some(w) = warn {
            self.file_status = Some(Err(w));
        }
        if let Some(d) = self.part_planned.as_mut() {
            d.chain.rows = rows;
            d.chain.seen = key;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::calc_window::tests::Panel;

    /// The chain list goes through a saved input unchanged.
    #[test]
    fn chain_round_trip() {
        let mut c = ChainList::default();
        c.rows[1].fit = 3;
        c.rows[2].resultant = true;
        let back = ChainList::from_extra(&c.to_extra()).unwrap();
        assert_eq!(back.rows, c.rows);
        assert_eq!(back.input_lines().len(), 3);
    }

    /// The default chain closes to 0.5 mm, 0.4 mm worst case.
    #[test]
    fn default_chain() {
        let p = Panel::of(Calc::Tolerance);
        let mut rows = Vec::new();
        let mut warn = Vec::new();
        rows_of(Calc::Tolerance, &p, &mut rows, &mut warn);
        let close = rows
            .iter()
            .find(|r| r.label == "Closing Dimension")
            .unwrap();
        assert_eq!(close.value, "0.500 mm");
        let t = rows
            .iter()
            .find(|r| r.label == "Worst Case Tolerance")
            .unwrap();
        assert_eq!(t.value, "0.400 mm");
    }

    fn rows_of(c: Calc, p: &Panel, out: &mut Vec<ResultRow>, warn: &mut Vec<String>) {
        super::rows(c, p, (out, warn)).unwrap();
    }

    /// The solved brake value is the one shown disabled.
    #[test]
    fn solved_field_is_off() {
        let mut p = Panel::of(Calc::Band);
        assert!(row_off(Calc::Band, &p, "Brake Torque (N·m)").is_some());
        p.idx.insert("Calculate".into(), 0);
        assert!(row_off(Calc::Band, &p, "Input Force (N)").is_some());
        assert!(row_off(Calc::Band, &p, "Brake Torque (N·m)").is_none());
        assert!(hidden(Calc::Band, &p, "Arm b2"));
    }

    /// Every disabled solved field gets a value, and that value is the
    /// result's (never the stale typed one).
    #[test]
    fn solved_values_fill_the_disabled_fields() {
        for c in [Calc::Drum, Calc::Disc, Calc::ConeBrake, Calc::Band] {
            for k in 0..4 {
                let mut p = Panel::of(c);
                p.idx.insert("Calculate".into(), k);
                let got = solved_values(c, &p);
                // A mode the defaults cannot solve (a cone's friction past
                // its limits) shows the error in the results instead.
                if brake_of(c, &p).calculate().is_err() {
                    assert!(got.is_empty());
                    continue;
                }
                assert_eq!(got.len(), 1, "{c:?} mode {k}");
                let (label, x) = got[0];
                assert!(row_off(c, &p, label).is_some(), "{c:?} {label}");
                assert!(x.is_finite() && x > 0.0, "{c:?} {label} = {x}");
            }
        }
        // Band brake solving the torque: the shown torque is the result's.
        let mut p = Panel::of(Calc::Band);
        p.nums.insert("Brake Torque (N·m)".into(), 12345.0);
        let (_, t) = solved_values(Calc::Band, &p)[0];
        let mut rows = Vec::new();
        rows_of(Calc::Band, &p, &mut rows, &mut Vec::new());
        let shown = rows.iter().find(|r| r.label == "Brake Torque").unwrap();
        assert_eq!(shown.value, format!("{t:.1} N·m"));
        assert!((t - 12345.0).abs() > 1.0);
        for c in [Calc::SplitHub, Calc::SlottedHub] {
            for (k, n) in [(0, 1), (1, 2), (2, 0)] {
                let mut p = Panel::of(c);
                p.idx.insert("Type of Strength Calculation".into(), k);
                let got = solved_values(c, &p);
                assert_eq!(got.len(), n, "{c:?} mode {k}");
                for (label, _) in got {
                    assert!(row_off(c, &p, label).is_some(), "{c:?} {label}");
                }
            }
        }
    }
}
