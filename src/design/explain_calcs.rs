//! Explanations of the calculators that place nothing (spec
//! 6.2-calculators): welds, the press fit and the cone joint, the power
//! screw, limits and fits. Every input and the main results, the formulas
//! with their sources. Fields all welds share are listed once under
//! [`ANY_WELD`], those of both fillet calculators under [`ANY_FILLET`].

use super::explain::{Entry, Formula};

/// Butt Weld.
pub const BUTT: &str = "design.butt_weld";
/// Fillet Weld (plane).
pub const FILLET_PLANE: &str = "design.fillet_weld_plane";
/// Fillet Weld (spatial).
pub const FILLET_SPATIAL: &str = "design.fillet_weld_spatial";
/// Plug and Groove Weld.
pub const PLUG: &str = "design.plug_weld";
/// Spot Weld.
pub const SPOT: &str = "design.spot_weld";
/// Cylindrical Press Fit.
pub const PRESS: &str = "design.press_fit";
/// Cone Joint.
pub const CONE: &str = "design.cone_joint";
/// Power Screw.
pub const SCREW: &str = "design.power_screw";
/// Limits and Fits.
pub const FITS: &str = "design.limits_fits";
/// The fields every weld calculator shares.
pub const ANY_WELD: &str = "design.weld";
/// The fields both fillet weld calculators share.
pub const ANY_FILLET: &str = "design.fillet_weld";

/// Whether `generator` is one of the calculators explained here.
pub fn is_calc(generator: &str) -> bool {
    matches!(
        generator,
        BUTT | FILLET_PLANE | FILLET_SPATIAL | PLUG | SPOT | PRESS | CONE | SCREW | FITS
    )
}

fn is_weld(generator: &str) -> bool {
    matches!(
        generator,
        BUTT | FILLET_PLANE | FILLET_SPATIAL | PLUG | SPOT
    )
}

/// The entry of `id` in `list` for `generator`: its own, else a shared one.
pub fn find(list: &'static [Entry], generator: &str, id: &str) -> Option<&'static Entry> {
    if !is_calc(generator) {
        return None;
    }
    let of = |g: &str| list.iter().find(|e| e.generator == g && e.id == id);
    of(generator)
        .or_else(|| {
            matches!(generator, FILLET_PLANE | FILLET_SPATIAL)
                .then(|| of(ANY_FILLET))
                .flatten()
        })
        .or_else(|| is_weld(generator).then(|| of(ANY_WELD)).flatten())
}

fn shares(f: &Formula, generator: &str) -> bool {
    f.generator == generator
        || is_weld(generator) && f.generator == ANY_WELD
        || matches!(generator, FILLET_PLANE | FILLET_SPATIAL) && f.generator == ANY_FILLET
}

/// The formula of result `id`.
pub fn formula(generator: &str, id: &str) -> Option<&'static Formula> {
    if !is_calc(generator) {
        return None;
    }
    FORMULAS
        .iter()
        .find(|f| f.id == id && f.generator == generator)
        .or_else(|| FORMULAS.iter().find(|f| f.id == id && shares(f, generator)))
}

/// Every formula of `generator`.
pub fn formulas_of(generator: &str) -> Vec<&'static Formula> {
    if !is_calc(generator) {
        return Vec::new();
    }
    FORMULAS.iter().filter(|f| shares(f, generator)).collect()
}

const KB: &str = "Kimball and Barr, Elements of Machine Design (1909)";
const KB74: &str = "Kimball and Barr, Elements of Machine Design (1909), §74 force fits (after Merriman); Lamé's thick cylinders";
const KB55: &str =
    "Kimball and Barr, Elements of Machine Design (1909), §54–55 and §64–67, eq. 6–13";
const KB_COL: &str =
    "Kimball and Barr, Elements of Machine Design (1909), §18–20: Euler eq. 1, Johnson eq. 3";
const MH: &str = "Machinery's Handbook (1924), Temperatures for Shrinkage Fits";
const MH_CONE: &str = "Machinery's Handbook (1924), cone clutches (engagement without slip)";
const STATICS: &str = "statics of the weld's throat section (derived, design::weld)";
const DE: &str = "distortion-energy combination, NASA RP-1123 (1983)";
const ISO: &str = "ISO 286 limits (the widely published deviations, drawing::fits)";

#[allow(clippy::too_many_arguments)]
const fn e(
    generator: &'static str,
    id: &'static str,
    symbol: &'static str,
    unit: &'static str,
    what: &'static str,
    typical: &'static str,
    low: &'static str,
    high: &'static str,
) -> Entry {
    Entry {
        generator,
        id,
        symbol,
        unit,
        what,
        typical,
        low,
        high,
    }
}

const fn f(
    generator: &'static str,
    id: &'static str,
    formula: &'static str,
    symbols: &'static str,
    source: &'static str,
    limits: &'static str,
) -> Formula {
    Formula {
        generator,
        id,
        formula,
        symbols,
        source,
        limits,
    }
}

/// The inputs.
pub const INPUTS: &[Entry] = &[
    // ---- every weld
    e(
        ANY_WELD,
        "Yield Strength (MPa)",
        "Sy",
        "MPa",
        "The yield strength of the joined material (the weld is taken as strong as the parts).",
        "S235 235, S355 355 MPa.",
        "—",
        "—",
    ),
    e(
        ANY_WELD,
        "Ultimate Tensile Strength (MPa)",
        "Su",
        "MPa",
        "The tensile strength of the material. Shown for reference; the static check uses the yield strength.",
        "S235 360, S355 470 MPa.",
        "Below the yield strength is a typing error.",
        "—",
    ),
    e(
        ANY_WELD,
        "Safety Factor",
        "nS",
        "",
        "How far below the yield strength the weld's stress must stay; the allowable stress is Sy / nS.",
        "1.5 to 2.5 for static loads.",
        "Little margin for poor welds and uncertain loads.",
        "A heavier weld than needed.",
    ),
    e(
        ANY_WELD,
        "Method",
        "",
        "",
        "Standard Calculation Procedure compares the reduced stress √(σ² + 3τ²) with the allowable stress. Method of Comparative Stresses first divides the normal and shear parts by their conversion factors (the weld's own strength in tension and in shear).",
        "Standard for a full-strength weld.",
        "—",
        "—",
    ),
    e(
        ANY_WELD,
        "Conversion Factor Tension",
        "αn",
        "",
        "The weld's strength in tension or compression as a fraction of the material's.",
        "1.0 for a full-penetration weld, 0.8 for a fillet.",
        "A weaker weld assumed.",
        "Above 1 trusts the weld more than the plates.",
    ),
    e(
        ANY_WELD,
        "Conversion Factor Shear",
        "αt",
        "",
        "The weld's strength in shear as a fraction of the material's.",
        "0.65 to 0.8.",
        "A weaker weld assumed.",
        "Above 1 trusts the weld more than the plates.",
    ),
    e(
        ANY_WELD,
        "Calculate Fatigue",
        "",
        "",
        "A fatigue check of the weld under a varying load. Not offered, its S-N curves of welded details come from sold standards.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_WELD,
        "Force (N)",
        "F",
        "N",
        "The force the welds carry.",
        "—",
        "—",
        "—",
    ),
    // ---- butt
    e(
        BUTT,
        "Weld Design",
        "",
        "",
        "Two plates butted with the weld square to their axis, the weld across the plate at an angle, or a tube welded all round.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Weld Thickness",
        "s",
        "mm",
        "The weld's throat, the thinner plate's thickness for a full-penetration weld.",
        "The plate thickness.",
        "Higher stresses.",
        "—",
    ),
    e(
        BUTT,
        "Plate Width",
        "b",
        "mm",
        "The plates' width across their axis. A square weld is as long; an oblique weld is b / sin θ long. A picked edge gives it.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Weld Angle",
        "θ",
        "°",
        "The angle between the weld and the plates' axis (90° = square).",
        "45° to 90°.",
        "A long weld loaded mostly in shear.",
        "—",
    ),
    e(
        BUTT,
        "Tube Diameter",
        "D",
        "mm",
        "The tube's outside diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Tube Wall",
        "t",
        "mm",
        "The tube's wall thickness (the weld's throat).",
        "—",
        "—",
        "At most half the diameter.",
    ),
    e(
        BUTT,
        "Tensile Force (N)",
        "F",
        "N",
        "The force along the plates' or the tube's axis; tension positive, compression negative.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Shear Force (N)",
        "Q",
        "N",
        "The force in the plates' plane across their axis (the tube's across its axis).",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Bending Moment (N·m)",
        "M1",
        "N·m",
        "Plates, the bending moment in their plane (about the plates' normal). Tube, its bending moment.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Bending Moment out of Plane (N·m)",
        "M2",
        "N·m",
        "The bending moment about the weld's line, bending the plates out of their plane.",
        "—",
        "—",
        "—",
    ),
    e(
        BUTT,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque about the tube's axis.",
        "—",
        "—",
        "—",
    ),
    // ---- fillet (both)
    e(
        ANY_FILLET,
        "Weld Group",
        "",
        "",
        "The welds' layout seen square to the joint, one weld, two parallel or horizontal welds, three sides or all round a rectangle, all round a circle.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Weld Throat",
        "a",
        "mm",
        "The fillet's throat, the height of the largest triangle in its section; the leg is a √2.",
        "3 to 0.7 × the thinner plate.",
        "Higher stresses.",
        "Above 0.7 × the plate wastes weld and distorts.",
    ),
    e(
        ANY_FILLET,
        "Weld Width",
        "b",
        "mm",
        "The group's width (horizontal).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Weld Height",
        "h",
        "mm",
        "The group's height (vertical); a single weld's length. A picked edge gives it.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Weld Diameter",
        "D",
        "mm",
        "The diameter of a weld all round a circle.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Force (N)",
        "F",
        "N",
        "The force in the joint's plane, vertical, acting at the arm from the group's centroid.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Force Arm",
        "e",
        "mm",
        "The horizontal distance of the force's line from the group's centroid; the force then twists the group by F e.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Horizontal Force (N)",
        "Fx",
        "N",
        "A force in the joint's plane, horizontal, through the centroid.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Torque (N·m)",
        "T",
        "N·m",
        "A torque in the joint's plane about the centroid.",
        "—",
        "—",
        "—",
    ),
    e(
        FILLET_SPATIAL,
        "Normal Force (N)",
        "N",
        "N",
        "The force square to the joint's plane, tension positive.",
        "—",
        "—",
        "—",
    ),
    e(
        FILLET_SPATIAL,
        "Bending Moment about X (N·m)",
        "Mx",
        "N·m",
        "The bending moment about the horizontal axis through the centroid.",
        "—",
        "—",
        "—",
    ),
    e(
        FILLET_SPATIAL,
        "Bending Moment about Y (N·m)",
        "My",
        "N·m",
        "The bending moment about the vertical axis through the centroid (a single weld has no width to take it).",
        "—",
        "—",
        "—",
    ),
    // ---- plug
    e(
        PLUG,
        "Weld Design",
        "",
        "",
        "Round plug welds through holes in the upper plate, or groove welds through slots.",
        "—",
        "—",
        "—",
    ),
    e(
        PLUG,
        "Number of Welds",
        "n",
        "",
        "How many plugs or slots carry the force.",
        "—",
        "—",
        "—",
    ),
    e(
        PLUG,
        "Weld Diameter",
        "d",
        "mm",
        "The plug's diameter or the slot's width.",
        "1 to 2 × the upper plate's thickness.",
        "—",
        "—",
    ),
    e(
        PLUG,
        "Groove Length",
        "l",
        "mm",
        "The slot's length, its round ends included.",
        "—",
        "—",
        "—",
    ),
    e(
        PLUG,
        "Plate Thickness",
        "s",
        "mm",
        "The thinner plate's thickness (the pressure in the holes).",
        "—",
        "—",
        "—",
    ),
    // ---- spot
    e(
        SPOT,
        "Number of Spots",
        "n",
        "",
        "How many spots carry the force.",
        "—",
        "—",
        "—",
    ),
    e(
        SPOT,
        "Spot Diameter",
        "d",
        "mm",
        "The weld nugget's diameter.",
        "About 5 √s (s the thinnest sheet, mm).",
        "—",
        "—",
    ),
    e(
        SPOT,
        "Number of Shear Planes",
        "i",
        "",
        "The faying surfaces each spot shears across (sheets − 1).",
        "1 for two sheets.",
        "—",
        "—",
    ),
    e(
        SPOT,
        "Sheet Thickness",
        "s",
        "mm",
        "The thinnest sheet's thickness.",
        "—",
        "—",
        "—",
    ),
    // ---- press fit
    e(
        PRESS,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque the joint must carry by friction.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Axial Force (N)",
        "Fa",
        "N",
        "The axial force the joint must carry by friction.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Safety Factor",
        "nS",
        "",
        "Against slip of the joint.",
        "1.5 to 2.",
        "The joint may slip.",
        "A tighter fit and higher stresses.",
    ),
    e(
        PRESS,
        "Shaft Diameter",
        "d",
        "mm",
        "The joint's diameter. A picked cylinder gives it.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Outer Diameter",
        "Dh",
        "mm",
        "The hub's outside diameter.",
        "1.6 to 2.5 × d.",
        "A thin hub yields at its bore.",
        "—",
    ),
    e(
        PRESS,
        "Shaft Bore Diameter",
        "di",
        "mm",
        "The bore of a hollow shaft, 0 for a solid one.",
        "—",
        "—",
        "A thin shaft wall takes little pressure.",
    ),
    e(
        PRESS,
        "Joint Length",
        "l",
        "mm",
        "The length of the pressed joint.",
        "0.8 to 1.5 × d.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Interference From",
        "",
        "",
        "From a hole and a shaft tolerance (ISO 286), or typed as the smallest and largest interference.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hole Tolerance",
        "",
        "",
        "The hub bore's tolerance; the hole-basis system keeps H7.",
        "H7.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Shaft Tolerance",
        "",
        "",
        "The shaft's tolerance (n6 … u6 grow tighter).",
        "p6 light, s6 medium, u6 heavy drive.",
        "The joint may slip.",
        "The hub may yield.",
    ),
    e(
        PRESS,
        "Minimum Interference",
        "δmin",
        "mm",
        "The smallest interference on the diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Maximum Interference",
        "δmax",
        "mm",
        "The largest interference on the diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Friction Factor",
        "μ",
        "",
        "Friction of the assembled joint.",
        "0.1 to 0.15 for steel pressed dry; up to 0.2 shrunk.",
        "A safe guess (μ is the uncertain number of the joint).",
        "Overrates the joint.",
    ),
    e(
        PRESS,
        "Friction Factor (Pressing)",
        "μp",
        "",
        "Friction while the parts are pressed together (oiled).",
        "0.06 to 0.1.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Surface Smoothing",
        "u",
        "mm",
        "Interference lost on the diameter as pressing flattens the roughness peaks.",
        "About 0.8 × (Rz shaft + Rz hub); 0.005 to 0.01 mm for ground parts.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Modulus of Elasticity (MPa)",
        "Eh",
        "MPa",
        "The hub material's modulus.",
        "Steel 210 000, cast iron 100 000 MPa.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Poisson's Ratio",
        "νh",
        "",
        "The hub material's Poisson's ratio.",
        "Steel 0.3, cast iron 0.25.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Yield Strength (MPa)",
        "Sy,h",
        "MPa",
        "The hub's yield strength; it caps the pressure.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Thermal Expansion (1e-6/°C)",
        "αh",
        "1e-6/°C",
        "The hub material's expansion, for heating it before assembly.",
        "Steel 11.5, cast iron 10.5.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Shaft Modulus of Elasticity (MPa)",
        "Es",
        "MPa",
        "The shaft material's modulus.",
        "Steel 210 000 MPa.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Shaft Poisson's Ratio",
        "νs",
        "",
        "The shaft material's Poisson's ratio.",
        "Steel 0.3.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Shaft Yield Strength (MPa)",
        "Sy,s",
        "MPa",
        "The shaft's yield strength; it caps the pressure.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Shaft Thermal Expansion (1e-6/°C)",
        "αs",
        "1e-6/°C",
        "The shaft material's expansion, for cooling it before assembly.",
        "Steel 11.5.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Base Temperature (°C)",
        "t0",
        "°C",
        "The room temperature of the parts.",
        "20 °C.",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Assembly Clearance",
        "c",
        "mm",
        "The clearance wanted on the diameter while the heated hub goes on.",
        "About d / 1000.",
        "The hub may seize half way.",
        "A hotter hub.",
    ),
    // ---- cone
    e(
        CONE,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque the joint must carry.",
        "—",
        "—",
        "—",
    ),
    e(
        CONE,
        "Axial Force (N)",
        "Fa",
        "N",
        "The force pressing the hub onto the cone (a nut or a bolt).",
        "—",
        "Too little carries no torque.",
        "High pressure and hub stress.",
    ),
    e(
        CONE,
        "Safety Factor",
        "nS",
        "",
        "Against slip of the joint.",
        "1.5 to 2.",
        "—",
        "—",
    ),
    e(
        CONE,
        "Design",
        "",
        "",
        "The cone given by its major diameter, length and taper ratio, or by its half angle.",
        "—",
        "—",
        "—",
    ),
    e(
        CONE,
        "Major Diameter",
        "D",
        "mm",
        "The cone's large diameter. A picked cone or rim gives it.",
        "—",
        "—",
        "—",
    ),
    e(
        CONE,
        "Joint Length",
        "l",
        "mm",
        "The length the hub sits on the cone.",
        "—",
        "—",
        "—",
    ),
    e(
        CONE,
        "Taper Ratio 1 :",
        "x",
        "",
        "The taper C = (D − d) / l written 1:x; 1:10 changes the diameter 1 mm in 10 mm.",
        "1:10 hubs, 1:20 for tools.",
        "A steep cone, not self-locking.",
        "A slender cone, high axial travel.",
    ),
    e(
        CONE,
        "Half Angle",
        "α/2",
        "°",
        "Half the cone's angle.",
        "1.4° to 5.7°.",
        "—",
        "Above atan μ the hub comes off by itself.",
    ),
    e(
        CONE,
        "Hub Outer Diameter",
        "Dh",
        "mm",
        "The hub's outside diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        CONE,
        "Friction Factor",
        "μ",
        "",
        "Friction between hub and cone.",
        "0.1 to 0.15 dry steel.",
        "—",
        "—",
    ),
    e(
        CONE,
        "Allowable Pressure (MPa)",
        "pA",
        "MPa",
        "The largest contact pressure the softer part takes.",
        "Steel 80 to 120, cast iron 50 to 80 MPa.",
        "—",
        "—",
    ),
    // ---- power screw
    e(
        SCREW,
        "Type of Strength Calculation",
        "",
        "",
        "Screw Diameter Design proposes the smallest standard thread that holds; Material Design the yield strength needed; Check Calculation checks the screw as given.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Axial Force (N)",
        "F",
        "N",
        "The load along the screw.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Torque (N·m)",
        "T",
        "N·m",
        "A torque applied to the screw; 0 uses the torque to raise the load.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Thread Friction Factor",
        "μ",
        "",
        "Friction in the thread.",
        "Steel on bronze 0.08 to 0.12, steel on steel 0.15 to 0.2.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Type of Transmission",
        "",
        "",
        "Rotation to Shift, a torque drives the nut; Shift to Rotation, a thrust turns the screw (possible only if the thread is not self-locking).",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Thread",
        "",
        "",
        "The profile, ISO trapezoidal 30°, Acme 29° or square.",
        "Trapezoidal.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Thread Diameter",
        "d",
        "mm",
        "The major diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Pitch",
        "P",
        "mm",
        "The distance between threads.",
        "The standard pitch of the diameter.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Number of Starts",
        "n",
        "",
        "Threads wound side by side; the lead is n P.",
        "1 for a self-locking screw.",
        "—",
        "A fast screw that runs back by itself.",
    ),
    e(
        SCREW,
        "Nut Height",
        "H",
        "mm",
        "The nut's engaged length.",
        "1.5 to 2.5 × d.",
        "High thread pressure.",
        "—",
    ),
    e(
        SCREW,
        "Collar Diameter",
        "dc",
        "mm",
        "The mean diameter of a sliding thrust collar, 0 with a rolling bearing or none.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Collar Friction Factor",
        "μc",
        "",
        "Friction of the thrust collar.",
        "0.1 to 0.15.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Screw in Compression",
        "",
        "",
        "The screw is pushed along its length and can buckle.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "End Conditions",
        "m",
        "",
        "How the screw's ends are held, Euler's coefficient m (1/4, 1, 2, 4).",
        "Pinned - Pinned (1) when unsure.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Maximum Length",
        "L",
        "mm",
        "The longest unsupported length of the loaded screw.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Allowable Thread Pressure (MPa)",
        "pA",
        "MPa",
        "The pressure the nut's thread takes without wear.",
        "Steel on bronze 10 to 15, steel on cast iron 5 to 7 MPa.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Modulus of Elasticity (MPa)",
        "E",
        "MPa",
        "The screw material's modulus (buckling).",
        "210 000 MPa.",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Yield Strength (MPa)",
        "Sy",
        "MPa",
        "The screw material's yield strength.",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Safety Factor",
        "nS",
        "",
        "Required against yield and against buckling.",
        "2 to 3, buckling 3 to 5.",
        "—",
        "—",
    ),
    // ---- limits and fits
    e(
        FITS,
        "Basic Size",
        "N",
        "mm",
        "The nominal size of hole and shaft. A picked cylinder gives it.",
        "—",
        "—",
        "Our tables end at 500 mm.",
    ),
    e(
        FITS,
        "Hole Tolerance",
        "",
        "",
        "The hole's tolerance class, letter (position) and grade (width).",
        "H7.",
        "—",
        "—",
    ),
    e(
        FITS,
        "Shaft Tolerance",
        "",
        "",
        "The shaft's tolerance class.",
        "g6 sliding, h6 locating, k6 transition, p6 / s6 press.",
        "—",
        "—",
    ),
    e(
        FITS,
        "System",
        "",
        "",
        "Which preferred fits to list, hole basis (H holes) or shaft basis (h shafts).",
        "Hole basis.",
        "—",
        "—",
    ),
    e(
        FITS,
        "Minimum Clearance",
        "",
        "mm",
        "The smallest clearance the function needs (negative = an interference).",
        "—",
        "—",
        "—",
    ),
    e(
        FITS,
        "Maximum Clearance",
        "",
        "mm",
        "The largest clearance the function allows.",
        "—",
        "—",
        "—",
    ),
];

/// The main results.
pub const RESULTS: &[Entry] = &[
    e(
        ANY_WELD,
        "Reduced Stress",
        "σred",
        "MPa",
        "The normal and shear stresses combined by distortion energy.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_WELD,
        "Allowable Stress",
        "σA",
        "MPa",
        "The yield strength divided by the safety factor.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_WELD,
        "Static Safety",
        "",
        "",
        "The yield strength over the compared stress.",
        "At least the safety factor.",
        "—",
        "—",
    ),
    e(
        ANY_FILLET,
        "Smallest Weld Throat",
        "amin",
        "mm",
        "The throat that just meets the allowable stress.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Smallest Interference Needed",
        "δmin",
        "mm",
        "The interference that carries the load with the safety, the smoothing included.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Largest Interference Allowed",
        "δmax",
        "mm",
        "The interference at which a part starts to yield.",
        "—",
        "—",
        "—",
    ),
    e(
        PRESS,
        "Hub Heating Temperature",
        "t",
        "°C",
        "The hub's temperature to slide on over the largest interference with the clearance.",
        "Below 300 °C for tempered steel.",
        "—",
        "—",
    ),
    e(
        CONE,
        "Self-Locking",
        "",
        "",
        "Whether the hub stays on once the axial force is gone (tan(α/2) < μ).",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Self-Locking",
        "",
        "",
        "Whether the load cannot run the screw back (λ ≤ φ').",
        "—",
        "—",
        "—",
    ),
    e(
        SCREW,
        "Efficiency",
        "η",
        "%",
        "The work out over the work in.",
        "Trapezoidal single start 25 to 45 %.",
        "—",
        "—",
    ),
    e(
        FITS,
        "Kind of Fit",
        "",
        "",
        "Clearance, transition or interference.",
        "—",
        "—",
        "—",
    ),
];

/// The formulas.
pub const FORMULAS: &[Formula] = &[
    f(
        ANY_WELD,
        "Reduced Stress",
        "σred = √(σ² + 3τ²)",
        "σ normal, τ shear stress in the throat",
        DE,
        "Static loads; the weld as strong as the material.",
    ),
    f(
        ANY_WELD,
        "Comparative Stress",
        "σc = √((σ/αn)² + 3(τ/αt)²)",
        "αn, αt conversion factors",
        DE,
        "—",
    ),
    f(ANY_WELD, "Allowable Stress", "σA = Sy / nS", "", DE, "—"),
    f(
        BUTT,
        "Normal Stress",
        "σ = Fn/(s l) + 6 M1/(s l²) + 6 M2/(l s²), Fn = F sin θ + Q cos θ, l = b / sin θ",
        "s throat, l length",
        STATICS,
        "The weld's section as a rectangle s × l.",
    ),
    f(
        BUTT,
        "Shear Stress",
        "τ = |F cos θ − Q sin θ| / (s l); tube τ = T/(2Z) + 2Q/A",
        "Z section modulus of the tube",
        STATICS,
        "Thin tube: transverse shear peaks at twice its mean.",
    ),
    f(
        ANY_FILLET,
        "Shear Stress",
        "τx = Fx/A − (F e + T) y/J, τy = F/A + (F e + T) x/J",
        "A = a Σl, J = a (Ix + Iy) of the lines about the centroid",
        STATICS,
        "The throat turned into the joint's plane (the usual line method); largest at a weld's end or on the circle.",
    ),
    f(
        FILLET_SPATIAL,
        "Normal Stress",
        "σ = N/A + Mx y/(a Ix) − My x/(a Iy)",
        "Ix, Iy of the lines",
        STATICS,
        "—",
    ),
    f(
        ANY_FILLET,
        "Smallest Weld Throat",
        "amin = a σc / σA",
        "",
        STATICS,
        "All stresses scale with 1/a.",
    ),
    f(
        PLUG,
        "Shear Stress",
        "τ = F / (n A), A = π d²/4 (slot (l − d) d + π d²/4)",
        "",
        STATICS,
        "Even shares among the welds.",
    ),
    f(
        PLUG,
        "Pressure on the Plate",
        "p = F / (n d s)",
        "",
        STATICS,
        "—",
    ),
    f(
        SPOT,
        "Shear Stress",
        "τ = 4F / (n i π d²)",
        "i shear planes",
        STATICS,
        "Even shares among the spots; no peel.",
    ),
    f(
        PRESS,
        "Minimum Pressure Needed",
        "pmin = nS √((2T/d)² + Fa²) / (μ π d l)",
        "",
        KB,
        "Friction carries torque and axial force together.",
    ),
    f(
        PRESS,
        "Pressure",
        "p = (δ − u) / K, K = d [(1/Eh)((Dh² + d²)/(Dh² − d²) + νh) + (1/Es)((d² + di²)/(d² − di²) − νs)]",
        "δ interference, u smoothing",
        KB74,
        "Elastic, plane stress, equal lengths of hub and shaft, no centrifugal force.",
    ),
    f(
        PRESS,
        "Maximum Allowed Pressure",
        "pmax = min(Sy,h / kh, Sy,s / ks), kh = √(c² + c + 1), c = (Dh² + d²)/(Dh² − d²)",
        "ks = 1 solid, 2d²/(d² − di²) hollow",
        DE,
        "Yield at the hub's bore by distortion energy.",
    ),
    f(PRESS, "Torque Capacity", "T = μ p π d² l / 2", "", KB, "—"),
    f(
        PRESS,
        "Hub Heating Temperature",
        "t = t0 + (δmax + c) / (αh d)",
        "c assembly clearance",
        MH,
        "—",
    ),
    f(
        CONE,
        "Torque Capacity",
        "T = μ Fa dm / (2 (sin(α/2) + μ cos(α/2)))",
        "dm mean diameter",
        MH_CONE,
        "Uniform pressure; the hub pressed on by Fa.",
    ),
    f(
        CONE,
        "Contact Pressure",
        "p = Fa cos(α/2) / (π dm l (sin(α/2) + μ cos(α/2)))",
        "",
        MH_CONE,
        "—",
    ),
    f(
        SCREW,
        "Torque to Raise",
        "Tr = F d2/2 · (Ph + π μ' d2)/(π d2 − μ' Ph) + μc F dc/2, μ' = μ / cos β",
        "Ph lead, β half the thread angle",
        KB55,
        "—",
    ),
    f(
        SCREW,
        "Torque to Lower",
        "Tl = F d2/2 · (π μ' d2 − Ph)/(π d2 + μ' Ph) + μc F dc/2",
        "",
        KB55,
        "Negative, the load runs down by itself.",
    ),
    f(SCREW, "Efficiency", "η = F Ph / (2π Tr)", "", KB55, "—"),
    f(
        SCREW,
        "Thread Pressure",
        "p = F P / (π d2 H1 H)",
        "H1 engaged depth",
        KB55,
        "Even sharing of the turns.",
    ),
    f(
        SCREW,
        "Reduced Stress",
        "σred = √(σ² + 3τ²), σ = 4F/(π d3²), τ = 16 T/(π d3³)",
        "d3 minor diameter",
        DE,
        "—",
    ),
    f(
        SCREW,
        "Critical Force",
        "Fcr = m π² E A / λ² (Euler); Sy A (1 − Sy λ²/(4 m π² E)) (Johnson)",
        "λ = L / (d3/4)",
        KB_COL,
        "Johnson's parabola short of Euler's range.",
    ),
    f(
        FITS,
        "Largest Clearance",
        "ES − ei",
        "ES, EI hole; es, ei shaft deviations",
        ISO,
        "—",
    ),
    f(FITS, "Smallest Clearance", "EI − es", "", ISO, "—"),
];

/// The method in one line.
pub fn method(generator: &str) -> &'static str {
    match generator {
        BUTT | FILLET_PLANE | FILLET_SPATIAL | PLUG | SPOT => {
            "Static strength of the weld's throat by statics; normal and shear stresses combined by distortion energy against Sy / nS. Fatigue is not checked."
        }
        PRESS => {
            "Lamé's thick cylinders (Kimball and Barr §74): pressure from the interference, torque and axial force by friction, yield by distortion energy, heating by Machinery's Handbook (1924)."
        }
        CONE => {
            "The hub as a wedge on the cone; the axial force's normal and friction parts (Machinery's Handbook 1924, cone clutches)."
        }
        SCREW => {
            "Kimball and Barr (1909): the thread as an inclined plane with friction, the core in compression and torsion, the nut's thread pressure, Euler or Johnson buckling."
        }
        FITS => "ISO 286 deviations and the fit's clearance or interference.",
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique() {
        for list in [INPUTS, RESULTS] {
            for (i, e) in list.iter().enumerate() {
                assert!(
                    !list[..i]
                        .iter()
                        .any(|o| o.generator == e.generator && o.id == e.id),
                    "{} {} twice",
                    e.generator,
                    e.id
                );
            }
        }
        for g in [BUTT, FILLET_PLANE, PLUG, SPOT, PRESS, CONE, SCREW, FITS] {
            assert!(!method(g).is_empty());
            assert!(!formulas_of(g).is_empty(), "{g}");
        }
        assert!(find(INPUTS, FILLET_SPATIAL, "Weld Throat").is_some());
        assert!(find(INPUTS, SPOT, "Safety Factor").is_some());
        assert!(find(INPUTS, PRESS, "Method").is_none());
    }
}
