//! Explanations of the mechanical calculators of spec
//! 6.2-mechanical-calculators and of Tolerance Analysis (spec
//! 3.5a-tolerance-analysis): the Tolerance Calculator, the separated and the
//! slotted hub, the drum, disc, cone and band brakes and the Bearing
//! Calculator. Fields several calculators share are listed once: the brakes'
//! under [`ANY_BRAKE`], the hubs' under [`ANY_HUB`], the dimension chains'
//! under [`ANY_CHAIN`]; the Bearing Calculator reads the Bearing generator's
//! own entries where it has none.

use super::explain::{Entry, Formula};

/// Tolerance Calculator.
pub const TOLERANCE: &str = "design.tolerance";
/// Tolerance Analysis (Inspect tab of an assembly).
pub const STACK: &str = "inspect.tolerance_analysis";
/// Separated Hub Calculator.
pub const SPLIT_HUB: &str = "design.separated_hub";
/// Slotted Hub Calculator.
pub const SLOTTED_HUB: &str = "design.slotted_hub";
/// Drum Brake Calculator.
pub const DRUM: &str = "design.drum_brake";
/// Disc Brake Calculator.
pub const DISC: &str = "design.disc_brake";
/// Cone Brake Calculator.
pub const CONE_BRAKE: &str = "design.cone_brake";
/// Band Brake Calculator.
pub const BAND: &str = "design.band_brake";
/// Bearing Calculator.
pub const BEARING_CALC: &str = "design.bearing_calc";
/// Fields every brake shares.
pub const ANY_BRAKE: &str = "design.brake";
/// Fields both hubs share.
pub const ANY_HUB: &str = "design.clamp_hub";
/// Fields both dimension chains share.
pub const ANY_CHAIN: &str = "design.chain";

/// Every calculator explained here.
pub const ALL: [&str; 9] = [
    TOLERANCE,
    STACK,
    SPLIT_HUB,
    SLOTTED_HUB,
    DRUM,
    DISC,
    CONE_BRAKE,
    BAND,
    BEARING_CALC,
];

/// Whether `generator` is one of the calculators explained here.
pub fn is_mech(generator: &str) -> bool {
    ALL.contains(&generator)
}

fn group(g: &str) -> Option<&'static str> {
    match g {
        DRUM | DISC | CONE_BRAKE | BAND => Some(ANY_BRAKE),
        SPLIT_HUB | SLOTTED_HUB => Some(ANY_HUB),
        TOLERANCE | STACK => Some(ANY_CHAIN),
        _ => None,
    }
}

/// The entry of `id` in `list` for `generator`: its own, else its group's.
fn find(list: &'static [Entry], generator: &str, id: &str) -> Option<&'static Entry> {
    if !is_mech(generator) {
        return None;
    }
    let of = |g: &str| list.iter().find(|e| e.generator == g && e.id == id);
    of(generator).or_else(|| group(generator).and_then(of))
}

/// The entry of input `id`; the Bearing Calculator also takes the Bearing
/// generator's.
pub fn input(generator: &str, id: &str) -> Option<&'static Entry> {
    find(INPUTS, generator, id).or_else(|| {
        (generator == BEARING_CALC)
            .then(|| super::explain::input(super::explain::BEARING, id))
            .flatten()
    })
}

/// The entry of result `id` (the Bearing Calculator's as [`input`]).
pub fn result(generator: &str, id: &str) -> Option<&'static Entry> {
    find(RESULTS, generator, id).or_else(|| {
        (generator == BEARING_CALC)
            .then(|| super::explain::result(super::explain::BEARING, id))
            .flatten()
    })
}

fn shares(f: &Formula, generator: &str) -> bool {
    f.generator == generator || group(generator) == Some(f.generator)
}

/// The formula of result `id`.
pub fn formula(generator: &str, id: &str) -> Option<&'static Formula> {
    if !is_mech(generator) {
        return None;
    }
    FORMULAS
        .iter()
        .find(|f| f.id == id && f.generator == generator)
        .or_else(|| FORMULAS.iter().find(|f| f.id == id && shares(f, generator)))
}

/// Every formula of `generator`.
pub fn formulas_of(generator: &str) -> Vec<&'static Formula> {
    if !is_mech(generator) {
        return Vec::new();
    }
    FORMULAS.iter().filter(|f| shares(f, generator)).collect()
}

/// The calculator's title (the Handbook's headings).
pub fn title(generator: &str) -> &'static str {
    match generator {
        TOLERANCE => "Tolerance Calculator",
        STACK => "Tolerance Analysis",
        SPLIT_HUB => "Separated Hub Calculator",
        SLOTTED_HUB => "Slotted Hub Calculator",
        DRUM => "Drum Brake Calculator",
        DISC => "Disc Brake Calculator",
        CONE_BRAKE => "Cone Brake Calculator",
        BAND => "Band Brake Calculator",
        BEARING_CALC => "Bearing Calculator",
        _ => "",
    }
}

/// The method in one line.
pub fn method(generator: &str) -> &'static str {
    match generator {
        TOLERANCE | STACK => {
            "A closed linear chain: worst case adds the limits (the tolerances add); statistical adds the squares of half-zones, each zone ±3σ of independent normal variation (NIST/SEMATECH e-Handbook §2.5.5)."
        }
        SPLIT_HUB | SLOTTED_HUB => {
            "Statics, derived (no free source gives the clamped hub): the bolts' force draws the hub on the shaft, the pressure is taken uniform over the bore, friction over the whole bore carries torque and axial force."
        }
        DRUM => {
            "Short shoes on pivoted levers (Kimball and Barr 1909 §161): the friction's moment about the pivot helps one shoe and hinders the other; constant braking torque."
        }
        DISC => {
            "Kimball and Barr 1909 §166 and Machinery's Handbook 1924 pp. 569–570: every friction surface carries f·F at the uniform-pressure friction radius; constant braking torque."
        }
        CONE_BRAKE => {
            "Kimball and Barr 1909 §164: the axial force's normal and friction parts on the cone (a wedge); constant braking torque."
        }
        BAND => {
            "Kimball and Barr 1909 §162 and Machinery's Handbook 1924 pp. 564–566: the band's tensions T1/T2 = e^(fθ), the lever's force by the arrangement; centrifugal force left out."
        }
        BEARING_CALC => {
            "The basic rating life of NASA RP-1105 §12 (Lundberg–Palmgren), the life at another reliability by the Weibull slope; the static safety C0/P0 with factors from the bearing's catalogue."
        }
        _ => "",
    }
}

const KB161: &str =
    "Kimball and Barr, Elements of Machine Design (1909), §161 block brakes, eq. 1–2";
const KB162: &str = "Kimball and Barr, Elements of Machine Design (1909), §162 strap brakes; Machinery's Handbook (1924) pp. 564–566";
const KB164: &str =
    "Kimball and Barr, Elements of Machine Design (1909), §164 conical clutches, eq. 6";
const KB166: &str = "Kimball and Barr, Elements of Machine Design (1909), §166 disc clutches, eq. 7; Machinery's Handbook (1924) pp. 569–570";
const MH_HEAT: &str =
    "Machinery's Handbook (1924) p. 570, Heat Radiation in Brakes; energy of a rotating mass";
const MH_FRICTION: &str =
    "Kimball and Barr (1909) p. 363 after C. W. Hunt; Machinery's Handbook (1924) p. 566";
const STATICS: &str = "statics of the clamped hub (derived, design::clamp_hub)";
const ARITH: &str = "arithmetic of limits of a closed linear chain";
const RSS: &str =
    "NIST/SEMATECH e-Handbook of Statistical Methods, §2.5.5 propagation of error (public domain)";
const IT: &str =
    "the ISO tolerance unit i = 0.45∛D + 0.001D and IT grades (widely published, drawing::fits)";
const RP1105: &str = "Hamrock and Anderson, Rolling-Element Bearings, NASA RP-1105 (1983), §12";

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
    // ---- dimension chains
    e(
        TOLERANCE,
        "Type of Calculation",
        "",
        "",
        "Check Calculation finds the closing dimension from the members. Design Calculation starts from the closing dimension the product needs and finds the members' limits: the resultant member's, or every member's share.",
        "Check first; design when the closing limits are fixed and the members are still open.",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Method",
        "",
        "",
        "Worst Case: every member at its worst limit at once; the closing tolerance is the sum of the tolerances, all parts always fit. Statistical (RSS): the members vary independently about the middle of their zones; the closing zone is the root of the sum of squares, far narrower for long chains, and a very few assemblies fall outside.",
        "Worst case for few members or where every assembly must fit; statistical for many members in series production.",
        "—",
        "—",
    ),
    e(
        TOLERANCE,
        "Tolerance Sharing",
        "",
        "",
        "How a design calculation without a resultant member shares the closing tolerance: equal tolerances to all, or equal precision — each member the same multiple of its tolerance unit, so larger sizes get more.",
        "Equal precision when the sizes differ much.",
        "—",
        "—",
    ),
    e(
        TOLERANCE,
        "Closing Nominal",
        "Nc",
        "mm",
        "The nominal size the chain must close to (a gap, a protrusion, a free play). Design only.",
        "Usually a small gap or play.",
        "A negative closing value is an interference.",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Closing Upper Deviation",
        "ESc",
        "mm",
        "How far the closing dimension may exceed its nominal. In Tolerance Analysis the required largest gap's deviation.",
        "From the function: a seal's play, a bearing's end float.",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Closing Lower Deviation",
        "EIc",
        "mm",
        "How far the closing dimension may fall below its nominal (negative below).",
        "0 when the gap may not close.",
        "—",
        "—",
    ),
    e(
        STACK,
        "Default Upper Deviation",
        "es",
        "mm",
        "The upper deviation a newly picked member gets until you type its own.",
        "±0.1 mm for machined faces, ±0.2 to ±0.5 for cast or welded ones.",
        "—",
        "—",
    ),
    e(
        STACK,
        "Default Lower Deviation",
        "ei",
        "mm",
        "The lower deviation a newly picked member gets until you type its own.",
        "The negative of the upper for symmetric tolerances.",
        "—",
        "—",
    ),
    e(
        STACK,
        "Closing Nominal",
        "Nc",
        "mm",
        "The gap the stack should give; its deviations make the required limits the results are checked against. The measured nominal is shown in the results.",
        "The designed gap.",
        "—",
        "—",
    ),
    e(
        STACK,
        "Tolerances from Part Dimensions",
        "",
        "",
        "Would read each member's tolerance from the dimension of its part that controls it.",
        "Off: the tolerances are typed per member.",
        "—",
        "—",
    ),
    // ---- clamped hubs
    e(
        ANY_HUB,
        "Type of Strength Calculation",
        "",
        "",
        "Hub Length Design finds the shortest hub the allowable pressure takes; Shaft Diameter Design the smallest shaft the friction carries at the safety (and its hub length); Check Calculation checks the joint as typed.",
        "Check once the sizes are known.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque the joint passes from the hub to the shaft by friction.",
        "The largest working torque, shocks included.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Axial Force (N)",
        "Fa",
        "N",
        "A force along the shaft the friction holds as well; it shares the same friction with the torque.",
        "0 for a pure drive.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Safety Factor",
        "nS",
        "",
        "How much more the friction must carry than the load.",
        "1.3 to 2 against slipping.",
        "Slips under shocks.",
        "Larger bolts or more of them.",
    ),
    e(
        ANY_HUB,
        "Shaft Diameter",
        "d",
        "mm",
        "The bore and the shaft's diameter. A picked cylinder fills it.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Hub Length",
        "L",
        "mm",
        "The length of the bore that grips the shaft.",
        "0.8 to 1.5 d.",
        "Higher pressure in the bore.",
        "—",
    ),
    e(
        ANY_HUB,
        "Hub Outer Diameter",
        "Dh",
        "mm",
        "The hub's outside. A slotted hub hinges at it opposite the slot.",
        "1.8 to 2.5 d.",
        "A thin hub bends instead of gripping.",
        "—",
    ),
    e(
        SLOTTED_HUB,
        "Bolt Distance from Axis",
        "c",
        "mm",
        "How far the clamping bolts sit from the shaft's axis across the slot; with the hinge on the far side it is the lever that multiplies their force.",
        "Just outside the bore: d/2 + the bolt's radius + some wall.",
        "Inside the bore is impossible.",
        "More lever but a longer, softer arm.",
    ),
    e(
        ANY_HUB,
        "Friction Factor",
        "μ",
        "",
        "The friction between the bore and the shaft.",
        "0.1 to 0.15 for dry machined steel; 0.07 oiled.",
        "—",
        "Do not count on it: a little oil lowers it.",
    ),
    e(
        ANY_HUB,
        "Allowable Pressure (MPa)",
        "pA",
        "MPa",
        "The pressure the weaker of hub and shaft takes in the bore.",
        "Cast iron 50 to 70, steel 80 to 120 MPa.",
        "—",
        "Brinelling and a hub that cracks.",
    ),
    e(
        ANY_HUB,
        "Number of Joint Bolts",
        "z",
        "",
        "How many bolts draw the hub together (separated: on both sides together).",
        "2 to 6.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Bolt Diameter",
        "db",
        "mm",
        "The bolts' nominal thread diameter.",
        "M6 to M20.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Pitch",
        "P",
        "mm",
        "The bolts' thread pitch; with the diameter it gives the core section A3.",
        "Coarse: M10 1.5, M12 1.75, M16 2.",
        "—",
        "Too coarse for the diameter is refused.",
    ),
    e(
        ANY_HUB,
        "Bolt Yield Strength (MPa)",
        "Sy,b",
        "MPa",
        "The bolts' yield strength.",
        "Property class 8.8: 640, 10.9: 940 MPa.",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Bolt Preload (% of Yield)",
        "k",
        "%",
        "The stress the tightening leaves in a bolt's core as a share of its yield.",
        "50 to 70 % with a torque wrench.",
        "The hub may slip.",
        "Above 80 % the tightening torsion yields the bolt.",
    ),
    // ---- brakes
    e(
        ANY_BRAKE,
        "Calculate",
        "",
        "",
        "Which of the four force values the brake finds from the other three: the operating force, the friction factor, the braking torque or the diameter.",
        "Brake Torque when the brake is drawn; Force when the torque is required.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Friction Factor",
        "f",
        "",
        "The friction between the lining and the drum, disc or band.",
        "Iron on iron 0.25–0.3, leather 0.3, cork 0.35, wood 0.2–0.6 (Hunt; Machinery's Handbook 1924).",
        "Weak braking; oil lowers it.",
        "A grabbing brake; a self-locking lever.",
    ),
    e(
        ANY_BRAKE,
        "Brake Torque (N·m)",
        "T",
        "N·m",
        "The torque the brake holds or stops with (constant while braking).",
        "The load's torque times a safety, or what the stop time needs.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Input Force (N)",
        "F",
        "N",
        "The force that applies the brake: at the lever's end (drum, band), on each pad (disc), along the axis (cone).",
        "A hand lever 150–250 N, a foot pedal up to 500 N; springs and cylinders more.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Outside Diameter",
        "D",
        "mm",
        "The drum's, disc's, cone's large or band's drum diameter.",
        "—",
        "—",
        "A higher rim speed heats the lining more.",
    ),
    e(
        DISC,
        "Inside Diameter",
        "d",
        "mm",
        "The inner edge of the lining on the disc.",
        "0.5 to 0.7 D.",
        "—",
        "Above D is refused.",
    ),
    e(
        ANY_BRAKE,
        "Number of Brakes",
        "z",
        "",
        "Brakes acting together on the one shaft (shoe pairs, calipers, cones, bands).",
        "1 or 2.",
        "—",
        "—",
    ),
    e(
        DRUM,
        "Two Shoes",
        "",
        "",
        "Two shoes on opposite sides of the drum (their pressures balance on the bearing) or one shoe.",
        "Two.",
        "One shoe loads the drum's bearing with the full pressure.",
        "—",
    ),
    e(
        DRUM,
        "Lever Length",
        "L",
        "mm",
        "The arm of the input force about the shoe lever's pivot.",
        "2 to 4 times the shoe's arm.",
        "—",
        "—",
    ),
    e(
        DRUM,
        "Shoe Arm",
        "b",
        "mm",
        "The arm of the shoe's pressure on the drum about the lever's pivot.",
        "—",
        "Below f × friction arm the first shoe locks itself.",
        "—",
    ),
    e(
        DRUM,
        "Friction Arm",
        "c",
        "mm",
        "How far the friction force's line passes from the lever's pivot (0 when it runs through it: both shoes alike).",
        "Small; 0 is the safe choice.",
        "—",
        "The first shoe self-energises and may lock.",
    ),
    e(
        DISC,
        "Friction Surfaces",
        "n",
        "",
        "Friction surfaces each pressed by the force: a caliper on both sides of a disc has two.",
        "2 for a caliper; more for multi-disc brakes.",
        "—",
        "—",
    ),
    e(
        CONE_BRAKE,
        "Cone Half Angle",
        "α",
        "°",
        "Half the cone's angle at its apex.",
        "10° to 15°; not below 10° unless the cone is pushed apart positively (Kimball and Barr).",
        "Sticks.",
        "Needs more axial force.",
    ),
    e(
        BAND,
        "Band Arrangement",
        "",
        "",
        "How the band's ends sit on the lever: slack end on the lever (the tight end anchored), tight end on the lever, both on opposite sides of the pivot (differential: helps itself, may grab), both on one side (summing: the same force either way).",
        "Slack end on the lever for one direction of rotation; summing when the drum turns both ways.",
        "—",
        "—",
    ),
    e(
        BAND,
        "Lever Length a",
        "a",
        "mm",
        "The input force's arm about the lever's pivot.",
        "—",
        "—",
        "—",
    ),
    e(
        BAND,
        "Arm b1",
        "b1",
        "mm",
        "The first band end's arm about the lever's pivot (the only arm of a simple brake).",
        "—",
        "—",
        "—",
    ),
    e(
        BAND,
        "Arm b2",
        "b2",
        "mm",
        "The second band end's arm (differential and summing brakes).",
        "A differential brake needs b2 > b1·e^(fθ), or it grabs.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Width",
        "b",
        "mm",
        "The lining's width across its rubbing direction (the band's width).",
        "—",
        "Higher pressure and heat.",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Length by Angle",
        "θ",
        "°",
        "The lining's length as the angle it covers about the axis (a shoe, a pad).",
        "Shoes 70° to 120°.",
        "—",
        "—",
    ),
    e(
        BAND,
        "Wrap Angle",
        "θ",
        "°",
        "The angle the band wraps round the drum.",
        "180° to 270°.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Allowable Pressure (MPa)",
        "pA",
        "MPa",
        "The pressure the lining may take.",
        "Wood 0.15–0.6, woven linings 0.5–1, sintered 2–3 MPa (makers' values).",
        "—",
        "Wear.",
    ),
    e(
        ANY_BRAKE,
        "Allowable p·v (MPa·m/s)",
        "(pv)A",
        "MPa·m/s",
        "The pressure times rim speed the lining takes: a measure of the heat it can carry away.",
        "1 to 2 for intermittent braking.",
        "—",
        "Overheating, fading.",
    ),
    e(
        ANY_BRAKE,
        "Energy Calculation",
        "",
        "",
        "Brake Time from Torque: how long the brake takes to slow the mass. Brake Torque from Time: the torque a required stop time needs.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Moment of Inertia (kg·m²)",
        "J",
        "kg·m²",
        "The rotating mass the brake stops, reduced to the brake's shaft.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Start Speed (rpm)",
        "n1",
        "rpm",
        "The speed when braking begins.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "End Speed (rpm)",
        "n2",
        "rpm",
        "The speed when braking ends (0: a stop).",
        "0.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Brake Time (s)",
        "t",
        "s",
        "The time braking may take (Brake Torque from Time).",
        "—",
        "—",
        "—",
    ),
    // ---- bearing calculator
    e(
        BEARING_CALC,
        "Type of Calculation",
        "",
        "",
        "Check Calculation checks the bearing's lives and static safety. Required Capacity gives the dynamic rating C the required life needs.",
        "—",
        "—",
        "—",
    ),
    e(
        BEARING_CALC,
        "Basic Static Load Rating C0 (N)",
        "C0",
        "N",
        "The static load the bearing takes with a permanent dent just acceptable (from its catalogue).",
        "—",
        "—",
        "—",
    ),
    e(
        BEARING_CALC,
        "Static Radial Factor X0",
        "X0",
        "",
        "The radial factor of the static equivalent load (from the bearing's catalogue).",
        "1 with no axial load.",
        "—",
        "—",
    ),
    e(
        BEARING_CALC,
        "Static Axial Factor Y0",
        "Y0",
        "",
        "The axial factor of the static equivalent load (from the bearing's catalogue).",
        "0 with no axial load.",
        "—",
        "—",
    ),
    e(
        BEARING_CALC,
        "Required Static Safety",
        "s0",
        "",
        "How far C0 must exceed the static equivalent load.",
        "1 for quiet running, 1.5 to 2 with shocks.",
        "—",
        "—",
    ),
];

/// The results.
pub const RESULTS: &[Entry] = &[
    e(
        ANY_CHAIN,
        "Closing Dimension",
        "Nc",
        "mm",
        "The nominal closing size: increasing members less decreasing ones.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Worst Case Limits",
        "",
        "mm",
        "The largest and smallest closing size with every member at its worst limit.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Worst Case Tolerance",
        "Tc",
        "mm",
        "The sum of the members' tolerances.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Statistical Limits",
        "",
        "mm",
        "The closing size's mean ± half the statistical zone (±3σ).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Statistical Tolerance",
        "Tc,s",
        "mm",
        "The root of the sum of the squared tolerances.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_CHAIN,
        "Contributions",
        "",
        "%",
        "Each member's share of the closing tolerance: its tolerance over the sum (worst case) and its square over the sum of squares (statistical). Tighten the largest first.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Clamping Force",
        "W",
        "N",
        "The force the bolts press the hub onto the shaft with.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Torque Capacity",
        "Tf",
        "N·m",
        "The torque friction carries before the hub slips.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_HUB,
        "Bore Pressure",
        "p",
        "MPa",
        "The pressure between bore and shaft.",
        "Below the allowable pressure.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Brake Torque",
        "T",
        "N·m",
        "The braking torque at the force, friction and diameter.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Lining Pressure",
        "p",
        "MPa",
        "The largest pressure on the lining.",
        "Below the allowable pressure.",
        "—",
        "—",
    ),
    e(
        ANY_BRAKE,
        "Brake Time",
        "t",
        "s",
        "The time the torque takes to slow the mass from the start to the end speed.",
        "—",
        "—",
        "—",
    ),
    e(
        BEARING_CALC,
        "Static Safety",
        "s0",
        "",
        "C0 over the static equivalent load.",
        "At least the required static safety.",
        "—",
        "—",
    ),
];

/// The formulas.
pub const FORMULAS: &[Formula] = &[
    f(
        ANY_CHAIN,
        "Closing Dimension",
        "Nc = Σ Ni (increasing) − Σ Nj (decreasing)",
        "N nominal sizes",
        ARITH,
        "A closed, linear chain along one direction.",
    ),
    f(
        ANY_CHAIN,
        "Worst Case Limits",
        "Max = Σ Max,i − Σ Min,j; Min = Σ Min,i − Σ Max,j",
        "i increasing, j decreasing members",
        ARITH,
        "—",
    ),
    f(
        ANY_CHAIN,
        "Worst Case Tolerance",
        "Tc = Σ T",
        "T = upper − lower deviation",
        ARITH,
        "—",
    ),
    f(
        ANY_CHAIN,
        "Statistical Tolerance",
        "Tc,s = √Σ T²",
        "each zone ±3σ about its middle",
        RSS,
        "Independent members, normal distributions centred in their zones.",
    ),
    f(
        ANY_CHAIN,
        "Statistical Limits",
        "mean ± Tc,s / 2, mean = Σ ±(N + (ES + EI)/2)",
        "",
        RSS,
        "—",
    ),
    f(
        TOLERANCE,
        "Resultant Tolerance",
        "Tr = Tc − Σ T (worst case), Tr = √(Tc² − Σ T²) (statistical)",
        "Tc the closing tolerance required",
        ARITH,
        "No solution when the others already use Tc.",
    ),
    f(
        TOLERANCE,
        "Shared Tolerance",
        "Ti = Tc · ii / Σ i (worst case), Tc · ii / √Σ i² (statistical); i = 0.45∛D + 0.001D µm",
        "ii the member's tolerance unit (equal tolerances: ii = 1)",
        IT,
        "—",
    ),
    f(
        ANY_HUB,
        "Clamping Force",
        "W = z Fb (separated), W = z Fb (c + Dh/2)/(Dh/2) (slotted); Fb = k Sy,b A3, A3 = π/4 (db − 1.2269 P)²",
        "z bolts, k preload share",
        STATICS,
        "The force bending a slotted hub closed is left out.",
    ),
    f(
        ANY_HUB,
        "Torque Capacity",
        "Tf = μ π W d / 2",
        "uniform pressure over the bore",
        STATICS,
        "A rigid hub with a close fit; friction over the whole bore.",
    ),
    f(ANY_HUB, "Bore Pressure", "p = W / (d L)", "", STATICS, "—"),
    f(
        ANY_HUB,
        "Slip Safety",
        "s = μ π W / √((2T/d)² + Fa²)",
        "",
        STATICS,
        "—",
    ),
    f(
        DRUM,
        "Brake Torque",
        "T = z f (N1 + N2) D / 2, N1,2 = F L / (b ∓ f c)",
        "L lever, b shoe arm, c friction arm",
        KB161,
        "Short shoes (the pressure as one force); constant torque.",
    ),
    f(
        DISC,
        "Brake Torque",
        "T = z f n F rf, rf = 2/3 (R³ − r³)/(R² − r²)",
        "n friction surfaces, R and r the lining's radii",
        KB166,
        "Uniform pressure (a new lining); worn linings come nearer the mean radius.",
    ),
    f(
        CONE_BRAKE,
        "Brake Torque",
        "T = z f F / (sin α + f cos α) · Dm / 2, Dm = D − b sin α",
        "α half angle, b width along the cone",
        KB164,
        "—",
    ),
    f(
        BAND,
        "Brake Torque",
        "T = (T1 − T2) D / 2, T1/T2 = e^(fθ); F = b T2/a, b T1/a, (b2 T2 − b1 T1)/a or (b2 T2 + b1 T1)/a",
        "θ wrap angle in radians",
        KB162,
        "Centrifugal force of the band left out.",
    ),
    f(
        ANY_BRAKE,
        "Lining Pressure",
        "p = N / (b θ D/2) (shoe, pad), p = N / (π Dm b) (cone), pmax = 2 T1 / (D b) (band)",
        "",
        KB162,
        "The pressure taken even over the lining.",
    ),
    f(
        ANY_BRAKE,
        "Energy",
        "E = J (ω1² − ω2²) / 2",
        "ω = π n / 30",
        MH_HEAT,
        "—",
    ),
    f(
        ANY_BRAKE,
        "Brake Time",
        "t = J (ω1 − ω2) / T",
        "",
        MH_HEAT,
        "Constant braking torque.",
    ),
    f(
        ANY_BRAKE,
        "Specific Braking Power",
        "q = E / (t A)",
        "A all lining area",
        MH_HEAT,
        "Wood on iron about 0.007 W/mm² (200 ft·lb/min per sq. in.).",
    ),
    f(ANY_BRAKE, "Friction Factor", "f", "", MH_FRICTION, "—"),
    f(
        BEARING_CALC,
        "Static Safety",
        "s0 = C0 / P0, P0 = max(Fr, X0 Fr + Y0 Fa)",
        "",
        RP1105,
        "X0, Y0 from the bearing's catalogue.",
    ),
    f(
        BEARING_CALC,
        "Basic Life L10",
        "L10 = (C / Fe)^m, m = 3 ball, 10/3 roller",
        "",
        RP1105,
        "—",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique_and_every_calculator_has_a_method() {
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
        for g in ALL {
            assert!(!method(g).is_empty(), "{g}");
            assert!(!title(g).is_empty(), "{g}");
            assert!(!formulas_of(g).is_empty(), "{g}");
        }
        assert!(input(BAND, "Friction Factor").is_some());
        assert!(input(SLOTTED_HUB, "Pitch").is_some());
        assert!(input(BEARING_CALC, "Radial Load (N)").is_some());
    }
}
