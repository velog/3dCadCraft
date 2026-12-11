//! Extension, Torsion and Belleville Spring generators (spec
//! 6.2-design-calculators §3.5b–d): their pages (rule 15, Inventor's Design
//! and Calculation tabs), the panel's values read into a spring
//! (`design::extension_spring`, `design::torsion_spring`,
//! `design::disc_spring`), the rows that follow from the others written into
//! their greyed fields, the Results, OK and the live preview. The springs are
//! generated without any pick (the assembly's origin, Z up); a picked axis
//! and start plane seat them by relationships and propose sizes (a pin's
//! diameter, the distance between two planes).
//!
//! The Compression Spring keeps its calculation in `gear_key`; its picture
//! and preview are shared here.

use eframe::egui;
use std::f64::consts::{PI, TAU};
use std::sync::{Arc, Mutex, OnceLock};

use super::asm_planned::AsmPlanned;
use super::gear_key::Lines;
use super::part_planned::{Page, PartDialog, Planned, Row};
use crate::command::flow::PickKind;
use crate::design::disc_spring::{Disc, DiscSet, Stacking};
use crate::design::explain_springs::{BELLEVILLE, EXTENSION, TORSION};
use crate::design::extension_spring::{ExtensionSpring, Hook, HookType};
use crate::design::record::Status;
use crate::design::spring_model::SpringModel;
use crate::design::torsion_spring::{
    Arm, ArmType, E_SPRING_STEEL, SAFE_BENDING_STRESS, TorsionSpring,
};
use crate::document::DocumentData;
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

use Row::{Check, Combo, Head, Num, Sel};

const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
/// An axis: a cylindrical face, a circular edge or an axis.
const AXIS: &[PickKind] = &[PickKind::Face, PickKind::Edge, PickKind::Axis];

const DIAMETER: &[&str] = &["Outer", "Median", "Inner"];
const HOOKS: &[&str] = &[
    "Half Loop",
    "Full Loop",
    "Full Loop Raised",
    "Double Loop",
    "Non-specified",
];
const ARMS: &[&str] = &[
    "Tangential Straight",
    "Radial External",
    "Axial Straight",
    "Radial Internal",
];
const CURVATURE: &[&str] = &["None", "Wahl", "Goehner", "Bergstraesser"];

const EXT_DESIGN: &[Row] = &[
    Sel(
        "axis",
        "Axis",
        "select the spring's axis: a cylindrical face, circular edge or axis (optional)",
        AXIS,
    ),
    Sel(
        "start",
        "Start Plane",
        "select the start plane (optional)",
        PLANE,
    ),
    Sel(
        "end",
        "End Plane",
        "select the end plane (optional: its distance is the installed length)",
        PLANE,
    ),
    Head("Model"),
    Combo(
        "Installed Length",
        &["Free", "Min. Load", "Work Load", "Max. Load", "Custom"],
        0,
    ),
    Num("Model Length", 46.4, " mm"),
    Combo("Coil Direction", &["Right", "Left"], 0),
    Head("Spring Wire"),
    Num("Wire Diameter", 1.6, " mm"),
    Head("Spring Diameter"),
    Combo("Spring Diameter", DIAMETER, 0),
    Num("Outer Diameter", 16.0, " mm"),
    Num("Mean Diameter", 14.4, " mm"),
    Num("Inner Diameter", 12.8, " mm"),
    Head("Start"),
    Combo("Hook Start", HOOKS, 1),
    Num("Hook Length Start", 12.8, " mm"),
    Head("End"),
    Combo("Hook End", HOOKS, 1),
    Num("Hook Length End", 12.8, " mm"),
    Head("Spring Length"),
    Combo(
        "Length Inputs",
        &[
            "L0 from n and hooks",
            "n from L0 and hooks",
            "Hooks from L0 and n",
        ],
        0,
    ),
    Num("Loose Spring Length", 46.4, " mm"),
    Num("Active Coils", 12.0, ""),
    Num("Coil Pitch", 1.6, " mm"),
];

const EXT_CALC: &[Row] = &[
    Combo(
        "Type of Strength Calculation",
        &[
            "Spring Check Calculation",
            "Work Forces Calculation",
            "Extension Spring Design",
        ],
        0,
    ),
    Combo("Method of Stress Curvature Correction", CURVATURE, 0),
    Head("Spring Prestress"),
    Combo("Pre-stress", &["With Pre-stress", "Without Pre-stress"], 0),
    Num("Initial Tension (N)", 5.0, " N"),
    Head("Loads"),
    Num("Minimum Load (N)", 20.0, " N"),
    Num("Working Load (N)", 60.0, " N"),
    Head("Assembly Dimensions"),
    Num("Installed Length (mm)", 54.3, " mm"),
    Num("Working Length (mm)", 75.5, " mm"),
    Head("Spring Material"),
    Num("Shear Modulus G (MPa)", 82_737.0, " MPa"),
    Num("Allowed Stress (MPa)", 0.0, " MPa"),
    Num("Density (kg/m³)", 7850.0, " kg/m³"),
    Row::Button("Calculate"),
];

/// Extension Spring's pages.
pub(super) const EXT_PAGES: &[Page] = &[Page("Design", EXT_DESIGN), Page("Calculation", EXT_CALC)];

const TOR_DESIGN: &[Row] = &[
    Sel(
        "axis",
        "Axis",
        "select the spring's axis: a pin's cylindrical face, circular edge or axis (optional)",
        AXIS,
    ),
    Sel(
        "start",
        "Start Plane",
        "select the start plane (optional)",
        PLANE,
    ),
    Head("Model"),
    Combo(
        "Model",
        &["Free", "Min. Load", "Working Load", "Max. Load", "Custom"],
        0,
    ),
    Num("Angle Between Spring Arms", 90.0, "°"),
    Combo("Coil Direction", &["Right", "Left"], 0),
    Head("Spring Wire"),
    Num("Wire Diameter", 2.5, " mm"),
    Head("Spring Diameter"),
    Combo("Spring Diameter", DIAMETER, 0),
    Num("Outer Diameter", 22.5, " mm"),
    Num("Mean Diameter", 20.0, " mm"),
    Num("Inner Diameter", 17.5, " mm"),
    Head("Start Arm"),
    Combo("Start Arm", ARMS, 0),
    Num("Arm Length Start", 25.0, " mm"),
    Num("Bending Radius Start", 3.0, " mm"),
    Head("End Arm"),
    Combo("End Arm", ARMS, 0),
    Num("Arm Length End", 25.0, " mm"),
    Num("Bending Radius End", 3.0, " mm"),
    Head("Spring Length"),
    Combo("Length Inputs", &["L0 from t and n", "n from L0 and t"], 0),
    Num("Loose Spring Length", 18.125, " mm"),
    Check("Close Pitch", true),
    Num("Coil Pitch", 2.5, " mm"),
    Num("Active Coils", 6.25, ""),
];

const TOR_CALC: &[Row] = &[
    Combo(
        "Type of Strength Calculation",
        &[
            "Spring Check Calculation",
            "Work Forces Calculation",
            "Torsion Spring Design",
        ],
        0,
    ),
    Combo(
        "Direction of Spring Load",
        &["Load Coils the Spring", "Load Uncoils the Spring"],
        0,
    ),
    Combo("Method of Stress Curvature Correction", CURVATURE, 0),
    Head("Loads"),
    Num("Minimum Torque (N·mm)", 200.0, " N·mm"),
    Num("Working Torque (N·mm)", 500.0, " N·mm"),
    Head("Assembly Dimensions"),
    Num("Minimum Angle (°)", 11.3, "°"),
    Num("Working Angle (°)", 28.4, "°"),
    Head("Spring Mounting"),
    Num("Rod Diameter", 0.0, " mm"),
    Head("Spring Material"),
    Num("Modulus of Elasticity E (MPa)", E_SPRING_STEEL, " MPa"),
    Num("Allowed Bending Stress (MPa)", 0.0, " MPa"),
    Num("Density (kg/m³)", 7850.0, " kg/m³"),
    Row::Button("Calculate"),
];

/// Torsion Spring's pages.
pub(super) const TOR_PAGES: &[Page] = &[Page("Design", TOR_DESIGN), Page("Calculation", TOR_CALC)];

const BELL_DESIGN: &[Row] = &[
    Head("Dimensions"),
    Combo("Spring Type", &["Custom", "ANSI", "DIN", "CSN"], 0),
    Num("Outside Diameter", 40.0, " mm"),
    Num("Inside Diameter", 20.4, " mm"),
    Num("Thickness", 2.0, " mm"),
    Num("Free Height", 3.0, " mm"),
    Head("Spring Set"),
    Check("Spring Set", false),
    Combo(
        "Stacking",
        &[
            "Stacking in Parallel",
            "Stacking in Series",
            "Stacking in Series and Parallel",
        ],
        1,
    ),
    Num("Number of Springs in Series", 4.0, ""),
    Num("Number of Springs in Parallel", 2.0, ""),
    Head("Placement"),
    Sel(
        "axis",
        "Axis",
        "select the set's axis: a bolt's cylindrical face, circular edge or axis (optional)",
        AXIS,
    ),
    Sel(
        "start",
        "Start Plane",
        "select the start plane (optional)",
        PLANE,
    ),
    Check("Flip", false),
    Check("Mate", true),
    Combo(
        "Single-disk Installed Height",
        &["Unloaded State", "Loaded State", "Custom State"],
        0,
    ),
    Num("Installed Height", 3.0, " mm"),
];

const BELL_CALC: &[Row] = &[
    Combo(
        "Type of Strength Calculation",
        &[
            "Calculation of Force for a Spring",
            "Calculation of Spring Deflection",
            "Design of Set for Specified Loading Force",
            "Design of Set for Specified Stroke",
            "Calculation of Set Deflection",
            "Calculation of Force for a Spring Set",
        ],
        0,
    ),
    Head("Loads"),
    Num("Loading Force (N)", 1000.0, " N"),
    Head("Dimensions"),
    Num("Washer Deflection", 0.5, " mm"),
    Num("Allowable Spring Deflection", 0.75, ""),
    Head("Belleville Washer Material"),
    Num("Modulus of Elasticity E (MPa)", E_SPRING_STEEL, " MPa"),
    Num("Poisson's Ratio", 0.3, ""),
    Row::Button("Calculate"),
];

/// Belleville Spring's pages.
pub(super) const BELL_PAGES: &[Page] =
    &[Page("Design", BELL_DESIGN), Page("Calculation", BELL_CALC)];

/// Which spring generator a panel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Which {
    Compression,
    Extension,
    Torsion,
    Belleville,
}

impl Which {
    /// The command's title (the Undo label, the part's name).
    pub(super) fn title(self) -> &'static str {
        match self {
            Which::Compression => "Compression Spring",
            Which::Extension => "Extension Spring",
            Which::Torsion => "Torsion Spring",
            Which::Belleville => "Belleville Spring",
        }
    }

    /// The generator's command id (`design::Element::command`).
    pub(super) fn id(self) -> &'static str {
        match self {
            Which::Compression => super::gear_key::SPRING_ID,
            Which::Extension => EXTENSION,
            Which::Torsion => TORSION,
            Which::Belleville => BELLEVILLE,
        }
    }

    /// The panel of a command id.
    pub(super) fn of_id(id: &str) -> Option<AsmPlanned> {
        Some(match id {
            EXTENSION => AsmPlanned::ExtensionSpring,
            TORSION => AsmPlanned::TorsionSpring,
            BELLEVILLE => AsmPlanned::BellevilleSpring,
            _ => return None,
        })
    }
}

/// Which spring panel `d` is.
pub(super) fn which_of(d: &PartDialog) -> Option<Which> {
    match d.kind {
        Planned::Asm(AsmPlanned::CompressionSpring) => Some(Which::Compression),
        Planned::Asm(AsmPlanned::ExtensionSpring) => Some(Which::Extension),
        Planned::Asm(AsmPlanned::TorsionSpring) => Some(Which::Torsion),
        Planned::Asm(AsmPlanned::BellevilleSpring) => Some(Which::Belleville),
        _ => None,
    }
}

fn n0(d: &PartDialog, label: &str) -> f64 {
    d.num(0, label).unwrap_or(0.0)
}
fn n1(d: &PartDialog, label: &str) -> f64 {
    d.num(1, label).unwrap_or(0.0)
}

/// Outer, mean and inner diameter from the one typed (Spring Diameter).
pub(super) fn diameters(d: &PartDialog) -> (f64, f64, f64) {
    let w = n0(d, "Wire Diameter");
    match d.index(0, "Spring Diameter") {
        0 => {
            let o = n0(d, "Outer Diameter");
            (o, o - w, o - 2.0 * w)
        }
        1 => {
            let m = n0(d, "Mean Diameter");
            (m + w, m, m - w)
        }
        _ => {
            let i = n0(d, "Inner Diameter");
            (i + 2.0 * w, i + w, i)
        }
    }
}

/// The diameter row Spring Diameter makes the input.
fn diameter_row(d: &PartDialog) -> &'static str {
    ["Outer Diameter", "Mean Diameter", "Inner Diameter"][d.index(0, "Spring Diameter").min(2)]
}

/// Sets the spring's inner diameter to `inner` through the row that is typed.
fn set_inner(d: &mut PartDialog, inner: f64) {
    let w = n0(d, "Wire Diameter");
    let (row, v) = match d.index(0, "Spring Diameter") {
        0 => ("Outer Diameter", inner + 2.0 * w),
        1 => ("Mean Diameter", inner + w),
        _ => ("Inner Diameter", inner),
    };
    d.set_num(0, row, round2(v));
}

fn round2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

// ------------------------------------------------------------- extension

/// The extension spring of panel `d` (the Length Inputs applied).
pub(super) fn extension_of(d: &PartDialog) -> ExtensionSpring {
    let wire = n0(d, "Wire Diameter");
    let pre = d.index(1, "Pre-stress") == 0;
    let hook = |kind: &str, len: &str| Hook {
        kind: HookType::ALL
            .get(d.index(0, kind))
            .copied()
            .unwrap_or_default(),
        length: n0(d, len),
    };
    let mut s = ExtensionSpring {
        wire,
        mean_diameter: diameters(d).1,
        active: n0(d, "Active Coils"),
        pitch: if pre { wire } else { n0(d, "Coil Pitch") },
        hooks: [
            hook("Hook Start", "Hook Length Start"),
            hook("Hook End", "Hook Length End"),
        ],
        initial_tension: if pre {
            n1(d, "Initial Tension (N)")
        } else {
            0.0
        },
        g: n1(d, "Shear Modulus G (MPa)"),
        right_hand: d.index(0, "Coil Direction") == 0,
    };
    let l0 = n0(d, "Loose Spring Length");
    match d.index(0, "Length Inputs") {
        1 => {
            let hooks = s.hooks[0].added() + s.hooks[1].added();
            s.active = (l0 - hooks - s.wire) / s.pitch.max(1e-9);
        }
        2 => {
            let both = l0 - s.body_length();
            let counted = s.hooks.iter().filter(|h| h.kind != HookType::None).count();
            for h in &mut s.hooks {
                if h.kind != HookType::None {
                    h.length = both / counted.max(1) as f64;
                }
            }
        }
        _ => {}
    }
    s
}

/// The extension spring's working values.
#[derive(Clone, Copy, Debug)]
pub(super) struct ExtCalc {
    pub l0: f64,
    pub f1: f64,
    pub f8: f64,
    pub l1: f64,
    pub l8: f64,
    pub allowed: f64,
    pub flim: f64,
    pub llim: f64,
}

fn ext_calc(d: &PartDialog, s: &ExtensionSpring) -> ExtCalc {
    let l0 = s.free_length();
    let typed = n1(d, "Allowed Stress (MPa)");
    let allowed = if typed > 0.0 { typed } else { s.safe_stress() };
    let flim = s.load_at_stress(allowed);
    let (f1, f8, l1, l8) = if d.index(1, "Type of Strength Calculation") == 1 {
        let (l1, l8) = (n1(d, "Installed Length (mm)"), n1(d, "Working Length (mm)"));
        (s.load_at(l1 - l0), s.load_at(l8 - l0), l1, l8)
    } else {
        let (f1, f8) = (n1(d, "Minimum Load (N)"), n1(d, "Working Load (N)"));
        (f1, f8, l0 + s.extension(f1), l0 + s.extension(f8))
    };
    ExtCalc {
        l0,
        f1,
        f8,
        l1,
        l8,
        allowed,
        flim,
        llim: l0 + s.extension(flim),
    }
}

/// The length the extension model is built at.
fn ext_model_length(d: &PartDialog, s: &ExtensionSpring, c: &ExtCalc) -> f64 {
    match d.index(0, "Installed Length") {
        0 => c.l0,
        1 => c.l1,
        2 => c.l8,
        3 => c.llim,
        _ => n0(d, "Model Length"),
    }
    .max(s.free_length())
}

fn ext_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Kimball and Barr, Elements of Machine Design, §43 (pull springs as push springs, torsion \
               of the wire, no curvature correction); allowed stress two thirds of eq. 12 per \
               Machinery's Handbook 1924 unless typed; the hooks are not checked",
        ..Lines::default()
    };
    let s = extension_of(d);
    if let Err(e) = s.validate() {
        l.error = Some(format!("Extension Spring: {e}"));
        return l;
    }
    let c = ext_calc(d, &s);
    let (dd, dm, k) = (s.wire, s.mean_diameter, s.rate());
    if d.index(1, "Type of Strength Calculation") == 2 {
        l.warnings.push(
            "Extension Spring Design (sizes from the loads) comes later; the spring is checked as typed"
                .into(),
        );
    }
    l.row("Spring Index", format!("{:.2}", s.index())).formula =
        format!("c = D / d = {} / {} = {:.2}", num(dm), num(dd), s.index());
    l.row("Rate", format!("{k:.3} N/mm")).formula = format!(
        "k = d⁴·G / (8·D³·n) = {}⁴·{} / (8·{}³·{}) = {k:.3} N/mm",
        num(dd),
        num(s.g),
        num(dm),
        num(s.active)
    );
    l.row("Body Length", format!("{:.2} mm", s.body_length()))
        .formula = format!(
        "Lk = t·n + d = {}·{} + {} = {:.2} mm",
        num(s.pitch),
        num(s.active),
        num(dd),
        s.body_length()
    );
    let hooks = s.hooks[0].added() + s.hooks[1].added();
    l.row("Total Hook Length", format!("{hooks:.2} mm"));
    l.row("Free Length", format!("{:.2} mm", c.l0)).formula = format!(
        "L0 = Lk + Lh1 + Lh2 = {:.2} + {:.2} = {:.2} mm",
        s.body_length(),
        hooks,
        c.l0
    );
    let f0 = s.initial_tension;
    if d.index(1, "Type of Strength Calculation") == 1 {
        let r = l.row("Minimum Load F1", format!("{:.1} N", c.f1));
        r.formula = format!(
            "F1 = F0 + k·(L1 − L0) = {} + {k:.3}·({} − {:.2}) = {:.1} N",
            num(f0),
            num(c.l1),
            c.l0,
            c.f1
        );
        l.row("Working Load F8", format!("{:.1} N", c.f8)).formula = format!(
            "F8 = F0 + k·(L8 − L0) = {} + {k:.3}·({} − {:.2}) = {:.1} N",
            num(f0),
            num(c.l8),
            c.l0,
            c.f8
        );
        if c.l1 < c.l0 {
            l.warnings.push(
                "Warning: the installed length is shorter than the free length; the spring is loose there"
                    .into(),
            );
        }
    } else {
        l.row("Installed Length L1", format!("{:.2} mm", c.l1))
            .formula = format!(
            "L1 = L0 + (F1 − F0) / k = {:.2} + ({} − {}) / {k:.3} = {:.2} mm",
            c.l0,
            num(c.f1),
            num(f0),
            c.l1
        );
        l.row("Working Length L8", format!("{:.2} mm", c.l8))
            .formula = format!(
            "L8 = L0 + (F8 − F0) / k = {:.2} + ({} − {}) / {k:.3} = {:.2} mm",
            c.l0,
            num(c.f8),
            num(f0),
            c.l8
        );
        if c.f1 < f0 {
            l.warnings.push(
                "Warning: the minimum load is below the initial tension; the spring stays at its free length"
                    .into(),
            );
        }
    }
    let r = l.row("Working Stroke", format!("{:.2} mm", c.l8 - c.l1));
    r.formula = format!(
        "H = L8 − L1 = {:.2} − {:.2} = {:.2} mm",
        c.l8,
        c.l1,
        c.l8 - c.l1
    );
    if c.f8 < c.f1 {
        r.status = Status::Warning;
        l.warnings
            .push("Warning: the working load is smaller than the minimum load".into());
    }
    let stress = |f: f64| s.stress(f);
    l.row(
        "Stress at the Initial Tension",
        format!("{:.1} MPa", stress(f0)),
    );
    l.row(
        "Stress at the Minimum Load",
        format!("{:.1} MPa", stress(c.f1)),
    );
    let t8 = stress(c.f8);
    l.row("Stress at the Working Load", format!("{t8:.1} MPa"))
        .formula = format!(
        "τ = 8·F·D / (π·d³) = 8·{}·{} / (π·{}³) = {t8:.1} MPa",
        num(c.f8),
        num(dm),
        num(dd)
    );
    l.row("Allowed Stress", format!("{:.1} MPa", c.allowed))
        .formula = if n1(d, "Allowed Stress (MPa)") > 0.0 {
        "typed".into()
    } else {
        format!(
            "τall = ⅔·(275.8 + 2627 / d) = ⅔·(275.8 + 2627 / {}) = {:.1} MPa",
            num(dd),
            c.allowed
        )
    };
    l.row(
        "Load at the Allowed Stress",
        format!("{:.1} N at {:.2} mm", c.flim, c.llim),
    )
    .formula = format!(
        "Flim = π·d³·τall / (8·D) = π·{}³·{:.1} / (8·{}) = {:.1} N",
        num(dd),
        c.allowed,
        num(dm),
        c.flim
    );
    let wl = s.wire_length();
    l.row("Wire Length", format!("{wl:.1} mm"));
    mass_row(&mut l, dd, wl, n1(d, "Density (kg/m³)"));
    let ok = t8 <= c.allowed;
    l.row(
        "Check",
        format!("stress {t8:.0} of {:.0} MPa allowed", c.allowed),
    )
    .status = if ok { Status::Ok } else { Status::Fail };
    l
}

fn mass_row(l: &mut Lines, wire: f64, length: f64, rho: f64) {
    let m = rho * 1e-9 * PI * wire * wire / 4.0 * length * 1000.0;
    l.row("Spring Mass", format!("{m:.2} g")).formula = format!(
        "m = ρ·π·d²/4·l = {}·π·{}²/4·{length:.1} = {m:.2} g",
        num(rho),
        num(wire)
    );
}

// ------------------------------------------------------------- torsion

/// The torsion spring of panel `d` (the Length Inputs applied).
pub(super) fn torsion_of(d: &PartDialog) -> TorsionSpring {
    let wire = n0(d, "Wire Diameter");
    let arm = |kind: &str, len: &str, bend: &str| Arm {
        kind: ArmType::ALL
            .get(d.index(0, kind))
            .copied()
            .unwrap_or_default(),
        length: n0(d, len),
        bend: n0(d, bend),
    };
    let pitch = if d.check(0, "Close Pitch") {
        wire
    } else {
        n0(d, "Coil Pitch")
    };
    let active = if d.index(0, "Length Inputs") == 1 {
        (n0(d, "Loose Spring Length") - wire) / pitch.max(1e-9)
    } else {
        n0(d, "Active Coils")
    };
    TorsionSpring {
        wire,
        mean_diameter: diameters(d).1,
        active,
        pitch,
        arms: [
            arm("Start Arm", "Arm Length Start", "Bending Radius Start"),
            arm("End Arm", "Arm Length End", "Bending Radius End"),
        ],
        e: n1(d, "Modulus of Elasticity E (MPa)"),
        right_hand: d.index(0, "Coil Direction") == 0,
    }
}

/// The torsion spring's working values (angles in radians).
#[derive(Clone, Copy, Debug)]
pub(super) struct TorCalc {
    pub m1: f64,
    pub m8: f64,
    pub phi1: f64,
    pub phi8: f64,
    pub allowed: f64,
    pub mmax: f64,
    pub phimax: f64,
}

fn tor_calc(d: &PartDialog, s: &TorsionSpring) -> TorCalc {
    let typed = n1(d, "Allowed Bending Stress (MPa)");
    let allowed = if typed > 0.0 {
        typed
    } else {
        SAFE_BENDING_STRESS
    };
    let mmax = s.moment_at_stress(allowed);
    let k = s.rate();
    let (m1, m8, phi1, phi8) = if d.index(1, "Type of Strength Calculation") == 1 {
        let (a1, a8) = (
            n1(d, "Minimum Angle (°)").to_radians(),
            n1(d, "Working Angle (°)").to_radians(),
        );
        (k * a1, k * a8, a1, a8)
    } else {
        let (m1, m8) = (
            n1(d, "Minimum Torque (N·mm)"),
            n1(d, "Working Torque (N·mm)"),
        );
        (m1, m8, m1 / k, m8 / k)
    };
    TorCalc {
        m1,
        m8,
        phi1,
        phi8,
        allowed,
        mmax,
        phimax: mmax / k,
    }
}

/// The arms' turn the torsion model is built with (positive: winding up).
fn tor_model_turn(d: &PartDialog, s: &TorsionSpring, c: &TorCalc) -> f64 {
    let sign = if d.index(1, "Direction of Spring Load") == 0 {
        1.0
    } else {
        -1.0
    };
    match d.index(0, "Model") {
        0 => 0.0,
        1 => sign * c.phi1,
        2 => sign * c.phi8,
        3 => sign * c.phimax,
        _ => {
            let want = n0(d, "Angle Between Spring Arms").to_radians();
            (want - s.free_angle() + PI).rem_euclid(TAU) - PI
        }
    }
}

fn tor_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Kimball and Barr, Elements of Machine Design, §44 (after Reuleaux): the coils bend, \
               ϑ = M·l / (E·I), σ = M / Z; arms rigid, no curvature correction; allowed stress \
               50 000 psi (§41) unless typed",
        ..Lines::default()
    };
    let s = torsion_of(d);
    if let Err(e) = s.validate() {
        l.error = Some(format!("Torsion Spring: {e}"));
        return l;
    }
    let c = tor_calc(d, &s);
    let (dd, dm, k) = (s.wire, s.mean_diameter, s.rate());
    if d.index(1, "Type of Strength Calculation") == 2 {
        l.warnings.push(
            "Torsion Spring Design (sizes from the loads) comes later; the spring is checked as typed"
                .into(),
        );
    }
    l.row("Spring Index", format!("{:.2}", s.index())).formula =
        format!("c = D / d = {} / {} = {:.2}", num(dm), num(dd), s.index());
    let kdeg = k * PI / 180.0;
    l.row("Rate", format!("{kdeg:.3} N·mm/°")).formula = format!(
        "kφ = E·d⁴ / (64·D·n) = {}·{}⁴ / (64·{}·{}) = {k:.1} N·mm/rad = {kdeg:.3} N·mm/°",
        num(s.e),
        num(dd),
        num(dm),
        num(s.active)
    );
    l.row(
        "Free Angle Between Arms",
        format!("{:.1}°", s.free_angle().to_degrees()),
    );
    if d.index(1, "Type of Strength Calculation") == 1 {
        l.row("Minimum Torque M1", format!("{:.1} N·mm", c.m1))
            .formula = format!(
            "M1 = kφ·φ1 = {kdeg:.3}·{:.2} = {:.1} N·mm",
            c.phi1.to_degrees(),
            c.m1
        );
        l.row("Working Torque M8", format!("{:.1} N·mm", c.m8))
            .formula = format!(
            "M8 = kφ·φ8 = {kdeg:.3}·{:.2} = {:.1} N·mm",
            c.phi8.to_degrees(),
            c.m8
        );
    } else {
        l.row(
            "Deflection at the Minimum Torque",
            format!("{:.2}°", c.phi1.to_degrees()),
        )
        .formula = format!(
            "φ1 = M1 / kφ = {} / {kdeg:.3} = {:.2}°",
            num(c.m1),
            c.phi1.to_degrees()
        );
        l.row(
            "Deflection at the Working Torque",
            format!("{:.2}°", c.phi8.to_degrees()),
        )
        .formula = format!(
            "φ8 = M8 / kφ = {} / {kdeg:.3} = {:.2}°",
            num(c.m8),
            c.phi8.to_degrees()
        );
    }
    l.row(
        "Stress at the Minimum Torque",
        format!("{:.1} MPa", s.stress(c.m1)),
    );
    let s8 = s.stress(c.m8);
    l.row("Stress at the Working Torque", format!("{s8:.1} MPa"))
        .formula = format!(
        "σ = 32·M / (π·d³) = 32·{:.1} / (π·{}³) = {s8:.1} MPa",
        c.m8,
        num(dd)
    );
    l.row("Allowed Bending Stress", format!("{:.1} MPa", c.allowed));
    l.row(
        "Torque at the Allowed Stress",
        format!("{:.1} N·mm at {:.1}°", c.mmax, c.phimax.to_degrees()),
    )
    .formula = format!(
        "Mmax = π·d³·σall / 32 = π·{}³·{:.1} / 32 = {:.1} N·mm",
        num(dd),
        c.allowed,
        c.mmax
    );
    let coiling = d.index(1, "Direction of Spring Load") == 0;
    let turn = if coiling { c.phi8 } else { -c.phi8 };
    let di8 = s.mean_diameter_at(turn) - dd;
    let r = l.row(
        "Inside Diameter at the Working Torque",
        format!("{di8:.2} mm"),
    );
    r.formula = format!(
        "Di8 = D·n / (n ± φ8 / 360°) − d = {}·{:.2} / ({:.2} {} {:.3}) − {} = {di8:.2} mm",
        num(dm),
        s.active,
        s.active,
        if coiling { "+" } else { "−" },
        c.phi8 / TAU,
        num(dd)
    );
    let rod = n1(d, "Rod Diameter");
    let rod_bad = rod > 0.0 && di8 <= rod;
    if rod_bad {
        r.status = Status::Fail;
        l.warnings.push(format!(
            "The coils close on the Ø{} rod under the working torque",
            num(rod)
        ));
    }
    l.row(
        "Coiled Length at the Working Torque",
        format!("{:.2} mm", s.body_length_at(turn)),
    );
    let w8 = c.m8 * c.phi8 / 2.0 / 1000.0;
    l.row("Deformation Energy", format!("{w8:.4} J")).formula = format!(
        "W8 = M8·φ8 / 2 = {:.1}·{:.4} / 2 = {:.1} N·mm = {w8:.4} J",
        c.m8,
        c.phi8,
        w8 * 1000.0
    );
    let wl = s.wire_length();
    l.row("Wire Length", format!("{wl:.1} mm"));
    mass_row(&mut l, dd, wl, n1(d, "Density (kg/m³)"));
    let ok = s8 <= c.allowed && !rod_bad;
    let why = if rod_bad {
        "the coils close on the rod".to_owned()
    } else {
        format!("stress {s8:.0} of {:.0} MPa allowed", c.allowed)
    };
    l.row("Check", why).status = if ok { Status::Ok } else { Status::Fail };
    l
}

// ------------------------------------------------------------ belleville

/// The disc set of panel `d`.
pub(super) fn disc_set_of(d: &PartDialog) -> DiscSet {
    let set = d.check(0, "Spring Set");
    let count = |l: &str| n0(d, l).round().max(1.0) as usize;
    DiscSet {
        disc: Disc {
            outer: n0(d, "Outside Diameter"),
            inner: n0(d, "Inside Diameter"),
            thickness: n0(d, "Thickness"),
            free_height: n0(d, "Free Height"),
        },
        stacking: if set {
            Stacking::ALL
                .get(d.index(0, "Stacking"))
                .copied()
                .unwrap_or_default()
        } else {
            Stacking::Parallel
        },
        series: if set {
            count("Number of Springs in Series")
        } else {
            1
        },
        parallel: if set {
            count("Number of Springs in Parallel")
        } else {
            1
        },
    }
}

/// Each disc's deflection the model is built with.
fn bell_model_deflection(d: &PartDialog, set: &DiscSet) -> f64 {
    match d.index(0, "Single-disk Installed Height") {
        0 => 0.0,
        1 => n1(d, "Washer Deflection"),
        _ => set.disc.free_height - n0(d, "Installed Height"),
    }
}

/// Why Belleville's force rows are off.
const BELL_NO_SOURCE: &str = "No free source gives a coned disc's load and stress (the DIN 2093 / \
     EN 16983 method is sold; spec 6.2-design-calculators §3.5d): the generator builds and places \
     the set, the force is not calculated";

fn bell_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Geometry only; the disc's load–deflection relation is in no free source, so no force or stress is calculated",
        ..Lines::default()
    };
    let set = disc_set_of(d);
    let s = n1(d, "Washer Deflection");
    if let Err(e) = set.validate(s.clamp(0.0, set.disc.cone_height().max(0.0))) {
        l.error = Some(format!("Belleville Spring: {e}"));
        return l;
    }
    let disc = set.disc;
    let h0 = disc.cone_height();
    l.row("Cone Height", format!("{h0:.3} mm")).formula = format!(
        "h0 = H0 − t = {} − {} = {h0:.3} mm",
        num(disc.free_height),
        num(disc.thickness)
    );
    let r = l.row("Height to Thickness", format!("{:.2}", h0 / disc.thickness));
    if h0 / disc.thickness > 1.4 {
        r.status = Status::Warning;
    }
    l.row("Diameter Ratio", format!("{:.2}", disc.outer / disc.inner));
    l.row(
        "Discs in the Set",
        format!(
            "{} ({} in series × {} in parallel)",
            set.count(),
            set.in_series(),
            set.in_parallel()
        ),
    );
    l.row("Set Free Height", format!("{:.3} mm", set.free_height()))
        .formula = format!(
        "L0 = ns·(h0 + np·t) = {}·({h0:.3} + {}·{}) = {:.3} mm",
        set.in_series(),
        set.in_parallel(),
        num(disc.thickness),
        set.free_height()
    );
    let sc = s.clamp(0.0, h0);
    l.row("Set Loaded Height", format!("{:.3} mm", set.height(sc)))
        .formula = format!(
        "L = ns·(h0 − s + np·t) = {}·({h0:.3} − {} + {}·{}) = {:.3} mm",
        set.in_series(),
        num(sc),
        set.in_parallel(),
        num(disc.thickness),
        set.height(sc)
    );
    l.row(
        "Set Stroke",
        format!("{:.3} mm", set.in_series() as f64 * sc),
    );
    let ratio = if h0 > 0.0 { s / h0 } else { 0.0 };
    let limit = n1(d, "Allowable Spring Deflection");
    l.row("Deflection to Cone Height", format!("{ratio:.2}"));
    l.row("Force", "not calculated (no free source)".to_owned());
    let ok = s <= limit * h0 + 1e-9 && s <= h0 + 1e-9;
    l.row(
        "Check",
        format!("deflection {:.2} of {:.2} h0 allowed", ratio, limit),
    )
    .status = if ok { Status::Ok } else { Status::Fail };
    if s > h0 {
        l.warnings.push(
            "The washer deflection is more than the cone height; the disc would be past flat"
                .into(),
        );
    }
    l
}

/// The lines of an extension, torsion or Belleville panel.
pub(super) fn lines(d: &PartDialog) -> Option<Lines> {
    Some(match which_of(d)? {
        Which::Extension => ext_lines(d),
        Which::Torsion => tor_lines(d),
        Which::Belleville => bell_lines(d),
        Which::Compression => return None,
    })
}

/// A number without trailing zeros (at most 3 decimals).
pub(super) fn fmt_num(v: f64) -> String {
    num(v)
}

/// Outer, mean and inner diameter of the spring `build` makes.
pub(super) fn diameters_of(which: Which, d: &PartDialog, build: &Build) -> (f64, f64, f64) {
    match build {
        Build::Compression(m) => (
            m.mean_diameter + m.wire,
            m.mean_diameter,
            m.mean_diameter - m.wire,
        ),
        _ if which != Which::Belleville => diameters(d),
        _ => (0.0, 0.0, 0.0),
    }
}

/// The diameter the picture dimensions: the panel's typed row, its value
/// and symbol.
pub(super) fn diameter_dim(
    which: Which,
    d: &PartDialog,
    (o, m, i): (f64, f64, f64),
) -> (&'static str, f64, &'static str) {
    if which == Which::Compression {
        return ("Outer Diameter", o, "Ø");
    }
    match d.index(0, "Spring Diameter") {
        0 => ("Outer Diameter", o, "Ø"),
        1 => ("Mean Diameter", m, "D = "),
        _ => ("Inner Diameter", i, "Di = "),
    }
}

/// A number without trailing zeros.
fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

// ----------------------------------------------------------- the panel

/// Why a row of a spring panel is greyed: it follows from the others (its
/// value is shown), it has no use in the chosen mode, or its logic is not
/// there (rule 15).
pub(super) fn row_off(d: &PartDialog, label: &str) -> Option<&'static str> {
    const FOLLOWS: &str = "Follows from the other values (shown greyed)";
    const CURVE: &str = "No free source gives a curvature correction: the source's plain stress is used (spec 6.2-design-calculators §3.5b)";
    let which = which_of(d)?;
    if which == Which::Compression {
        return None;
    }
    if matches!(label, "Outer Diameter" | "Mean Diameter" | "Inner Diameter")
        && which != Which::Belleville
    {
        return (label != diameter_row(d)).then_some(FOLLOWS);
    }
    if label == "Method of Stress Curvature Correction" {
        return Some(CURVE);
    }
    let check = d.index(1, "Type of Strength Calculation") != 1;
    match which {
        Which::Extension => {
            let mode = d.index(0, "Length Inputs");
            let pre = d.index(1, "Pre-stress") == 0;
            match label {
                "Model Length" => (d.index(0, "Installed Length") != 4).then_some(FOLLOWS),
                "Loose Spring Length" => (mode == 0).then_some(FOLLOWS),
                "Active Coils" => (mode == 1).then_some(FOLLOWS),
                "Hook Length Start" | "Hook Length End" => {
                    let kind = if label.ends_with("Start") {
                        "Hook Start"
                    } else {
                        "Hook End"
                    };
                    if d.index(0, kind) == 4 {
                        Some("A Non-specified hook has no length: the coil simply ends")
                    } else {
                        (mode == 2).then_some(FOLLOWS)
                    }
                }
                "Coil Pitch" => pre
                    .then_some("With Pre-stress the coils are close wound: the pitch is the wire"),
                "Initial Tension (N)" => (!pre).then_some("Without Pre-stress there is none"),
                "Minimum Load (N)" | "Working Load (N)" => (!check).then_some(FOLLOWS),
                "Installed Length (mm)" | "Working Length (mm)" => check.then_some(FOLLOWS),
                _ => None,
            }
        }
        Which::Torsion => {
            let mode = d.index(0, "Length Inputs");
            match label {
                "Angle Between Spring Arms" => (d.index(0, "Model") != 4).then_some(FOLLOWS),
                "Bending Radius Start" => {
                    (d.index(0, "Start Arm") == 0).then_some("A tangential arm has no bend")
                }
                "Bending Radius End" => {
                    (d.index(0, "End Arm") == 0).then_some("A tangential arm has no bend")
                }
                "Loose Spring Length" => (mode == 0).then_some(FOLLOWS),
                "Active Coils" => (mode == 1).then_some(FOLLOWS),
                "Coil Pitch" => d
                    .check(0, "Close Pitch")
                    .then_some("Close Pitch: the pitch is the wire"),
                "Minimum Torque (N·mm)" | "Working Torque (N·mm)" => (!check).then_some(FOLLOWS),
                "Minimum Angle (°)" | "Working Angle (°)" => check.then_some(FOLLOWS),
                _ => None,
            }
        }
        Which::Belleville => {
            let set = d.check(0, "Spring Set");
            let stacking = d.index(0, "Stacking");
            match label {
                "Spring Type" => Some(
                    "The ANSI, DIN and CSN tables of discs are sold: type the maker's sizes (Custom)",
                ),
                "Stacking" => (!set).then_some("Check Spring Set to stack discs"),
                "Number of Springs in Series" => {
                    (!set || stacking == 0).then_some("Not used by this stacking")
                }
                "Number of Springs in Parallel" => {
                    (!set || stacking == 1).then_some("Not used by this stacking")
                }
                "Installed Height" => {
                    (d.index(0, "Single-disk Installed Height") != 2).then_some(FOLLOWS)
                }
                "Type of Strength Calculation"
                | "Loading Force (N)"
                | "Modulus of Elasticity E (MPa)"
                | "Poisson's Ratio" => Some(BELL_NO_SOURCE),
                _ => None,
            }
        }
        Which::Compression => None,
    }
}

/// Writes the values that follow from the others into their greyed rows,
/// so the panel shows what OK builds (the diameters not typed, the length
/// input computed, the model's length or angle, the lengths or loads of the
/// mode not typed).
pub(super) fn sync_rows(d: &mut PartDialog) {
    let Some(which) = which_of(d) else {
        return;
    };
    let set = |d: &mut PartDialog, ti: usize, label: &str, v: f64| {
        if v.is_finite() && d.num(ti, label).is_none_or(|x| (x - v).abs() > 1e-9) {
            d.set_num(ti, label, v);
        }
    };
    if matches!(which, Which::Extension | Which::Torsion) {
        let (o, m, i) = diameters(d);
        for (row, v) in [
            ("Outer Diameter", o),
            ("Mean Diameter", m),
            ("Inner Diameter", i),
        ] {
            if row != diameter_row(d) {
                set(d, 0, row, v);
            }
        }
    }
    match which {
        Which::Extension => {
            let s = extension_of(d);
            if d.index(1, "Pre-stress") == 0 {
                set(d, 0, "Coil Pitch", s.wire);
            }
            match d.index(0, "Length Inputs") {
                0 => set(d, 0, "Loose Spring Length", s.free_length()),
                1 => set(d, 0, "Active Coils", s.active),
                _ => {
                    set(d, 0, "Hook Length Start", s.hooks[0].length);
                    set(d, 0, "Hook Length End", s.hooks[1].length);
                }
            }
            if s.validate().is_ok() {
                let c = ext_calc(d, &s);
                if d.index(1, "Type of Strength Calculation") == 1 {
                    set(d, 1, "Minimum Load (N)", round2(c.f1));
                    set(d, 1, "Working Load (N)", round2(c.f8));
                } else {
                    set(d, 1, "Installed Length (mm)", round2(c.l1));
                    set(d, 1, "Working Length (mm)", round2(c.l8));
                }
                if d.index(0, "Installed Length") != 4 {
                    let l = ext_model_length(d, &s, &c);
                    set(d, 0, "Model Length", round2(l));
                }
            }
        }
        Which::Torsion => {
            let s = torsion_of(d);
            if d.check(0, "Close Pitch") {
                set(d, 0, "Coil Pitch", s.wire);
            }
            if d.index(0, "Length Inputs") == 1 {
                set(d, 0, "Active Coils", s.active);
            } else {
                set(d, 0, "Loose Spring Length", s.body_length());
            }
            if s.validate().is_ok() {
                let c = tor_calc(d, &s);
                if d.index(1, "Type of Strength Calculation") == 1 {
                    set(d, 1, "Minimum Torque (N·mm)", round2(c.m1));
                    set(d, 1, "Working Torque (N·mm)", round2(c.m8));
                } else {
                    set(d, 1, "Minimum Angle (°)", round2(c.phi1.to_degrees()));
                    set(d, 1, "Working Angle (°)", round2(c.phi8.to_degrees()));
                }
                if d.index(0, "Model") != 4 {
                    let phi = tor_model_turn(d, &s, &c);
                    let a = (s.free_angle() + phi).rem_euclid(TAU).to_degrees();
                    set(d, 0, "Angle Between Spring Arms", round2(a));
                }
            }
        }
        Which::Belleville => {
            let set_ = disc_set_of(d);
            if d.index(0, "Single-disk Installed Height") != 2 {
                let s = bell_model_deflection(d, &set_);
                set(d, 0, "Installed Height", round2(set_.disc.free_height - s));
            }
        }
        Which::Compression => {}
    }
}

/// What a spring's OK and preview build: the model and its state.
#[derive(Clone, Debug)]
pub(super) enum Build {
    Compression(SpringModel),
    /// The spring and its extension.
    Extension(ExtensionSpring, f64),
    /// The spring and its arms' turn.
    Torsion(TorsionSpring, f64),
    /// The set, each disc's deflection, flipped.
    Belleville(DiscSet, f64, bool),
}

impl Build {
    /// The spring's part (a mesh body; no sketch, no Boolean).
    pub(super) fn part(&self) -> Result<PartDocument, String> {
        match self {
            Build::Compression(m) => crate::design::spring_model::spring_part(m),
            Build::Extension(s, x) => {
                crate::design::wire_mesh::mesh_part("Extension Spring", &s.mesh(*x)?)
            }
            Build::Torsion(s, phi) => {
                crate::design::wire_mesh::mesh_part("Torsion Spring", &s.mesh(*phi)?)
            }
            Build::Belleville(set, s, flip) => {
                crate::design::wire_mesh::mesh_part("Belleville Spring", &set.mesh(*s, *flip)?)
            }
        }
    }

    /// The model's box in its own coordinates (for the view to zoom out to).
    fn bounds(&self) -> Option<([f64; 3], [f64; 3])> {
        let mesh = match self {
            Build::Compression(m) => m.mesh(12, 6).ok()?,
            Build::Extension(s, x) => s.mesh(*x).ok()?,
            Build::Torsion(s, phi) => s.mesh(*phi).ok()?,
            Build::Belleville(set, s, flip) => set.mesh(*s, *flip).ok()?,
        };
        let mut lo = [f64::MAX; 3];
        let mut hi = [f64::MIN; 3];
        for p in &mesh.0 {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        Some((lo, hi))
    }
}

/// What panel `d` builds (None: not a spring panel).
pub(super) fn build_of(d: &PartDialog) -> Option<Build> {
    Some(match which_of(d)? {
        Which::Compression => Build::Compression(super::gear_key::model_of(d)),
        Which::Extension => {
            let s = extension_of(d);
            let x = if s.validate().is_ok() {
                let c = ext_calc(d, &s);
                ext_model_length(d, &s, &c) - s.free_length()
            } else {
                0.0
            };
            Build::Extension(s, x)
        }
        Which::Torsion => {
            let s = torsion_of(d);
            let phi = if s.validate().is_ok() {
                tor_model_turn(d, &s, &tor_calc(d, &s))
            } else {
                0.0
            };
            Build::Torsion(s, phi)
        }
        Which::Belleville => {
            let set = disc_set_of(d);
            let s = bell_model_deflection(d, &set);
            Build::Belleville(set, s, d.check(0, "Flip"))
        }
    })
}

// ------------------------------------------------------- preview, picks

/// A finished preview: its key, the part, the model's box.
type Done = (
    String,
    Result<Arc<PartDocument>, String>,
    Option<([f64; 3], [f64; 3])>,
);

/// The preview job's state, shared with its worker thread (one generator
/// panel is open at a time).
#[derive(Default)]
struct Preview {
    running: Option<String>,
    done: Option<Done>,
    rev: u64,
    scene: String,
    shown: bool,
    framed: u64,
    /// The picks values were last proposed from.
    picks: String,
}

fn preview() -> &'static Mutex<Preview> {
    static P: OnceLock<Mutex<Preview>> = OnceLock::new();
    P.get_or_init(Default::default)
}

/// What the springs' proposals follow: the panel's kind and picks.
fn picks_key(d: &PartDialog) -> String {
    format!(
        "{:?}|{:?}|{:?}|{:?}",
        d.kind,
        d.ref_of("axis"),
        d.ref_of("start"),
        d.ref_of("end")
    )
}

/// Edit: the picks read back from the spring's relationships count as seen,
/// so they propose nothing over the stored values.
pub(super) fn picks_seen(d: &PartDialog) {
    if let Ok(mut slot) = preview().lock() {
        slot.picks = picks_key(d);
    }
}

impl super::CadCraftApp {
    /// Where a spring stands: on its picked axis from its start plane, else
    /// at the assembly's origin with Z up.
    pub(super) fn spring_frame(&self, d: &PartDialog) -> Result<Transform3, String> {
        Ok(self.axis_placement(d, "axis", "start", false)?.0)
    }

    /// Once a frame while a spring panel is open: picks propose values
    /// (once per new pick), the greyed rows follow, the preview is built on
    /// a worker when the spring changed and the scene rebuilt when what it
    /// shows changed. The preview goes when the panel closes.
    pub(super) fn spring_follow(&mut self, ctx: &egui::Context) {
        let Some(which) = self.part_planned.as_ref().and_then(which_of) else {
            self.spring_preview_off();
            return;
        };
        self.spring_picks_follow(which);
        if let Some(d) = self.part_planned.as_mut() {
            sync_rows(d);
        }
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let (Some(build), Ok(frame)) = (build_of(d), self.spring_frame(d)) else {
            return;
        };
        let key = format!("{build:?}");
        let Ok(mut slot) = preview().lock() else {
            return;
        };
        slot.shown = true;
        let current = slot.done.as_ref().is_some_and(|(k, ..)| *k == key);
        if !current && slot.running.is_none() {
            slot.running = Some(key.clone());
            std::thread::spawn(move || {
                let part = build
                    .part()
                    .and_then(super::background::regenerated)
                    .map(Arc::new);
                let bounds = build.bounds();
                if let Ok(mut slot) = preview().lock() {
                    slot.running = None;
                    slot.done = Some((key, part, bounds));
                    slot.rev += 1;
                }
            });
        }
        if slot.framed != slot.rev
            && let Some((_, Ok(_), Some((lo, hi)))) = slot.done.as_ref()
        {
            let (mut a, mut b) = (
                Point3::new(f64::MAX, f64::MAX, f64::MAX),
                Point3::new(f64::MIN, f64::MIN, f64::MIN),
            );
            for i in 0..8 {
                let q = frame
                    * Point3::new(
                        if i & 1 == 0 { lo[0] } else { hi[0] },
                        if i & 2 == 0 { lo[1] } else { hi[1] },
                        if i & 4 == 0 { lo[2] } else { hi[2] },
                    );
                a = a.inf(&q);
                b = b.sup(&q);
            }
            slot.framed = slot.rev;
            if self.camera.zoom_out_to(a, b, self.viewport_rect, 24.0) {
                self.scene_dirty = true;
            }
        }
        let scene = format!("{}|{:?}", slot.rev, frame.to_homogeneous());
        if slot.scene != scene {
            slot.scene = scene;
            self.scene_dirty = true;
        }
        if slot.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    /// Picks propose values once per new pick: a picked cylinder is the pin
    /// or rod the spring sits on (its diameter gives the inner diameter, a
    /// torsion spring's Rod Diameter, a disc's inside diameter), a start and
    /// an end plane the installed length of a compression or extension
    /// spring.
    fn spring_picks_follow(&mut self, which: Which) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let key = picks_key(d);
        {
            let Ok(mut slot) = preview().lock() else {
                return;
            };
            if slot.picks == key {
                return;
            }
            slot.picks = key;
        }
        let rod = if d.ref_of("axis").is_some() {
            self.axis_placement(d, "axis", "", false)
                .ok()
                .and_then(|(_, r)| r)
                .map(|r| 2.0 * r)
        } else {
            None
        };
        let length = if d.ref_of("start").is_some() && d.ref_of("end").is_some() {
            match (
                self.axis_placement(d, "axis", "start", false),
                self.axis_placement(d, "axis", "end", false),
            ) {
                (Ok((a, _)), Ok((b, _))) => {
                    let z = a * Vector3::z();
                    let v = (b * Point3::origin()) - (a * Point3::origin());
                    Some(v.dot(&z).abs())
                }
                (Err(e), _) | (_, Err(e)) => {
                    self.file_status = Some(Err(format!("{}: {e}", which.title())));
                    None
                }
            }
        } else {
            None
        };
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        let mut said = Vec::new();
        if let Some(r) = rod {
            match which {
                Which::Compression => {
                    let w = n0(d, "Wire Diameter");
                    d.set_num(0, "Outer Diameter", round2(r * 1.05 + 2.0 * w));
                    said.push(format!(
                        "inner diameter {} over the Ø{} rod",
                        num(round2(r * 1.05)),
                        num(r)
                    ));
                }
                Which::Torsion => {
                    d.set_num(1, "Rod Diameter", round2(r));
                    set_inner(d, r * 1.1);
                    said.push(format!(
                        "inner diameter {} on the Ø{} pin",
                        num(round2(r * 1.1)),
                        num(r)
                    ));
                }
                Which::Belleville => {
                    let inner = round2(r * 1.02);
                    d.set_num(0, "Inside Diameter", inner);
                    if n0(d, "Outside Diameter") < 1.4 * inner {
                        d.set_num(0, "Outside Diameter", round2(2.0 * inner));
                    }
                    said.push(format!(
                        "inside diameter {} on the Ø{} bolt",
                        num(inner),
                        num(r)
                    ));
                }
                Which::Extension => {
                    // Its coils clear the rod or guide it hangs on by 5 %.
                    set_inner(d, r * 1.05);
                    said.push(format!(
                        "inner diameter {} over the Ø{} rod",
                        num(round2(r * 1.05)),
                        num(r)
                    ));
                }
            }
        }
        if let Some(l) = length {
            let l = round2(l);
            match which {
                Which::Compression => {
                    d.set_num(1, "Installed Length (mm)", l);
                    said.push(format!("installed length {}", num(l)));
                }
                Which::Extension => {
                    d.set_index(1, "Type of Strength Calculation", 1);
                    d.set_num(1, "Installed Length (mm)", l);
                    d.set_index(0, "Installed Length", 4);
                    d.set_num(0, "Model Length", l);
                    said.push(format!("installed length {}", num(l)));
                }
                _ => {}
            }
        }
        if !said.is_empty() {
            self.file_status = Some(Ok(format!(
                "{}: the picks give the {}",
                which.title(),
                said.join(", ")
            )));
        }
    }

    fn spring_preview_off(&mut self) {
        if let Ok(mut slot) = preview().lock()
            && slot.shown
        {
            slot.shown = false;
            slot.scene.clear();
            slot.picks.clear();
            self.scene_dirty = true;
        }
    }

    /// The preview in the scene: the last built spring, see-through, where
    /// OK puts it.
    pub(super) fn spring_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| which_of(d).is_some()) else {
            return;
        };
        let Ok(frame) = self.spring_frame(d) else {
            return;
        };
        let Ok(slot) = preview().lock() else {
            return;
        };
        if let Some((_, Ok(part), _)) = slot.done.as_ref() {
            super::material::add_part_meshes_seen(
                g,
                part,
                Some(&frame),
                Some([0.95, 0.7, 0.3]),
                Some(0.6),
            );
        }
    }

    /// The preview's state for the messages strip.
    pub(super) fn spring_preview_state() -> Option<String> {
        let s = preview().lock().ok()?;
        if s.running.is_some() {
            return Some("Preview: building...".into());
        }
        match &s.done {
            Some((_, Err(e), _)) => Some(format!("Preview: {e}")),
            _ => None,
        }
    }

    /// OK of Extension, Torsion and Belleville Spring: the spring's part (a
    /// mesh body) built on a worker (`generator_job`), placed on its axis
    /// and start plane (Edit: rebuilt in place). A failing check never stops
    /// it. One Undo step. Returns false: the job closes the panel.
    pub(super) fn spring_kind_ok(&mut self, d: &PartDialog) -> bool {
        let (Some(which), Some(build)) = (which_of(d), build_of(d)) else {
            return false;
        };
        let element = crate::design::Element {
            command: which.id().into(),
            values: d.values(),
            ..Default::default()
        };
        self.generator_job(
            which.title(),
            d,
            move || {
                let mut part = build.part()?;
                part.element = Some(element);
                Ok(vec![super::background::regenerated(part)?])
            },
            move |app, d, built| {
                let part = built.into_iter().next().ok_or("the spring was not built")?;
                app.spring_kind_place(which, d, part)
            },
        );
        false
    }

    /// The rest of the OK once the spring is built.
    fn spring_kind_place(
        &mut self,
        which: Which,
        d: &PartDialog,
        part: PartDocument,
    ) -> Result<String, String> {
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let occs: Vec<u32> = if d.element_edit.is_empty() {
            let place = self.spring_frame(d)?;
            let occ = self.place_generated(&mut trial, part, which.title(), place)?;
            let mate = which != Which::Belleville || d.check(0, "Mate");
            if mate
                && ["axis", "start"]
                    .iter()
                    .any(|k| d.refs.get(k).is_some_and(|v| !v.is_empty()))
            {
                super::gear_key::seat_on(&mut trial, asm_id, d, occ, "axis", "start", &place)?;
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
        self.checkpoint(which.title());
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = occs;
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(match which {
            Which::Extension => {
                let s = extension_of(d);
                format!(
                    "Extension Spring: Ø{} wire, {} active coils, {} mm free length",
                    num(s.wire),
                    num(s.active),
                    num(round2(s.free_length()))
                )
            }
            Which::Torsion => {
                let s = torsion_of(d);
                format!(
                    "Torsion Spring: Ø{} wire, {} active coils, arms {}° apart",
                    num(s.wire),
                    num(s.active),
                    num(round2(s.free_angle().to_degrees()))
                )
            }
            _ => {
                let set = disc_set_of(d);
                format!(
                    "Belleville Spring: {} disc{} {}×{}×{}, {} mm high",
                    set.count(),
                    if set.count() == 1 { "" } else { "s" },
                    num(set.disc.outer),
                    num(set.disc.inner),
                    num(set.disc.thickness),
                    num(round2(set.free_height()))
                )
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel(kind: AsmPlanned) -> PartDialog {
        let mut d = PartDialog::new(kind);
        sync_rows(&mut d);
        d
    }

    /// Each generator's defaults build a spring, pass their own checks and
    /// show no warning on first open.
    #[test]
    fn defaults_make_a_spring() {
        for kind in [
            AsmPlanned::ExtensionSpring,
            AsmPlanned::TorsionSpring,
            AsmPlanned::BellevilleSpring,
        ] {
            let d = panel(kind);
            let l = lines(&d).unwrap_or_default();
            assert!(l.error.is_none(), "{kind:?}: {:?}", l.error);
            assert!(l.warnings.is_empty(), "{kind:?}: {:?}", l.warnings);
            let check = l.rows.iter().find(|r| r.label == "Check").map(|r| r.status);
            assert_eq!(check, Some(Status::Ok), "{kind:?}");
            let b = build_of(&d).unwrap_or_else(|| panic!("{kind:?}"));
            let part = b.part().and_then(super::super::background::regenerated);
            assert!(part.is_ok(), "{kind:?}: {:?}", part.err());
        }
    }

    /// The greyed rows follow at once: the diameters from the one typed,
    /// the free length from the coils, the model's length and angle.
    #[test]
    fn modes_update_their_rows() {
        let mut d = panel(AsmPlanned::ExtensionSpring);
        assert_eq!(d.num(0, "Mean Diameter"), Some(14.4));
        assert!((d.num(0, "Loose Spring Length").unwrap_or(0.0) - 46.4).abs() < 1e-9);
        d.set_num(0, "Wire Diameter", 2.0);
        sync_rows(&mut d);
        assert_eq!(d.num(0, "Inner Diameter"), Some(12.0));
        assert!((d.num(0, "Loose Spring Length").unwrap_or(0.0) - (26.0 + 25.6)).abs() < 1e-9);
        // n from L0: the coils follow the length.
        d.set_index(0, "Length Inputs", 1);
        d.set_num(0, "Loose Spring Length", 55.6);
        sync_rows(&mut d);
        assert!((d.num(0, "Active Coils").unwrap_or(0.0) - 14.0).abs() < 1e-9);
        assert!(row_off(&d, "Active Coils").is_some());
        assert!(row_off(&d, "Loose Spring Length").is_none());
        // The model at the working load is the working length.
        d.set_index(0, "Installed Length", 2);
        sync_rows(&mut d);
        assert_eq!(d.num(0, "Model Length"), d.num(1, "Working Length (mm)"));
        // Work Forces: the lengths are typed, the loads follow.
        d.set_index(1, "Type of Strength Calculation", 1);
        d.set_num(1, "Installed Length (mm)", 60.0);
        sync_rows(&mut d);
        let s = extension_of(&d);
        let f1 = s.load_at(60.0 - s.free_length());
        assert!((d.num(1, "Minimum Load (N)").unwrap_or(0.0) - round2(f1)).abs() < 1e-9);

        let mut t = panel(AsmPlanned::TorsionSpring);
        assert!((t.num(0, "Angle Between Spring Arms").unwrap_or(0.0) - 90.0).abs() < 1e-9);
        t.set_index(0, "Model", 2);
        sync_rows(&mut t);
        let a = t.num(0, "Angle Between Spring Arms").unwrap_or(0.0);
        let w = t.num(1, "Working Angle (°)").unwrap_or(0.0);
        assert!((a - 90.0 - w).abs() < 0.02, "{a} {w}");
        t.set_index(0, "Spring Diameter", 2);
        t.set_num(0, "Inner Diameter", 15.0);
        sync_rows(&mut t);
        assert_eq!(t.num(0, "Outer Diameter"), Some(20.0));

        let mut b = panel(AsmPlanned::BellevilleSpring);
        b.set_index(0, "Single-disk Installed Height", 1);
        sync_rows(&mut b);
        assert_eq!(b.num(0, "Installed Height"), Some(2.5));
    }

    /// A failing check is shown in red, never an error: OK still builds.
    #[test]
    fn a_failing_check_still_builds() {
        let mut d = panel(AsmPlanned::TorsionSpring);
        d.set_num(1, "Working Torque (N·mm)", 5000.0);
        sync_rows(&mut d);
        let l = lines(&d).unwrap_or_default();
        assert!(l.error.is_none());
        let check = l.rows.iter().find(|r| r.label == "Check").map(|r| r.status);
        assert_eq!(check, Some(Status::Fail));
        assert!(build_of(&d).is_some_and(|b| b.part().is_ok()));
        // Coils closing on the rod.
        let mut d = panel(AsmPlanned::TorsionSpring);
        d.set_num(1, "Rod Diameter", 17.4);
        let l = lines(&d).unwrap_or_default();
        assert!(!l.warnings.is_empty());
    }

    /// The force rows of the Belleville spring stay off, with the reason.
    #[test]
    fn belleville_force_is_off() {
        let d = panel(AsmPlanned::BellevilleSpring);
        for label in [
            "Loading Force (N)",
            "Type of Strength Calculation",
            "Spring Type",
        ] {
            assert!(row_off(&d, label).is_some(), "{label}");
        }
        assert!(row_off(&d, "Washer Deflection").is_none());
    }
}
