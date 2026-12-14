//! The calculators of the Design tab that place nothing (spec
//! 6.2-calculators): Butt Weld, Fillet Weld (plane and spatial), Plug and
//! Groove Weld, Spot Weld, Cylindrical Press Fit, Cone Joint, Power Screw
//! and Limits and Fits. Their pages, the values read from the panel, the
//! results with their checks (they warn, never block) and OK = the
//! calculation kept in the document's Calculations folder. A picked edge
//! gives a weld's length, a picked cylinder a shaft's diameter.

use super::part_planned::{Page, PartDialog, Planned};
use crate::command::flow::PickKind;
use crate::design::explain_calcs as ex;
use crate::design::hub::{ConeJoint, ConeSize, FitInput, Material, PressFit};
use crate::design::limits_fits::{self, FitKind, System};
use crate::design::power_screw::{Ends, PowerScrew, Profile, Transmission};
use crate::design::record::{ResultRow, Status};
use crate::design::weld::{
    ButtDesign, ButtWeld, FilletWeld, Group, Method, PlugDesign, PlugWeld, SpotWeld, Strength,
    Stresses,
};

use super::part_planned::Row::{self, Check, Combo, Head, Note, Num, Radio, Sel};

/// Which calculator a panel is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Calc {
    Butt,
    FilletPlane,
    FilletSpatial,
    Plug,
    Spot,
    PressFit,
    Cone,
    Screw,
    Fits,
    Tolerance,
    Stack,
    SplitHub,
    SlottedHub,
    Drum,
    Disc,
    ConeBrake,
    Band,
    BearingLife,
}

impl Calc {
    /// Every calculator.
    #[cfg(test)]
    pub(super) const ALL: [Calc; 18] = [
        Calc::Butt,
        Calc::FilletPlane,
        Calc::FilletSpatial,
        Calc::Plug,
        Calc::Spot,
        Calc::PressFit,
        Calc::Cone,
        Calc::Screw,
        Calc::Fits,
        Calc::Tolerance,
        Calc::Stack,
        Calc::SplitHub,
        Calc::SlottedHub,
        Calc::Drum,
        Calc::Disc,
        Calc::ConeBrake,
        Calc::Band,
        Calc::BearingLife,
    ];

    /// Its generator id (explanations, records).
    pub(super) fn generator(self) -> &'static str {
        match self {
            Calc::Butt => ex::BUTT,
            Calc::FilletPlane => ex::FILLET_PLANE,
            Calc::FilletSpatial => ex::FILLET_SPATIAL,
            Calc::Plug => ex::PLUG,
            Calc::Spot => ex::SPOT,
            Calc::PressFit => ex::PRESS,
            Calc::Cone => ex::CONE,
            Calc::Screw => ex::SCREW,
            Calc::Fits => ex::FITS,
            c => super::mech_calc::generator(c),
        }
    }

    /// Its pages (the panel reads them through `AsmPlanned::pages`).
    #[cfg(test)]
    pub(super) fn pages(self) -> &'static [Page] {
        match self {
            Calc::Butt => BUTT_PAGES,
            Calc::FilletPlane => FILLET_PLANE_PAGES,
            Calc::FilletSpatial => FILLET_SPATIAL_PAGES,
            Calc::Plug => PLUG_PAGES,
            Calc::Spot => SPOT_PAGES,
            Calc::PressFit => PRESS_PAGES,
            Calc::Cone => CONE_PAGES,
            Calc::Screw => SCREW_PAGES,
            Calc::Fits => FITS_PAGES,
            Calc::Tolerance => super::mech_calc::TOLERANCE_PAGES,
            Calc::Stack => super::mech_calc::STACK_PAGES,
            Calc::SplitHub => super::mech_calc::SPLIT_PAGES,
            Calc::SlottedHub => super::mech_calc::SLOTTED_PAGES,
            Calc::Drum => super::mech_calc::DRUM_PAGES,
            Calc::Disc => super::mech_calc::DISC_PAGES,
            Calc::ConeBrake => super::mech_calc::CONE_PAGES,
            Calc::Band => super::mech_calc::BAND_PAGES,
            Calc::BearingLife => super::mech_calc::BEARING_PAGES,
        }
    }
}

const EDGE: &[PickKind] = &[PickKind::Edge, PickKind::StraightEdge];
const CYLINDER: &[PickKind] = &[PickKind::Face, PickKind::Edge];

macro_rules! weld_material {
    () => {
        [
            Head("Joint Material"),
            Num("Yield Strength (MPa)", 235.0, " MPa"),
            Num("Ultimate Tensile Strength (MPa)", 360.0, " MPa"),
            Num("Safety Factor", 2.0, ""),
            Head("Calculation of Statically Loaded Weld"),
            Radio("Method", METHODS, 0),
            Num("Conversion Factor Tension", 1.0, ""),
            Num("Conversion Factor Shear", 0.8, ""),
        ]
    };
}

/// The static check's methods.
const METHODS: &[&str] = &[
    "Standard Calculation Procedure",
    "Method of Comparative Stresses",
];

/// Butt weld designs.
pub(super) const BUTT_DESIGNS: &[&str] = &[
    "Plates, Weld Square",
    "Plates, Weld Oblique",
    "Tube All Round",
];

/// Fillet weld groups (the order of `Group::ALL`).
pub(super) const GROUPS: &[&str] = &[
    "Single Weld",
    "Two Parallel Welds",
    "Two Horizontal Welds",
    "Three Sides",
    "All Round Rectangle",
    "All Round Circle",
];

const FATIGUE: &[Row] = &[
    Note(
        "Fatigue of welds needs the S-N data of welded details, which come from sold standards; the static check is on the first tab.",
    ),
    Check("Calculate Fatigue", false),
];

const BUTT_CALC: &[Row] = &{
    let m = weld_material!();
    [
        Sel(
            "edge",
            "Weld Edge",
            "select the weld's edge (optional: its length)",
            EDGE,
        ),
        Head("Weld Design"),
        Combo("Weld Design", BUTT_DESIGNS, 0),
        Head("Dimensions"),
        Num("Weld Thickness", 10.0, " mm"),
        Num("Plate Width", 100.0, " mm"),
        Num("Weld Angle", 60.0, "°"),
        Num("Tube Diameter", 60.0, " mm"),
        Num("Tube Wall", 4.0, " mm"),
        Head("Loads"),
        Num("Tensile Force (N)", 50_000.0, " N"),
        Num("Shear Force (N)", 0.0, " N"),
        Num("Bending Moment (N·m)", 0.0, " N·m"),
        Num("Bending Moment out of Plane (N·m)", 0.0, " N·m"),
        Num("Torque (N·m)", 0.0, " N·m"),
        m[0],
        m[1],
        m[2],
        m[3],
        m[4],
        m[5],
        m[6],
        m[7],
    ]
};

const FILLET_PLANE_CALC: &[Row] = &{
    let m = weld_material!();
    [
        Sel(
            "edge",
            "Weld Edge",
            "select the weld's edge (optional: its length)",
            EDGE,
        ),
        Head("Weld Design"),
        Combo("Weld Group", GROUPS, 1),
        Head("Dimensions"),
        Num("Weld Throat", 5.0, " mm"),
        Num("Weld Width", 80.0, " mm"),
        Num("Weld Height", 120.0, " mm"),
        Num("Weld Diameter", 60.0, " mm"),
        Head("Loads"),
        Num("Force (N)", 20_000.0, " N"),
        Num("Force Arm", 100.0, " mm"),
        Num("Horizontal Force (N)", 0.0, " N"),
        Num("Torque (N·m)", 0.0, " N·m"),
        m[0],
        m[1],
        m[2],
        m[3],
        m[4],
        m[5],
        m[6],
        m[7],
    ]
};

const FILLET_SPATIAL_CALC: &[Row] = &{
    let m = weld_material!();
    [
        Sel(
            "edge",
            "Weld Edge",
            "select the weld's edge (optional: its length)",
            EDGE,
        ),
        Head("Weld Design"),
        Combo("Weld Group", GROUPS, 4),
        Head("Dimensions"),
        Num("Weld Throat", 5.0, " mm"),
        Num("Weld Width", 80.0, " mm"),
        Num("Weld Height", 120.0, " mm"),
        Num("Weld Diameter", 60.0, " mm"),
        Head("Loads"),
        Num("Force (N)", 10_000.0, " N"),
        Num("Force Arm", 150.0, " mm"),
        Num("Horizontal Force (N)", 0.0, " N"),
        Num("Torque (N·m)", 0.0, " N·m"),
        Num("Normal Force (N)", 10_000.0, " N"),
        Num("Bending Moment about X (N·m)", 0.0, " N·m"),
        Num("Bending Moment about Y (N·m)", 0.0, " N·m"),
        m[0],
        m[1],
        m[2],
        m[3],
        m[4],
        m[5],
        m[6],
        m[7],
    ]
};

const PLUG_CALC: &[Row] = &{
    let m = weld_material!();
    [
        Head("Weld Design"),
        Combo("Weld Design", &["Plug Weld", "Groove Weld"], 0),
        Head("Dimensions"),
        Num("Number of Welds", 4.0, ""),
        Num("Weld Diameter", 16.0, " mm"),
        Num("Groove Length", 40.0, " mm"),
        Num("Plate Thickness", 8.0, " mm"),
        Head("Loads"),
        Num("Force (N)", 40_000.0, " N"),
        m[0],
        m[1],
        m[2],
        m[3],
        m[4],
        m[5],
        m[6],
        m[7],
    ]
};

const SPOT_CALC: &[Row] = &{
    let m = weld_material!();
    [
        Head("Dimensions"),
        Num("Number of Spots", 6.0, ""),
        Num("Spot Diameter", 6.0, " mm"),
        Num("Number of Shear Planes", 1.0, ""),
        Num("Sheet Thickness", 2.0, " mm"),
        Head("Loads"),
        Num("Force (N)", 6_000.0, " N"),
        m[0],
        m[1],
        m[2],
        m[3],
        m[4],
        m[5],
        m[6],
        m[7],
    ]
};

/// Butt Weld's pages.
pub(super) const BUTT_PAGES: &[Page] = &[
    Page("Calculation", BUTT_CALC),
    Page("Fatigue Calculation", FATIGUE),
];
/// Fillet Weld (plane)'s pages.
pub(super) const FILLET_PLANE_PAGES: &[Page] = &[
    Page("Calculation", FILLET_PLANE_CALC),
    Page("Fatigue Calculation", FATIGUE),
];
/// Fillet Weld (spatial)'s pages.
pub(super) const FILLET_SPATIAL_PAGES: &[Page] = &[
    Page("Calculation", FILLET_SPATIAL_CALC),
    Page("Fatigue Calculation", FATIGUE),
];
/// Plug and Groove Weld's pages.
pub(super) const PLUG_PAGES: &[Page] = &[Page("Calculation", PLUG_CALC)];
/// Spot Weld's pages.
pub(super) const SPOT_PAGES: &[Page] = &[Page("Calculation", SPOT_CALC)];

/// Interference fits' shaft tolerances.
pub(super) const PRESS_SHAFTS: &[&str] = &["n6", "p6", "r6", "s6", "t6", "u6"];

const PRESS_CALC: &[Row] = &[
    Sel(
        "shaft",
        "Shaft",
        "select the shaft's or the hub's cylindrical face (optional: the diameter)",
        CYLINDER,
    ),
    Head("Required Load"),
    Num("Torque (N·m)", 500.0, " N·m"),
    Num("Axial Force (N)", 0.0, " N"),
    Num("Safety Factor", 1.5, ""),
    Head("Dimensions"),
    Num("Shaft Diameter", 50.0, " mm"),
    Num("Hub Outer Diameter", 90.0, " mm"),
    Num("Shaft Bore Diameter", 0.0, " mm"),
    Num("Joint Length", 50.0, " mm"),
    Head("Limits and Fits"),
    Radio("Interference From", &["Fit", "Specify Manually"], 0),
    Combo("Hole Tolerance", &["H7"], 0),
    Combo("Shaft Tolerance", PRESS_SHAFTS, 5),
    Num("Minimum Interference", 0.03, " mm"),
    Num("Maximum Interference", 0.07, " mm"),
    Head("Advanced"),
    Num("Friction Factor", 0.12, ""),
    Num("Friction Factor (Pressing)", 0.08, ""),
    Num("Surface Smoothing", 0.008, " mm"),
    Head("Hub Material"),
    Num("Hub Modulus of Elasticity (MPa)", 210_000.0, " MPa"),
    Num("Hub Poisson's Ratio", 0.3, ""),
    Num("Hub Yield Strength (MPa)", 355.0, " MPa"),
    Num("Hub Thermal Expansion (1e-6/°C)", 11.5, ""),
    Head("Shaft Material"),
    Num("Shaft Modulus of Elasticity (MPa)", 210_000.0, " MPa"),
    Num("Shaft Poisson's Ratio", 0.3, ""),
    Num("Shaft Yield Strength (MPa)", 355.0, " MPa"),
    Num("Shaft Thermal Expansion (1e-6/°C)", 11.5, ""),
    Head("Temperature"),
    Num("Base Temperature (°C)", 20.0, " °C"),
    Num("Assembly Clearance", 0.02, " mm"),
];

const CONE_CALC: &[Row] = &[
    Sel(
        "shaft",
        "Shaft",
        "select the cone's face or its large rim (optional: the major diameter)",
        CYLINDER,
    ),
    Head("Loads"),
    Num("Torque (N·m)", 200.0, " N·m"),
    Num("Axial Force (N)", 30_000.0, " N"),
    Num("Safety Factor", 1.5, ""),
    Head("Dimensions"),
    Radio("Design", &["D, L, Taper Ratio", "D, L, Cone Angle"], 0),
    Num("Major Diameter", 40.0, " mm"),
    Num("Joint Length", 50.0, " mm"),
    Num("Taper Ratio 1 :", 10.0, ""),
    Num("Half Angle", 2.862, "°"),
    Num("Hub Outer Diameter", 70.0, " mm"),
    Head("Joint Properties"),
    Num("Friction Factor", 0.12, ""),
    Num("Allowable Pressure (MPa)", 90.0, " MPa"),
];

/// Cylindrical Press Fit's pages.
pub(super) const PRESS_PAGES: &[Page] = &[Page("Calculation", PRESS_CALC)];
/// Cone Joint's pages.
pub(super) const CONE_PAGES: &[Page] = &[Page("Calculation", CONE_CALC)];

/// Power screw profiles (the order of `profile_of`).
pub(super) const PROFILES: &[&str] = &["Trapezoidal (ISO)", "Acme", "Square"];
/// End conditions (the order of `Ends::ALL`).
pub(super) const ENDS: &[&str] = &[
    "Fixed - Free",
    "Pinned - Pinned",
    "Fixed - Pinned",
    "Fixed - Fixed",
];

const SCREW_CALC: &[Row] = &[
    Head("Type of Strength Calculation"),
    Radio(
        "Type of Strength Calculation",
        &[
            "Screw Diameter Design",
            "Material Design",
            "Check Calculation",
        ],
        2,
    ),
    Head("Loads"),
    Num("Axial Force (N)", 10_000.0, " N"),
    Num("Torque (N·m)", 0.0, " N·m"),
    Num("Thread Friction Factor", 0.1, ""),
    Radio(
        "Type of Transmission",
        &["Rotation to Shift", "Shift to Rotation"],
        0,
    ),
    Head("Screw and Nut Dimensions"),
    Combo("Thread", PROFILES, 0),
    Num("Thread Diameter", 24.0, " mm"),
    Num("Pitch", 5.0, " mm"),
    Num("Number of Starts", 1.0, ""),
    Num("Nut Height", 40.0, " mm"),
    Num("Collar Diameter", 0.0, " mm"),
    Num("Collar Friction Factor", 0.1, ""),
    Head("Buckling"),
    Check("Screw in Compression", true),
    Combo("End Conditions", ENDS, 1),
    Num("Maximum Length", 400.0, " mm"),
    Head("Material"),
    Num("Allowable Thread Pressure (MPa)", 10.0, " MPa"),
    Num("Modulus of Elasticity (MPa)", 210_000.0, " MPa"),
    Num("Yield Strength (MPa)", 355.0, " MPa"),
    Num("Safety Factor", 2.0, ""),
];

/// Power Screw's pages.
pub(super) const SCREW_PAGES: &[Page] = &[Page("Calculation", SCREW_CALC)];

const FITS_CALC: &[Row] = &[
    Sel(
        "feature",
        "Hole or Shaft",
        "select a cylindrical face (optional: the basic size)",
        CYLINDER,
    ),
    Head("Basic Size"),
    Num("Basic Size", 50.0, " mm"),
    Head("Fit"),
    Combo("Hole Tolerance", &crate::drawing::fits::HOLES, 1),
    Combo("Shaft Tolerance", &crate::drawing::fits::SHAFTS, 7),
    Head("Preferred Fits"),
    Radio("System", &["Hole Basis", "Shaft Basis"], 0),
    Num("Minimum Clearance", 0.0, " mm"),
    Num("Maximum Clearance", 0.1, " mm"),
];

/// Limits and Fits' pages.
pub(super) const FITS_PAGES: &[Page] = &[Page("Calculation", FITS_CALC)];

/// The panel's values.
pub(super) trait Values {
    /// A number row.
    fn num(&self, tab: usize, label: &str) -> Option<f64>;
    /// A choice row's index.
    fn index(&self, tab: usize, label: &str) -> usize;
    /// A check box.
    fn check(&self, tab: usize, label: &str) -> bool;
    /// The dimension chain (Tolerance Calculator, Tolerance Analysis); a
    /// default chain when the values hold none.
    fn chain(&self) -> Option<&super::mech_calc::ChainList> {
        None
    }
}

impl Values for PartDialog {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        PartDialog::num(self, tab, label)
    }
    fn index(&self, tab: usize, label: &str) -> usize {
        PartDialog::index(self, tab, label)
    }
    fn check(&self, tab: usize, label: &str) -> bool {
        PartDialog::check(self, tab, label)
    }
    fn chain(&self) -> Option<&super::mech_calc::ChainList> {
        Some(&self.chain)
    }
}

/// Which calculator panel `d` is.
pub(super) fn which_of(d: &PartDialog) -> Option<Calc> {
    use super::asm_planned::AsmPlanned as A;
    match d.kind {
        Planned::Asm(A::ButtWeld) => Some(Calc::Butt),
        Planned::Asm(A::FilletWeldPlane) => Some(Calc::FilletPlane),
        Planned::Asm(A::FilletWeldSpatial) => Some(Calc::FilletSpatial),
        Planned::Asm(A::PlugWeld) => Some(Calc::Plug),
        Planned::Asm(A::SpotWeld) => Some(Calc::Spot),
        Planned::Asm(A::PressFit) => Some(Calc::PressFit),
        Planned::Asm(A::ConeJoint) => Some(Calc::Cone),
        Planned::Asm(A::PowerScrew) => Some(Calc::Screw),
        Planned::Asm(A::LimitsFits) => Some(Calc::Fits),
        Planned::Asm(A::ToleranceCalc) => Some(Calc::Tolerance),
        Planned::Asm(A::ToleranceAnalysis) => Some(Calc::Stack),
        Planned::Asm(A::SeparatedHub) => Some(Calc::SplitHub),
        Planned::Asm(A::SlottedHub) => Some(Calc::SlottedHub),
        Planned::Asm(A::DrumBrake) => Some(Calc::Drum),
        Planned::Asm(A::DiscBrake) => Some(Calc::Disc),
        Planned::Asm(A::ConeBrake) => Some(Calc::ConeBrake),
        Planned::Asm(A::BandBrake) => Some(Calc::Band),
        Planned::Asm(A::BearingCalc) => Some(Calc::BearingLife),
        _ => None,
    }
}

fn n(v: &dyn Values, label: &str, default: f64) -> f64 {
    v.num(0, label).filter(|x| x.is_finite()).unwrap_or(default)
}

/// The weld material and the check's method.
pub(super) fn strength_of(v: &dyn Values) -> Strength {
    Strength {
        yield_strength: n(v, "Yield Strength (MPa)", 235.0),
        ultimate: n(v, "Ultimate Tensile Strength (MPa)", 360.0),
        safety: n(v, "Safety Factor", 2.0),
        alpha_normal: n(v, "Conversion Factor Tension", 1.0),
        alpha_shear: n(v, "Conversion Factor Shear", 0.8),
        method: if v.index(0, "Method") == 1 {
            Method::Comparative
        } else {
            Method::Standard
        },
    }
}

/// The butt weld the panel describes.
pub(super) fn butt_of(v: &dyn Values) -> ButtWeld {
    let design = match v.index(0, "Weld Design") {
        1 => ButtDesign::Oblique,
        2 => ButtDesign::Tube,
        _ => ButtDesign::Plate,
    };
    let tube = design == ButtDesign::Tube;
    ButtWeld {
        design,
        thickness: n(v, "Weld Thickness", 10.0),
        width: n(v, "Plate Width", 100.0),
        angle: n(v, "Weld Angle", 60.0),
        tube_d: n(v, "Tube Diameter", 60.0),
        tube_t: n(v, "Tube Wall", 4.0),
        force: n(v, "Tensile Force (N)", 0.0),
        shear: n(v, "Shear Force (N)", 0.0),
        moment_in_plane: n(v, "Bending Moment (N·m)", 0.0) * 1000.0,
        moment_out: if tube {
            n(v, "Torque (N·m)", 0.0)
        } else {
            n(v, "Bending Moment out of Plane (N·m)", 0.0)
        } * 1000.0,
    }
}

/// The fillet weld group the panel describes (`spatial`: its out-of-plane loads too).
pub(super) fn fillet_of(v: &dyn Values, spatial: bool) -> FilletWeld {
    let s = |l: &str| if spatial { n(v, l, 0.0) } else { 0.0 };
    FilletWeld {
        group: Group::ALL
            .get(v.index(0, "Weld Group"))
            .copied()
            .unwrap_or_default(),
        throat: n(v, "Weld Throat", 5.0),
        width: n(v, "Weld Width", 80.0),
        height: n(v, "Weld Height", 120.0),
        diameter: n(v, "Weld Diameter", 60.0),
        force: n(v, "Force (N)", 0.0),
        arm: n(v, "Force Arm", 0.0),
        force_x: n(v, "Horizontal Force (N)", 0.0),
        torque: n(v, "Torque (N·m)", 0.0) * 1000.0,
        normal: s("Normal Force (N)"),
        moment_x: s("Bending Moment about X (N·m)") * 1000.0,
        moment_y: s("Bending Moment about Y (N·m)") * 1000.0,
    }
}

/// The plug or groove welds the panel describes.
pub(super) fn plug_of(v: &dyn Values) -> PlugWeld {
    PlugWeld {
        design: if v.index(0, "Weld Design") == 1 {
            PlugDesign::Groove
        } else {
            PlugDesign::Plug
        },
        count: n(v, "Number of Welds", 4.0),
        diameter: n(v, "Weld Diameter", 16.0),
        length: n(v, "Groove Length", 40.0),
        thickness: n(v, "Plate Thickness", 8.0),
        force: n(v, "Force (N)", 0.0),
    }
}

/// The spot welds the panel describes.
pub(super) fn spot_of(v: &dyn Values) -> SpotWeld {
    SpotWeld {
        count: n(v, "Number of Spots", 6.0),
        diameter: n(v, "Spot Diameter", 6.0),
        planes: n(v, "Number of Shear Planes", 1.0),
        thickness: n(v, "Sheet Thickness", 2.0),
        force: n(v, "Force (N)", 0.0),
    }
}

fn material(v: &dyn Values, part: &str) -> Material {
    let l = |what: &str| format!("{part} {what}");
    Material {
        e: n(v, &l("Modulus of Elasticity (MPa)"), 210_000.0),
        nu: n(v, &l("Poisson's Ratio"), 0.3),
        yield_strength: n(v, &l("Yield Strength (MPa)"), 355.0),
        alpha: n(v, &l("Thermal Expansion (1e-6/°C)"), 11.5) * 1e-6,
    }
}

/// The press fit the panel describes.
pub(super) fn press_of(v: &dyn Values) -> PressFit {
    PressFit {
        d: n(v, "Shaft Diameter", 50.0),
        di: n(v, "Shaft Bore Diameter", 0.0),
        dh: n(v, "Hub Outer Diameter", 90.0),
        length: n(v, "Joint Length", 50.0),
        torque: n(v, "Torque (N·m)", 0.0) * 1000.0,
        axial: n(v, "Axial Force (N)", 0.0),
        safety: n(v, "Safety Factor", 1.5),
        friction: n(v, "Friction Factor", 0.12),
        press_friction: n(v, "Friction Factor (Pressing)", 0.08),
        smoothing: n(v, "Surface Smoothing", 0.0),
        hub: material(v, "Hub"),
        shaft: material(v, "Shaft"),
        input: if v.index(0, "Interference From") == 1 {
            FitInput::Interference
        } else {
            FitInput::Fit
        },
        hole: "H7".into(),
        shaft_tol: PRESS_SHAFTS
            .get(v.index(0, "Shaft Tolerance"))
            .copied()
            .unwrap_or("u6")
            .into(),
        min_interference: n(v, "Minimum Interference", 0.03),
        max_interference: n(v, "Maximum Interference", 0.07),
        room: n(v, "Base Temperature (°C)", 20.0),
        clearance: n(v, "Assembly Clearance", 0.0),
    }
}

/// The cone joint the panel describes.
pub(super) fn cone_of(v: &dyn Values) -> ConeJoint {
    ConeJoint {
        size: if v.index(0, "Design") == 1 {
            ConeSize::Angle
        } else {
            ConeSize::Taper
        },
        d_large: n(v, "Major Diameter", 40.0),
        length: n(v, "Joint Length", 50.0),
        taper: n(v, "Taper Ratio 1 :", 10.0),
        half_angle: n(v, "Half Angle", 2.862),
        dh: n(v, "Hub Outer Diameter", 70.0),
        torque: n(v, "Torque (N·m)", 0.0) * 1000.0,
        axial: n(v, "Axial Force (N)", 0.0),
        friction: n(v, "Friction Factor", 0.12),
        safety: n(v, "Safety Factor", 1.5),
        allowed_pressure: n(v, "Allowable Pressure (MPa)", 90.0),
    }
}

/// The thread profile of index `i` of [`PROFILES`].
pub(super) fn profile_of(i: usize) -> Profile {
    match i {
        1 => Profile::Acme,
        2 => Profile::Square,
        _ => Profile::Trapezoidal,
    }
}

/// The power screw the panel describes.
pub(super) fn screw_of(v: &dyn Values) -> PowerScrew {
    PowerScrew {
        profile: profile_of(v.index(0, "Thread")),
        d: n(v, "Thread Diameter", 24.0),
        pitch: n(v, "Pitch", 5.0),
        starts: n(v, "Number of Starts", 1.0),
        force: n(v, "Axial Force (N)", 0.0),
        torque: n(v, "Torque (N·m)", 0.0) * 1000.0,
        friction: n(v, "Thread Friction Factor", 0.1),
        collar_friction: n(v, "Collar Friction Factor", 0.1),
        collar: n(v, "Collar Diameter", 0.0),
        nut: n(v, "Nut Height", 40.0),
        length: n(v, "Maximum Length", 0.0),
        ends: Ends::ALL
            .get(v.index(0, "End Conditions"))
            .copied()
            .unwrap_or_default(),
        compression: v.check(0, "Screw in Compression"),
        transmission: if v.index(0, "Type of Transmission") == 1 {
            Transmission::ShiftToRotation
        } else {
            Transmission::RotationToShift
        },
        yield_strength: n(v, "Yield Strength (MPa)", 355.0),
        e: n(v, "Modulus of Elasticity (MPa)", 210_000.0),
        allowed_pressure: n(v, "Allowable Thread Pressure (MPa)", 10.0),
        safety: n(v, "Safety Factor", 2.0),
    }
}

/// The codes the Limits and Fits panel chose.
pub(super) fn fit_codes(v: &dyn Values) -> (&'static str, &'static str) {
    use crate::drawing::fits::{HOLES, SHAFTS};
    (
        HOLES
            .get(v.index(0, "Hole Tolerance"))
            .copied()
            .unwrap_or("H7"),
        SHAFTS
            .get(v.index(0, "Shaft Tolerance"))
            .copied()
            .unwrap_or("g6"),
    )
}

/// Rows hidden by the panel's choices (they do not apply).
pub(super) fn row_hidden(d: &PartDialog, ti: usize, label: &str) -> bool {
    let Some(c) = which_of(d) else {
        return false;
    };
    hidden(c, d, ti, label)
}

/// [`row_hidden`] over any values.
pub(super) fn hidden(c: Calc, v: &dyn Values, ti: usize, label: &str) -> bool {
    if ti != 0 {
        return false;
    }
    let weld_method = matches!(
        c,
        Calc::Butt | Calc::FilletPlane | Calc::FilletSpatial | Calc::Plug | Calc::Spot
    ) && matches!(
        label,
        "Conversion Factor Tension" | "Conversion Factor Shear"
    ) && v.index(0, "Method") != 1;
    if weld_method {
        return true;
    }
    match c {
        Calc::Butt => {
            let design = v.index(0, "Weld Design");
            match label {
                "Weld Thickness" | "Plate Width" | "Bending Moment out of Plane (N·m)" => {
                    design == 2
                }
                "Weld Angle" => design != 1,
                "Tube Diameter" | "Tube Wall" | "Torque (N·m)" => design != 2,
                _ => false,
            }
        }
        Calc::FilletPlane | Calc::FilletSpatial => {
            let g = Group::ALL
                .get(v.index(0, "Weld Group"))
                .copied()
                .unwrap_or_default();
            match label {
                "Weld Width" => matches!(g, Group::Single | Group::Circle),
                "Weld Height" => matches!(g, Group::Horizontal | Group::Circle),
                "Weld Diameter" => g != Group::Circle,
                _ => false,
            }
        }
        Calc::Plug => label == "Groove Length" && v.index(0, "Weld Design") != 1,
        Calc::PressFit => {
            let manual = v.index(0, "Interference From") == 1;
            match label {
                "Hole Tolerance" | "Shaft Tolerance" => manual,
                "Minimum Interference" | "Maximum Interference" => !manual,
                _ => false,
            }
        }
        Calc::Cone => {
            let angle = v.index(0, "Design") == 1;
            match label {
                "Taper Ratio 1 :" => angle,
                "Half Angle" => !angle,
                _ => false,
            }
        }
        Calc::Screw => {
            matches!(label, "End Conditions" | "Maximum Length")
                && !v.check(0, "Screw in Compression")
        }
        Calc::Spot | Calc::Fits => false,
        c => super::mech_calc::hidden(c, v, label),
    }
}

/// Options shown without their logic, with the reason.
pub(super) fn row_off(d: &PartDialog, label: &str) -> Option<&'static str> {
    let c = which_of(d)?;
    if let Some(r) = super::mech_calc::row_off(c, d, label) {
        return Some(r);
    }
    (label == "Calculate Fatigue").then_some(
        "The S-N curves of welded details come from sold standards (Eurocode 3, IIW): no free source to build on (spec 6.2-calculators §1)",
    )
}

/// Pa as MPa text.
fn mpa(v: f64) -> String {
    format!("{v:.1} MPa")
}

fn status(ok: bool) -> Status {
    if ok { Status::Ok } else { Status::Fail }
}

/// The weld check's rows.
fn stress_rows(s: &Stresses, st: &Strength, rows: &mut Vec<ResultRow>, warn: &mut Vec<String>) {
    rows.push(ResultRow::new("Normal Stress", mpa(s.normal)));
    rows.push(ResultRow::new("Shear Stress", mpa(s.shear)));
    rows.push(
        ResultRow::new("Reduced Stress", mpa(s.reduced)).formula("σred = √(σ² + 3τ²)".to_owned()),
    );
    if st.method == Method::Comparative {
        rows.push(
            ResultRow::new("Comparative Stress", mpa(s.compared))
                .formula("σc = √((σ/αn)² + 3(τ/αt)²)".to_owned()),
        );
    }
    rows.push(
        ResultRow::new("Allowable Stress", mpa(s.allowed)).formula("σA = Sy / nS".to_owned()),
    );
    let safety = if s.safety.is_finite() {
        format!("{:.2}", s.safety)
    } else {
        "∞".into()
    };
    rows.push(
        ResultRow::new(
            "Check",
            if s.ok() { "Positive" } else { "Negative" }.to_owned(),
        )
        .status(status(s.ok())),
    );
    rows.push(ResultRow::new("Static Safety", safety).status(status(s.ok())));
    if !s.ok() {
        warn.push(format!(
            "the weld's stress {:.1} MPa exceeds the allowable {:.1} MPa",
            s.compared, s.allowed
        ));
    }
    if st.yield_strength > st.ultimate {
        warn.push("the yield strength exceeds the ultimate strength".into());
    }
}

type Out = (Vec<ResultRow>, Vec<String>, Option<String>);

/// The results, warnings and the error that stopped them.
pub(super) fn results(c: Calc, v: &dyn Values) -> Out {
    let mut rows = Vec::new();
    let mut warn = Vec::new();
    let r = match c {
        Calc::Butt => butt_rows(v, &mut rows, &mut warn),
        Calc::FilletPlane => fillet_rows(v, false, &mut rows, &mut warn),
        Calc::FilletSpatial => fillet_rows(v, true, &mut rows, &mut warn),
        Calc::Plug => plug_rows(v, &mut rows, &mut warn),
        Calc::Spot => spot_rows(v, &mut rows, &mut warn),
        Calc::PressFit => press_rows(v, &mut rows, &mut warn),
        Calc::Cone => cone_rows(v, &mut rows, &mut warn),
        Calc::Screw => screw_rows(v, &mut rows, &mut warn),
        Calc::Fits => fits_rows(v, &mut rows, &mut warn),
        c => super::mech_calc::rows(c, v, (&mut rows, &mut warn)),
    };
    match r {
        Ok(()) => (rows, warn, None),
        Err(e) => (Vec::new(), Vec::new(), Some(e)),
    }
}

fn butt_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let st = strength_of(v);
    let w = butt_of(v);
    let r = w.calculate(&st)?;
    rows.push(ResultRow::new("Weld Length", format!("{:.1} mm", r.length)));
    rows.push(ResultRow::new("Weld Area", format!("{:.0} mm²", r.area)));
    rows.push(ResultRow::new(
        "Section Modulus",
        format!("{:.0} mm³", r.modulus),
    ));
    stress_rows(&r.stresses, &st, rows, warn);
    Ok(())
}

fn fillet_rows(
    v: &dyn Values,
    spatial: bool,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let st = strength_of(v);
    let w = fillet_of(v, spatial);
    let r = w.calculate(&st)?;
    rows.push(
        ResultRow::new("Weld Leg", format!("{:.2} mm", r.leg)).formula("z = a √2".to_owned()),
    );
    rows.push(ResultRow::new(
        "Weld Length",
        format!("{:.1} mm", r.lines.length),
    ));
    rows.push(
        ResultRow::new("Weld Area", format!("{:.0} mm²", r.area)).formula("A = a Σl".to_owned()),
    );
    rows.push(ResultRow::new(
        "Centroid",
        format!(
            "x {:.1}, y {:.1} mm",
            r.lines.centroid[0], r.lines.centroid[1]
        ),
    ));
    rows.push(
        ResultRow::new("Polar Moment of the Weld", format!("{:.0} mm⁴", r.polar))
            .formula("J = a (Ix + Iy) of the lines".to_owned()),
    );
    rows.push(ResultRow::new(
        "Most Loaded Point",
        format!("x {:.1}, y {:.1} mm", r.at[0], r.at[1]),
    ));
    stress_rows(&r.stresses, &st, rows, warn);
    rows.push(
        ResultRow::new(
            "Smallest Weld Throat",
            format!("{:.2} mm", r.smallest_throat),
        )
        .formula("amin = a σc / σA".to_owned()),
    );
    Ok(())
}

fn plug_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let st = strength_of(v);
    let w = plug_of(v);
    let r = w.calculate(&st)?;
    rows.push(ResultRow::new("Weld Area", format!("{:.0} mm²", r.area)));
    rows.push(
        ResultRow::new("Pressure on the Plate", mpa(r.pressure))
            .formula("p = F / (n d s)".to_owned()),
    );
    stress_rows(&r.stresses, &st, rows, warn);
    rows.push(ResultRow::new("Fewest Welds", format!("{:.0}", r.fewest)));
    Ok(())
}

fn spot_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let st = strength_of(v);
    let w = spot_of(v);
    let r = w.calculate(&st)?;
    rows.push(
        ResultRow::new("Pressure on the Sheet", mpa(r.pressure))
            .formula("p = F / (n d s)".to_owned()),
    );
    stress_rows(&r.stresses, &st, rows, warn);
    rows.push(ResultRow::new("Fewest Spots", format!("{:.0}", r.fewest)));
    rows.push(ResultRow::new(
        "Usual Spot Diameter",
        format!("{:.1} mm", r.usual_diameter),
    ));
    if (w.diameter - r.usual_diameter).abs() > 0.4 * r.usual_diameter {
        warn.push(format!(
            "a spot of Ø{:.1} is far from the usual Ø{:.1} for this sheet",
            w.diameter, r.usual_diameter
        ));
    }
    Ok(())
}

fn press_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let f = press_of(v);
    let r = f.calculate()?;
    let um = |x: f64| format!("{:.1} µm", x * 1000.0);
    if f.input == FitInput::Fit {
        rows.push(ResultRow::new("Fit", format!("{}/{}", f.hole, f.shaft_tol)));
    }
    rows.push(ResultRow::new(
        "Interference",
        format!("{} … {}", um(r.range.0), um(r.range.1)),
    ));
    rows.push(
        ResultRow::new("Minimum Pressure Needed", mpa(r.p_needed))
            .formula("pmin = nS √((2T/d)² + Fa²) / (μ π d l)".to_owned()),
    );
    rows.push(
        ResultRow::new("Maximum Allowed Pressure", mpa(r.p_allowed))
            .formula("pmax = min(Sy,hub / kh, Sy,shaft / ks)".to_owned()),
    );
    let needed_ok = r.range.0 >= r.needed - 1e-12;
    let allowed_ok = r.range.1 <= r.allowed + 1e-12;
    rows.push(
        ResultRow::new("Smallest Interference Needed", um(r.needed))
            .formula("δmin = pmin K + smoothing".to_owned())
            .status(status(needed_ok)),
    );
    rows.push(
        ResultRow::new("Largest Interference Allowed", um(r.allowed))
            .formula("δmax = pmax K + smoothing".to_owned())
            .status(status(allowed_ok)),
    );
    rows.push(
        ResultRow::new(
            "Pressure",
            format!("{:.1} … {:.1} MPa", r.pressure.0, r.pressure.1),
        )
        .formula("p = (δ − smoothing) / K".to_owned()),
    );
    rows.push(
        ResultRow::new(
            "Torque Capacity",
            format!("{:.1} N·m", r.torque_capacity / 1000.0),
        )
        .formula("T = μ p π d² l / 2".to_owned()),
    );
    rows.push(
        ResultRow::new("Axial Capacity", format!("{:.0} N", r.axial_capacity))
            .formula("F = μ p π d l".to_owned()),
    );
    rows.push(
        ResultRow::new("Press-in Force", format!("{:.0} N", r.press_force))
            .formula("Fp = μp pmax π d l".to_owned()),
    );
    rows.push(
        ResultRow::new("Hub Stress", mpa(r.hub_stress))
            .status(status(r.hub_stress <= f.hub.yield_strength)),
    );
    rows.push(
        ResultRow::new("Shaft Stress", mpa(r.shaft_stress))
            .status(status(r.shaft_stress <= f.shaft.yield_strength)),
    );
    rows.push(
        ResultRow::new(
            "Hub Heating Temperature",
            format!("{:.0} °C", r.hub_temperature),
        )
        .formula("t = t0 + (δmax + c) / (αh d)".to_owned()),
    );
    rows.push(ResultRow::new(
        "Shaft Cooling Temperature",
        format!("{:.0} °C", r.shaft_temperature),
    ));
    match r.suggested {
        Some((h, s)) => rows.push(ResultRow::new("Suggested Fit", format!("{h}/{s}"))),
        None => {
            warn.push("no H7 interference fit of our table meets both limits at this size".into())
        }
    }
    if !needed_ok {
        warn.push(format!(
            "the smallest interference {} does not carry the load (needs {})",
            um(r.range.0),
            um(r.needed)
        ));
    }
    if !allowed_ok {
        warn.push(format!(
            "the largest interference {} yields a part (at most {})",
            um(r.range.1),
            um(r.allowed)
        ));
    }
    if r.needed > r.allowed {
        warn.push("no interference both carries the load and keeps the parts elastic".into());
    }
    if r.hub_temperature > 350.0 {
        warn.push(format!(
            "heating the hub to {:.0} °C may change the steel's temper",
            r.hub_temperature
        ));
    }
    Ok(())
}

fn cone_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let c = cone_of(v);
    let r = c.calculate()?;
    rows.push(ResultRow::new(
        "Cone Angle",
        format!("{:.3}°", 2.0 * r.half_angle.to_degrees()),
    ));
    rows.push(ResultRow::new(
        "Minor Diameter",
        format!("{:.2} mm", r.d_small),
    ));
    rows.push(ResultRow::new("Mean Diameter", format!("{:.2} mm", r.dm)));
    let carried = r.torque_capacity >= c.safety * c.torque;
    rows.push(
        ResultRow::new("Axial Force Needed", format!("{:.0} N", r.axial_needed))
            .formula("Fa = nS T (sin(α/2) + μ cos(α/2)) · 2 / (μ dm)".to_owned()),
    );
    rows.push(
        ResultRow::new(
            "Torque Capacity",
            format!("{:.1} N·m", r.torque_capacity / 1000.0),
        )
        .formula("T = μ Fa dm / (2 (sin(α/2) + μ cos(α/2)))".to_owned())
        .status(status(carried)),
    );
    let p_ok = r.pressure <= c.allowed_pressure;
    rows.push(
        ResultRow::new("Contact Pressure", mpa(r.pressure))
            .formula("p = Fa cos(α/2) / (π dm l (sin(α/2) + μ cos(α/2)))".to_owned())
            .status(status(p_ok)),
    );
    rows.push(ResultRow::new("Hub Stress", mpa(r.hub_stress)));
    rows.push(ResultRow::new(
        "Self-Locking",
        if r.self_locking { "Yes" } else { "No" }.to_owned(),
    ));
    if r.self_locking {
        rows.push(ResultRow::new(
            "Release Force",
            format!("{:.0} N", r.release_force),
        ));
    }
    if !carried {
        warn.push(format!(
            "the axial force carries {:.1} N·m, less than {:.1} N·m with the safety",
            r.torque_capacity / 1000.0,
            c.safety * c.torque / 1000.0
        ));
    }
    if !p_ok {
        warn.push(format!(
            "the pressure {:.1} MPa exceeds the allowable {:.0} MPa",
            r.pressure, c.allowed_pressure
        ));
    }
    Ok(())
}

fn screw_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let s = screw_of(v);
    let r = s.calculate()?;
    let mode = v.index(0, "Type of Strength Calculation");
    rows.push(ResultRow::new("Mean Diameter", format!("{:.2} mm", r.d2)));
    rows.push(ResultRow::new("Minor Diameter", format!("{:.2} mm", r.d3)));
    rows.push(ResultRow::new("Lead", format!("{:.2} mm", r.lead)));
    rows.push(
        ResultRow::new("Helix Angle", format!("{:.2}°", r.lead_angle.to_degrees()))
            .formula("tan λ = Ph / (π d2)".to_owned()),
    );
    rows.push(
        ResultRow::new(
            "Friction Angle",
            format!("{:.2}°", r.friction_angle.to_degrees()),
        )
        .formula("tan φ' = μ / cos β".to_owned()),
    );
    rows.push(
        ResultRow::new("Torque to Raise", format!("{:.2} N·m", r.raise / 1000.0))
            .formula("Tr = F d2/2 · (Ph + π μ' d2)/(π d2 − μ' Ph) + μc F dc/2".to_owned()),
    );
    rows.push(
        ResultRow::new("Torque to Lower", format!("{:.2} N·m", r.lower / 1000.0))
            .formula("Tl = F d2/2 · (π μ' d2 − Ph)/(π d2 + μ' Ph) + μc F dc/2".to_owned()),
    );
    let back = s.transmission == Transmission::ShiftToRotation;
    rows.push(
        ResultRow::new(
            "Efficiency",
            format!(
                "{:.1} %",
                100.0
                    * if back {
                        r.back_efficiency
                    } else {
                        r.efficiency
                    }
            ),
        )
        .formula(
            if back {
                "η' = tan(λ − φ') / tan λ"
            } else {
                "η = F Ph / (2π Tr)"
            }
            .to_owned(),
        ),
    );
    rows.push(ResultRow::new(
        "Self-Locking",
        if r.self_locking { "Yes" } else { "No" }.to_owned(),
    ));
    if back && r.self_locking {
        warn.push("the thread is self-locking: a thrust cannot turn the screw".into());
    }
    if s.torque > 0.0 && !back {
        rows.push(ResultRow::new(
            "Axial Force from the Torque",
            format!("{:.0} N", r.thrust),
        ));
    }
    rows.push(
        ResultRow::new("Axial Stress", mpa(r.axial_stress)).formula("σ = 4F / (π d3²)".to_owned()),
    );
    rows.push(
        ResultRow::new("Torsional Stress", mpa(r.torsion)).formula("τ = 16 T / (π d3³)".to_owned()),
    );
    let yield_ok = r.yield_safety >= s.safety;
    rows.push(
        ResultRow::new("Reduced Stress", mpa(r.reduced)).formula("σred = √(σ² + 3τ²)".to_owned()),
    );
    rows.push(
        ResultRow::new("Safety against Yield", format!("{:.2}", r.yield_safety))
            .status(status(yield_ok)),
    );
    let p_ok = r.pressure <= s.allowed_pressure;
    rows.push(
        ResultRow::new("Thread Pressure", mpa(r.pressure))
            .formula("p = F P / (π d2 H1 H)".to_owned())
            .status(status(p_ok)),
    );
    if s.compression {
        let b_ok = r.buckling_safety >= s.safety;
        rows.push(
            ResultRow::new("Slenderness", format!("{:.0}", r.slenderness))
                .formula("λ = L / i, i = d3/4".to_owned()),
        );
        rows.push(
            ResultRow::new("Critical Force", format!("{:.0} N", r.critical)).formula(
                if r.johnson {
                    "Fcr = Sy A (1 − Sy λ² / (4 m π² E)) (Johnson)"
                } else {
                    "Fcr = m π² E A / λ² (Euler)"
                }
                .to_owned(),
            ),
        );
        rows.push(
            ResultRow::new(
                "Safety against Buckling",
                format!("{:.2}", r.buckling_safety),
            )
            .status(status(b_ok)),
        );
        if !b_ok {
            warn.push(format!(
                "the screw buckles at {:.0} N: safety {:.2} below {:.2}",
                r.critical, r.buckling_safety, s.safety
            ));
        }
    }
    match mode {
        0 => match r.smallest {
            Some((d, p)) => rows.push(ResultRow::new(
                "Smallest Standard Thread",
                format!(
                    "{} × {}",
                    super::cam_picture::fmt(d),
                    super::cam_picture::fmt(p)
                ),
            )),
            None => warn.push("no standard size of the profile holds the load".into()),
        },
        1 => rows.push(ResultRow::new("Yield Strength Needed", mpa(r.needed_yield))),
        _ => {}
    }
    if !yield_ok {
        warn.push(format!(
            "the safety against yield {:.2} is below {:.2}",
            r.yield_safety, s.safety
        ));
    }
    if !p_ok {
        warn.push(format!(
            "the thread pressure {:.1} MPa exceeds the allowable {:.0} MPa (a taller nut)",
            r.pressure, s.allowed_pressure
        ));
    }
    Ok(())
}

fn fits_rows(
    v: &dyn Values,
    rows: &mut Vec<ResultRow>,
    warn: &mut Vec<String>,
) -> Result<(), String> {
    let size = n(v, "Basic Size", 50.0);
    let (h, s) = fit_codes(v);
    let f = limits_fits::fit(size, h, s)?;
    let um = |x: f64| format!("{} µm", signed_microns(x));
    let lim = |x: (f64, f64)| format!("{:.3} … {:.3} mm", x.1, x.0);
    rows.push(ResultRow::new(
        "Fit",
        format!("Ø{} {h}/{s}", super::cam_picture::fmt(size)),
    ));
    rows.push(ResultRow::new("Kind of Fit", f.kind.name().to_owned()));
    rows.push(ResultRow::new(
        "Hole Deviations",
        format!("{} / {}", um(f.hole.0), um(f.hole.1)),
    ));
    rows.push(ResultRow::new(
        "Shaft Deviations",
        format!("{} / {}", um(f.shaft.0), um(f.shaft.1)),
    ));
    rows.push(ResultRow::new("Hole Limits", lim(f.hole_limits())));
    rows.push(ResultRow::new("Shaft Limits", lim(f.shaft_limits())));
    let cl = |x: f64| {
        if x >= 0.0 {
            format!("clearance {:.0} µm", x * 1000.0)
        } else {
            format!("interference {:.0} µm", -x * 1000.0)
        }
    };
    rows.push(
        ResultRow::new("Largest Clearance", cl(f.max_clearance)).formula("ES − ei".to_owned()),
    );
    rows.push(
        ResultRow::new("Smallest Clearance", cl(f.min_clearance)).formula("EI − es".to_owned()),
    );
    rows.push(
        ResultRow::new("Fit Tolerance", format!("{:.0} µm", f.tolerance() * 1000.0))
            .formula("IT hole + IT shaft".to_owned()),
    );
    let system = if v.index(0, "System") == 1 {
        System::ShaftBasis
    } else {
        System::HoleBasis
    };
    let (lo, hi) = (
        n(v, "Minimum Clearance", 0.0),
        n(v, "Maximum Clearance", 0.1),
    );
    let within = limits_fits::fits_within(system, size, lo, hi);
    let ok = lo <= f.min_clearance + 1e-12 && f.max_clearance <= hi + 1e-12;
    rows.push(
        ResultRow::new(
            "Within the Required Clearance",
            if ok { "Yes" } else { "No" }.to_owned(),
        )
        .status(if ok { Status::Ok } else { Status::Warning }),
    );
    if within.is_empty() {
        warn.push("no preferred fit lies within the required clearance".into());
    } else {
        let names: Vec<String> = within
            .iter()
            .map(|f| format!("{}/{}", f.codes.0, f.codes.1))
            .collect();
        rows.push(ResultRow::new("Preferred Fits Within", names.join(", ")));
    }
    if f.kind == FitKind::Interference && (h.starts_with('H') && s.starts_with('h')) {
        warn.push("an H hole on an h shaft cannot interfere".into());
    }
    Ok(())
}

/// The window's lines of a calculator panel.
pub(super) fn lines_of(d: &PartDialog) -> Option<super::gear_key::Lines> {
    let c = which_of(d)?;
    let (rows, warnings, error) = results(c, d);
    Some(super::gear_key::Lines {
        rows,
        warnings,
        error,
        note: crate::design::explain::method(c.generator()),
    })
}

impl super::CadCraftApp {
    /// OK of a calculator: the calculation kept in the Calculations folder
    /// (one Undo step); nothing is placed. False (the panel stays) when
    /// nothing could be saved.
    pub(super) fn calc_ok(&mut self, d: &PartDialog) -> bool {
        if which_of(d).is_none() {
            return false;
        }
        self.calc_save_from(d, "Kept from the calculator; nothing placed in the model")
    }

    /// The length of a picked edge: a whole circle 2πr, any other edge its
    /// sampled length (mm, part units: an occurrence moves it rigidly).
    fn edge_length(&self, g: &crate::assembly::GeomRef) -> Option<f64> {
        let crate::assembly::GeomRef::Edge { edge, .. } = g else {
            return None;
        };
        let a = self.assembly()?;
        if let Ok(crate::assembly::relation::Geom::Circle { r, .. }) = self.asm_local_in(a, g) {
            return Some(2.0 * std::f64::consts::PI * r);
        }
        let (doc, _) = self.geom_part(g)?;
        self.with_part(doc, |p| {
            let e = crate::part::draft::edge_of(&p.body, edge)?;
            let pts = p
                .body
                .sample_edge(e, &crate::kernel::TessellationOptions::default())
                .ok()?;
            Some(pts.windows(2).map(|w| (w[1] - w[0]).norm()).sum::<f64>())
        })
        .flatten()
        .filter(|l| *l > 0.0)
    }

    /// Once a frame while a calculator is open: a newly picked weld edge
    /// gives the weld's length, a cylinder the shaft's diameter.
    pub(super) fn calc_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let Some(c) = which_of(d) else {
            return;
        };
        let key = format!(
            "{c:?}|{:?}|{:?}|{:?}",
            d.ref_of("edge"),
            d.ref_of("shaft"),
            d.ref_of("feature")
        );
        static PICKS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let Ok(mut last) = PICKS.lock() else {
            return;
        };
        if *last == key {
            return;
        }
        *last = key;
        drop(last);
        let mut set: Vec<(&'static str, f64)> = Vec::new();
        match c {
            Calc::Butt | Calc::FilletPlane | Calc::FilletSpatial => {
                if let Some(l) = d.ref_of("edge").and_then(|g| self.edge_length(g)) {
                    match c {
                        Calc::Butt => {
                            let w = butt_of(d);
                            match w.design {
                                ButtDesign::Plate => set.push(("Plate Width", l)),
                                ButtDesign::Oblique => {
                                    set.push(("Plate Width", l * w.angle.to_radians().sin()))
                                }
                                ButtDesign::Tube => {
                                    set.push(("Tube Diameter", l / std::f64::consts::PI))
                                }
                            }
                        }
                        _ => match fillet_of(d, false).group {
                            Group::Circle => set.push(("Weld Diameter", l / std::f64::consts::PI)),
                            Group::Horizontal => set.push(("Weld Width", l)),
                            _ => set.push(("Weld Height", l)),
                        },
                    }
                }
            }
            Calc::PressFit | Calc::Cone | Calc::Fits | Calc::SplitHub | Calc::SlottedHub => {
                let key = if c == Calc::Fits { "feature" } else { "shaft" };
                if d.ref_of(key).is_some()
                    && let Ok((_, Some(r))) = self.axis_placement(d, key, "", false)
                {
                    let label = match c {
                        Calc::PressFit | Calc::SplitHub | Calc::SlottedHub => "Shaft Diameter",
                        Calc::Cone => "Major Diameter",
                        _ => "Basic Size",
                    };
                    set.push((label, 2.0 * r));
                }
            }
            _ => {}
        }
        if set.is_empty() {
            return;
        }
        if let Some(d) = self.part_planned.as_mut() {
            for (label, v) in set {
                d.set_num(0, label, (v * 1000.0).round() / 1000.0);
            }
        }
    }
}

/// A deviation in mm as signed whole microns, `+0` rather than `-0`.
pub(super) fn signed_microns(mm: f64) -> String {
    let v = (mm * 1000.0).round();
    if v.abs() < 0.5 {
        "+0".into()
    } else {
        format!("{v:+.0}")
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use std::collections::HashMap;

    /// A panel's values: every row at its default unless set.
    pub(crate) struct Panel {
        pub nums: HashMap<String, f64>,
        pub idx: HashMap<String, usize>,
        pub checks: HashMap<String, bool>,
    }

    impl Panel {
        pub fn of(c: Calc) -> Panel {
            let mut p = Panel {
                nums: HashMap::new(),
                idx: HashMap::new(),
                checks: HashMap::new(),
            };
            for page in c.pages() {
                for r in page.1 {
                    match *r {
                        Row::Num(l, v, _) => {
                            p.nums.insert(l.into(), v);
                        }
                        Row::Combo(l, _, i) | Row::Radio(l, _, i) => {
                            p.idx.insert(l.into(), i);
                        }
                        Row::Check(l, on) => {
                            p.checks.insert(l.into(), on);
                        }
                        _ => {}
                    }
                }
            }
            p
        }
    }

    impl Values for Panel {
        fn num(&self, _: usize, label: &str) -> Option<f64> {
            self.nums.get(label).copied()
        }
        fn index(&self, _: usize, label: &str) -> usize {
            self.idx.get(label).copied().unwrap_or(0)
        }
        fn check(&self, _: usize, label: &str) -> bool {
            self.checks.get(label).copied().unwrap_or(false)
        }
    }

    /// Every calculator's defaults give results without an error.
    #[test]
    fn defaults_calculate() {
        for c in Calc::ALL {
            let (rows, warn, err) = results(c, &Panel::of(c));
            assert!(err.is_none(), "{c:?}: {err:?}");
            assert!(!rows.is_empty(), "{c:?}");
            assert!(warn.is_empty(), "{c:?}: {warn:?}");
        }
    }

    /// A failing check warns and still shows its results.
    #[test]
    fn failing_checks_warn() {
        let mut p = Panel::of(Calc::Butt);
        p.nums.insert("Tensile Force (N)".into(), 1.0e6);
        let (rows, warn, err) = results(Calc::Butt, &p);
        assert!(err.is_none() && !rows.is_empty() && !warn.is_empty());
        assert!(rows.iter().any(|r| r.status == Status::Fail));
    }

    /// The choices hide rows that do not apply.
    #[test]
    fn rows_follow_the_design() {
        let mut p = Panel::of(Calc::Butt);
        assert!(hidden(Calc::Butt, &p, 0, "Tube Diameter"));
        assert!(hidden(Calc::Butt, &p, 0, "Conversion Factor Shear"));
        p.idx.insert("Weld Design".into(), 2);
        assert!(!hidden(Calc::Butt, &p, 0, "Tube Diameter"));
        assert!(hidden(Calc::Butt, &p, 0, "Plate Width"));
        let mut c = Panel::of(Calc::Cone);
        assert!(hidden(Calc::Cone, &c, 0, "Half Angle"));
        c.idx.insert("Design".into(), 1);
        assert!(hidden(Calc::Cone, &c, 0, "Taper Ratio 1 :"));
    }

    /// The fits calculator reads H7/g6 by default (ISO 286: clearance 9 … 50 µm at Ø50).
    #[test]
    fn fits_default() {
        let p = Panel::of(Calc::Fits);
        assert_eq!(fit_codes(&p), ("H7", "g6"));
        let f = limits_fits::fit(50.0, "H7", "g6").unwrap();
        assert_eq!(
            (
                (f.min_clearance * 1000.0).round(),
                (f.max_clearance * 1000.0).round()
            ),
            (9.0, 50.0)
        );
    }
}
