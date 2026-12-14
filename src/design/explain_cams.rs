//! Explanations of the cam generators (spec 6.2-design-calculators §3.6,
//! §3.9): every input and result of Disc Cam, Linear Cam and Cylindrical
//! Cam, the formulas with their sources. Fields the three share are listed
//! once under [`ANY`]; the motion's rows (`Segment 3 Lift`) are explained
//! once per kind of row (`Segment Lift`).

use super::explain::{Entry, Formula};

/// Disc Cam.
pub const DISC: &str = "design.disc_cam";
/// Linear Cam.
pub const LINEAR: &str = "design.linear_cam";
/// Cylindrical Cam.
pub const CYLINDRICAL: &str = "design.cyl_cam";
/// The fields every cam generator shares.
pub const ANY: &str = "design.cam";

/// Clevis Pin.
pub const CLEVIS: &str = "design.clevis_pin";
/// Secure Pin.
pub const SECURE: &str = "design.secure_pin";
/// Radial Pin.
pub const RADIAL: &str = "design.radial_pin";
/// The fields every pin generator shares.
pub const ANY_PIN: &str = "design.pin";

/// Whether `generator` is one of the cams or pins explained here.
pub fn is_cam(generator: &str) -> bool {
    matches!(
        generator,
        DISC | LINEAR | CYLINDRICAL | CLEVIS | SECURE | RADIAL
    )
}

/// The shared entries' generator of `generator`.
fn shared(generator: &str) -> &'static str {
    if matches!(generator, CLEVIS | SECURE | RADIAL) {
        ANY_PIN
    } else {
        ANY
    }
}

/// `Segment 3 Lift` → `Segment Lift` (the rows of each segment share one
/// explanation).
pub fn normalise(id: &str) -> std::borrow::Cow<'_, str> {
    let mut w = id.split(' ');
    if let (Some("Segment"), Some(n), Some(rest)) = (w.next(), w.next(), w.next())
        && n.chars().all(|c| c.is_ascii_digit())
    {
        let tail: Vec<&str> = std::iter::once(rest).chain(w).collect();
        return format!("Segment {}", tail.join(" ")).into();
    }
    id.into()
}

/// The entry of `id` in `list` for `generator`: its own, else the shared
/// one.
pub fn find(list: &'static [Entry], generator: &str, id: &str) -> Option<&'static Entry> {
    if !is_cam(generator) {
        return None;
    }
    let id = normalise(id);
    list.iter()
        .find(|e| e.generator == generator && e.id == id)
        .or_else(|| {
            list.iter()
                .find(|e| e.generator == shared(generator) && e.id == id)
        })
}

fn all_formulas() -> impl Iterator<Item = &'static Formula> {
    FORMULAS.iter().chain(PIN_FORMULAS)
}

/// The formula of result `id`.
pub fn formula(generator: &str, id: &str) -> Option<&'static Formula> {
    if !is_cam(generator) {
        return None;
    }
    all_formulas()
        .find(|f| f.generator == generator && f.id == id)
        .or_else(|| all_formulas().find(|f| f.generator == shared(generator) && f.id == id))
}

/// Every formula of `generator`: its own, then the shared ones it does not
/// have itself.
pub fn formulas_of(generator: &str) -> Vec<&'static Formula> {
    if !is_cam(generator) {
        return Vec::new();
    }
    let own = all_formulas().filter(|f| f.generator == generator);
    let shared = all_formulas().filter(|f| {
        f.generator == shared(generator)
            && !all_formulas().any(|o| o.generator == generator && o.id == f.id)
    });
    own.chain(shared).collect()
}

const SM: &str = "P. Schwamb, A. L. Merrill, Elements of Mechanism (1904), chapter on cams";
const OWN: &str = "derived from first principles (kinematics of the contact; see design::cam)";
const NEWTON: &str =
    "Newton's second law along the follower, friction left out (design::cam::dynamics)";
const HERTZ: &str = "B. J. Hamrock, W. J. Anderson, Rolling-Element Bearings, NASA RP-1105 (1983), rectangular conjunctions";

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
    e(
        ANY,
        "Base Radius",
        "rb",
        "mm",
        "The cam's smallest radius: the follower rests on it. With a roller, the roller's centre runs on the prime circle rb + rr.",
        "1.5 … 3 × the lift; at least the bore's radius plus a rim of 5 … 10 mm.",
        "Too small: large pressure angles and an undercut profile (refused).",
        "Too large: a heavy cam and a fast contact speed.",
    ),
    e(
        ANY,
        "Cam Width",
        "b",
        "mm",
        "The cam's thickness along its axis, the width of the contact line.",
        "The roller's width or a little more.",
        "Too narrow: a high contact pressure.",
        "—",
    ),
    e(
        ANY,
        "Bore",
        "",
        "mm",
        "The bore for the shaft (0: none). A picked cylinder gives it.",
        "The shaft's diameter at the seat.",
        "—",
        "Larger than the profile allows: refused.",
    ),
    e(
        ANY,
        "Follower Type",
        "",
        "",
        "Roller: a roller rolls on the cam (low friction, the usual choice). Flat: a flat face square to the motion slides on it (no pressure angle, needs a convex cam). Knife Edge (Inventor: sliding): a sharp tip, for light loads.",
        "Roller.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Roller Radius",
        "rr",
        "mm",
        "The roller's radius. The profile is the roller's centre path offset inwards by it.",
        "Smaller than the sharpest convex radius of the roller's path.",
        "Too small: a high contact pressure.",
        "Too large: the profile cannot follow the path (undercut).",
    ),
    e(
        ANY,
        "Follower Offset",
        "e",
        "mm",
        "How far the follower's line of motion stands beside the cam's centre (Disc Cam). An offset lowers the pressure angle on the rise and raises it on the return.",
        "0, or a few mm towards the side that rises.",
        "—",
        "Larger than the prime circle: refused.",
    ),
    e(
        ANY,
        "Face Width",
        "",
        "mm",
        "A flat follower's face width. The contact travels s′ = ds/dθ from its middle, so the face must reach 2·max|s′|.",
        "The width needed (in the results) plus a few mm.",
        "Too narrow: the cam runs off the face's edge.",
        "—",
    ),
    e(
        ANY,
        "Follower Length",
        "",
        "mm",
        "The follower's stem above the roller or face (only the model's look).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Number of Segments",
        "",
        "",
        "How many segments of the motion diagram are used (at most 6). Each segment has a law, a span and a lift.",
        "4: rise, dwell, return, dwell.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Segment Motion",
        "",
        "",
        "The segment's motion law. Dwell: the follower rests. Uniform: constant speed, but an infinite acceleration (a knock) at its ends. Harmonic: smooth speed, acceleration jumps at a dwell. Parabolic: constant acceleration then deceleration. Cycloidal and Polynomial 3-4-5: speed and acceleration start and end at zero: the smoothest, for fast cams.",
        "Cycloidal or Polynomial 3-4-5 between dwells; Harmonic for slow cams.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Segment Angle",
        "β",
        "°",
        "The turn of the cam over which the segment runs. The segments must make 360°.",
        "Rises and returns over 90 … 150°; shorter ones need a larger base circle.",
        "Too short: a large pressure angle and acceleration.",
        "—",
    ),
    e(
        LINEAR,
        "Segment Length",
        "β",
        "mm",
        "The cam's travel over which the segment runs.",
        "A rise over at least 2 … 3 × its lift (pressure angle below 30°).",
        "Too short: a large pressure angle.",
        "—",
    ),
    e(
        ANY,
        "Segment Lift",
        "h",
        "mm",
        "How far the follower moves over the segment: positive rises, negative returns (a dwell's is ignored). A disc or cylindrical cam's lifts must add up to zero.",
        "—",
        "—",
        "A large lift over a short span: a large pressure angle.",
    ),
    e(
        ANY,
        "Speed (rpm)",
        "n",
        "rpm",
        "The cam's speed. The follower's velocity is ω·s′ and its acceleration ω²·s″ (ω = 2π n / 60).",
        "—",
        "—",
        "Fast: large inertia forces; the follower may leave the cam.",
    ),
    e(
        LINEAR,
        "Cam Speed (mm/s)",
        "v",
        "mm/s",
        "How fast the linear cam slides.",
        "—",
        "—",
        "Fast: large inertia forces.",
    ),
    e(
        ANY,
        "Follower Mass (kg)",
        "m",
        "kg",
        "The mass moving with the follower (follower, rod, what it carries).",
        "—",
        "—",
        "Heavy: large inertia forces at high speed.",
    ),
    e(
        ANY,
        "Spring Rate (N/mm)",
        "k",
        "N/mm",
        "The rate of the spring that holds the follower on the cam (0: none; a grooved cam holds it itself).",
        "Enough that the contact force stays positive all round.",
        "Too weak: the follower leaves the cam (the results say where).",
        "Too stiff: high contact pressure and torque.",
    ),
    e(
        ANY,
        "Spring Preload (N)",
        "F0",
        "N",
        "The spring's force when the follower rests on the base circle.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Working Force (N)",
        "Fw",
        "N",
        "A constant force against the follower's motion (the work it does).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Allowable Pressure Angle (°)",
        "φmax",
        "°",
        "The largest pressure angle allowed: above it the follower jams in its guide.",
        "30° for translating followers, 45° for swinging ones (the usual rule).",
        "—",
        "—",
    ),
    e(
        ANY,
        "Modulus of Elasticity (MPa)",
        "E",
        "MPa",
        "Young's modulus of cam and follower (both of it).",
        "Steel 206 000.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Poisson's Ratio",
        "ν",
        "",
        "Poisson's ratio of cam and follower.",
        "Steel 0.3.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Allowable Contact Pressure (MPa)",
        "pa",
        "MPa",
        "The largest Hertz pressure the surfaces take.",
        "Hardened steel 1000 … 1500; soft steel 400 … 600.",
        "—",
        "—",
    ),
    e(
        LINEAR,
        "Base Height",
        "hb",
        "mm",
        "The working edge's height above the bar's bottom where the follower rests.",
        "Enough material under the lowest point of the edge.",
        "Too low: the edge runs out of the bar (refused).",
        "—",
    ),
    e(
        CYLINDRICAL,
        "Cylinder Radius",
        "R",
        "mm",
        "The barrel's outside radius. The pressure angle is read at the groove's mean radius R − depth / 2.",
        "Large enough that s′ / R stays below tan 30°.",
        "Too small: a large pressure angle.",
        "—",
    ),
    e(
        CYLINDRICAL,
        "Cylinder Length",
        "L",
        "mm",
        "The barrel's length along its axis.",
        "The groove's travel plus the roller and a rim of a few mm each side.",
        "Too short: the groove runs off (refused).",
        "—",
    ),
    e(
        CYLINDRICAL,
        "Groove Depth",
        "t",
        "mm",
        "How deep the roller runs in the groove.",
        "About the roller's radius.",
        "Shallow: little contact width.",
        "Deep: the pressure angle grows towards the floor.",
    ),
    e(
        CYLINDRICAL,
        "Roller Radius",
        "rr",
        "mm",
        "The roller's radius; the groove is twice as wide.",
        "—",
        "Small: high contact pressure.",
        "Large: the groove cannot follow sharp turns (undercut).",
    ),
    e(
        CYLINDRICAL,
        "Groove Start",
        "z0",
        "mm",
        "The groove's middle from the start face where the follower rests.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Pin Diameter",
        "d",
        "mm",
        "The pin's diameter. A picked hole gives it.",
        "The smallest diameter in the results, rounded up to a size you stock.",
        "Too thin: the pin shears or bends, the holes are crushed.",
        "Too thick: it weakens the parts it goes through.",
    ),
    e(
        CLEVIS,
        "Pin Length",
        "l",
        "mm",
        "The pin's length under its head. A picked termination gives it.",
        "The rod's and fork's widths plus room for the split pin.",
        "Shorter than the joint: refused.",
        "—",
    ),
    e(
        CLEVIS,
        "Rod Width",
        "b",
        "mm",
        "The width of the rod's eye between the fork's halves.",
        "1 … 1.5 × the pin's diameter.",
        "Narrow: a high pressure in the eye.",
        "Wide: more bending in the pin.",
    ),
    e(
        CLEVIS,
        "Fork Width",
        "bf",
        "mm",
        "The width of each half of the fork.",
        "0.6 … 0.8 × the rod's width.",
        "Narrow: a high pressure in the fork.",
        "Wide: more bending in the pin.",
    ),
    e(
        ANY_PIN,
        "Shaft Diameter",
        "D",
        "mm",
        "The shaft's diameter where the pin goes through it.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Hub Diameter",
        "Dh",
        "mm",
        "The hub's outside diameter (a secure pin is as long as it).",
        "1.5 … 2 × the shaft.",
        "Thin walls: a high pressure in the hub.",
        "—",
    ),
    e(
        RADIAL,
        "Depth in Shaft",
        "t",
        "mm",
        "How deep the radial pin goes into the shaft.",
        "0.3 … 0.5 × the shaft's diameter.",
        "Shallow: a high pressure in the shaft.",
        "Past the axis: refused.",
    ),
    e(
        CLEVIS,
        "Force (N)",
        "F",
        "N",
        "The load across the pin (the rod's pull).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque the pin carries between hub and shaft.",
        "—",
        "—",
        "—",
    ),
    e(
        RADIAL,
        "Axial Force (N)",
        "Fa",
        "N",
        "A force along the shaft the pin also carries.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Allowable Shear Stress (MPa)",
        "τa",
        "MPa",
        "The shear stress the pin's material takes.",
        "Steel pins 60 … 100; hardened 120 … 150.",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Allowable Pressure (MPa)",
        "pa",
        "MPa",
        "The pressure the softest part of the joint takes in its hole.",
        "Steel on steel, still 30 … 60; moving joints 10 … 25.",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Allowable Bending Stress (MPa)",
        "σa",
        "MPa",
        "The bending stress the pin takes (a clevis pin).",
        "Steel pins 100 … 200.",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Placement",
        "",
        "",
        "How the pin's axis is found. Linear places it on a start face at two distances from two straight edges, Concentric on a start face round a circular edge or cylinder, On Point through a point square to the start face, By Hole in a hole already there.",
        "By Hole for a hole you made; Linear or Concentric to make the hole with the pin.",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Distance 1",
        "",
        "mm",
        "Linear placement; the axis' distance from the first reference edge, on the side the start face was picked.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Distance 2",
        "",
        "mm",
        "Linear placement; the axis' distance from the second reference edge.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Cut Holes in the Parts",
        "",
        "",
        "Each part the pin passes through gets its hole, a Hole feature of the pin's diameter in that part (through, or blind where the pin ends inside). Deleting the pin removes them.",
        "On, unless the parts are holed already.",
        "Off: the pin is placed only.",
        "—",
    ),
    e(
        ANY_PIN,
        "Hole Fit",
        "",
        "",
        "The tolerance class the holes are to be made to. The holes are modelled at the pin's nominal size, the fit is written as a note (the pin's custom property Pin Hole Fit).",
        "Clevis pins H11 (moving joints; H8 or D9 closer), cylindrical cross and radial pins H7 (the pin itself m6 or n6), grooved pins H11 or H12.",
        "Tighter (H7): the pin must be pressed in.",
        "Looser (H11, D11): play in the joint.",
    ),
];

/// The results.
pub const RESULTS: &[Entry] = &[
    e(
        ANY,
        "Stroke",
        "H",
        "mm",
        "The follower's whole travel.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Prime Circle Radius",
        "rp",
        "mm",
        "The smallest radius of the roller's centre path.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Largest Radius",
        "",
        "mm",
        "The cam's largest radius (its outline's reach from the axis).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Pressure Angle",
        "φ",
        "°",
        "The largest angle between the contact's normal and the follower's motion: the side force on the follower's guide grows with tan φ.",
        "Below 30°.",
        "—",
        "Above the allowed: a larger base circle, an offset, or a longer rise.",
    ),
    e(
        CYLINDRICAL,
        "Pressure Angle at Floor",
        "φf",
        "°",
        "The pressure angle on the groove's floor, where it is largest.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Minimum Radius of Curvature",
        "ρ",
        "mm",
        "The profile's sharpest convex radius: where the contact pressure is highest. Zero or negative: the profile cusps (undercut).",
        "Several times the roller's radius.",
        "Small: high contact pressure.",
        "—",
    ),
    e(
        ANY,
        "Undercut",
        "",
        "",
        "Whether the profile cuts itself: the roller's path turns sharper than the roller (or a flat face meets a hollow). Such a cam cannot give the motion.",
        "No.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Face Width Needed",
        "",
        "mm",
        "The flat face's width the contact travels over: 2·max|s′|.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Velocity",
        "vmax",
        "mm/s",
        "The follower's largest speed.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Acceleration",
        "amax",
        "m/s²",
        "The follower's largest acceleration (the inertia force m·a).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Normal Force",
        "N",
        "N",
        "The largest force across the contact.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Minimum Contact Force",
        "Fmin",
        "N",
        "The smallest force pressing the follower on the cam. Negative: the follower leaves the cam there (a stiffer spring or more preload).",
        "Positive all round.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Torque",
        "T",
        "N·m",
        "The largest torque the cam's shaft gives.",
        "—",
        "—",
        "—",
    ),
    e(
        LINEAR,
        "Maximum Driving Force",
        "Fd",
        "N",
        "The largest force that pushes the cam along its slide.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Power",
        "P",
        "W",
        "The largest power the cam passes to the follower.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Contact Pressure",
        "pH",
        "MPa",
        "The largest Hertz pressure between profile and follower.",
        "Below the allowed.",
        "—",
        "Above it: pitting; a larger roller, a wider cam or a harder material.",
    ),
    e(
        ANY,
        "Shocks",
        "",
        "",
        "Joints where the velocity or the acceleration jumps (uniform motion; harmonic or parabolic next to a dwell): knocks and wear at speed.",
        "None for fast cams.",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Pin Length",
        "l",
        "mm",
        "The pin's length.",
        "—",
        "—",
        "—",
    ),
    e(
        CLEVIS,
        "Head",
        "",
        "",
        "The head's diameter and height and the split pin's hole (our proportions of the pin's diameter, not a standard's).",
        "—",
        "—",
        "—",
    ),
    e(
        RADIAL,
        "Force at the Shaft",
        "F",
        "N",
        "The force across the pin at the shaft's surface.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Shear Stress",
        "τ",
        "MPa",
        "The shear stress across the pin.",
        "Below the allowed.",
        "—",
        "Above it: a thicker pin or a stronger material.",
    ),
    e(
        ANY_PIN,
        "Pressure in Rod",
        "p",
        "MPa",
        "The pressure between the pin and the rod's eye.",
        "Below the allowed.",
        "—",
        "Above it: a wider rod or a thicker pin.",
    ),
    e(
        ANY_PIN,
        "Pressure in Fork",
        "p",
        "MPa",
        "The pressure between the pin and each half of the fork.",
        "Below the allowed.",
        "—",
        "Above it: a wider fork or a thicker pin.",
    ),
    e(
        ANY_PIN,
        "Bending Stress",
        "σ",
        "MPa",
        "The pin's bending stress between the fork's halves.",
        "Below the allowed.",
        "—",
        "Above it: a thicker pin or narrower parts.",
    ),
    e(
        ANY_PIN,
        "Pressure in Shaft",
        "p",
        "MPa",
        "The largest pressure between the pin and the shaft.",
        "Below the allowed.",
        "—",
        "Above it: a thicker pin.",
    ),
    e(
        ANY_PIN,
        "Pressure in Hub",
        "p",
        "MPa",
        "The pressure between the pin and the hub's walls.",
        "Below the allowed.",
        "—",
        "Above it: a larger hub or a thicker pin.",
    ),
    e(
        ANY_PIN,
        "Smallest Pin Diameter",
        "dmin",
        "mm",
        "The smallest diameter (0.5 mm steps) for which every check holds.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY_PIN,
        "Hole Fit",
        "",
        "",
        "The holes' size with the limits of the fit chosen (ISO 286 tolerance grades).",
        "—",
        "—",
        "—",
    ),
];

/// The formulas.
pub const FORMULAS: &[Formula] = &[
    f(
        ANY,
        "Stroke",
        "H = max s − min s",
        "s: the follower's displacement",
        SM,
        "—",
    ),
    f(
        ANY,
        "Prime Circle Radius",
        "rp = rb + rr",
        "rb: base radius; rr: roller radius",
        OWN,
        "—",
    ),
    f(
        DISC,
        "Maximum Pressure Angle",
        "tan φ = (s′ − e) / (√(rp² − e²) + s)",
        "s′ = ds/dθ; e: offset; rp: prime circle",
        OWN,
        "A flat follower has none.",
    ),
    f(
        LINEAR,
        "Maximum Pressure Angle",
        "tan φ = ds/dx",
        "x: the cam's travel",
        OWN,
        "—",
    ),
    f(
        CYLINDRICAL,
        "Maximum Pressure Angle",
        "tan φ = s′ / rm, rm = R − t/2",
        "R: cylinder radius; t: groove depth",
        OWN,
        "Larger towards the floor.",
    ),
    f(
        CYLINDRICAL,
        "Pressure Angle at Floor",
        "tan φf = max|s′| / (R − t)",
        "—",
        OWN,
        "—",
    ),
    f(
        DISC,
        "Minimum Radius of Curvature",
        "ρ = |v|³ / (v × w) − rr, v = (d0 + s, s′ − e), w = (2s′ − e, s″ − d0 − s); flat: ρ = rb + s + s″",
        "d0 = √(rp² − e²)",
        OWN,
        "Positive where convex; undercut where the roller's path is sharper than rr.",
    ),
    f(
        ANY,
        "Minimum Radius of Curvature",
        "ρ = (1 + s′²)^{3/2} / |s″| − rr",
        "the developed path",
        OWN,
        "—",
    ),
    f(
        ANY,
        "Face Width Needed",
        "w = 2 · max|s′|",
        "the contact lies s′ from the face's middle",
        OWN,
        "—",
    ),
    f(
        ANY,
        "Maximum Velocity",
        "v = ω · s′, ω = 2π n / 60",
        "Cycloidal: s′max = 2h/β; harmonic πh/(2β); 3-4-5 1.875h/β; parabolic 2h/β",
        SM,
        "Cycloidal and polynomial laws derived (design::cam).",
    ),
    f(
        ANY,
        "Maximum Acceleration",
        "a = ω² · s″",
        "Cycloidal: s″max = 2πh/β²; harmonic π²h/(2β²); 3-4-5 5.77h/β²; parabolic 4h/β²",
        SM,
        "Uniform motion: infinite at its ends (left out).",
    ),
    f(
        ANY,
        "Maximum Normal Force",
        "N = (m·a + k·s + F0 + Fw) / cos φ",
        "m: mass; k: spring rate; F0: preload; Fw: working force",
        NEWTON,
        "Friction left out.",
    ),
    f(
        ANY,
        "Minimum Contact Force",
        "F = m·a + k·s + F0 + Fw",
        "—",
        NEWTON,
        "—",
    ),
    f(
        ANY,
        "Maximum Torque",
        "T = F · s′",
        "from the power balance F·ds/dt = T·ω",
        NEWTON,
        "—",
    ),
    f(
        LINEAR,
        "Maximum Driving Force",
        "Fd = F · s′",
        "from the power balance F·ds/dt = Fd·v",
        NEWTON,
        "—",
    ),
    f(ANY, "Maximum Power", "P = T · ω", "—", NEWTON, "—"),
    f(
        ANY,
        "Maximum Contact Pressure",
        "p = √(w′·E′ / (2π R)), 1/R = 1/ρ + 1/rr, E′ = E / (1 − ν²)",
        "w′ = N / b: load per width",
        HERTZ,
        "Line contact of equal materials.",
    ),
];

/// The pins' formulas.
const PIN_FORMULAS: &[Formula] = &[
    f(
        CLEVIS,
        "Shear Stress",
        "τ = 2F / (π d²)",
        "two shear planes",
        PIN,
        "—",
    ),
    f(
        CLEVIS,
        "Pressure in Rod",
        "p = F / (d b)",
        "b: rod width",
        PIN,
        "Even pressure.",
    ),
    f(
        CLEVIS,
        "Pressure in Fork",
        "p = F / (2 d bf)",
        "bf: each fork half",
        PIN,
        "Even pressure.",
    ),
    f(
        CLEVIS,
        "Bending Stress",
        "σ = 32 M / (π d³), M = F (b + 2 bf) / 8",
        "supports at the fork halves' middles, the rod's load spread over b",
        PIN,
        "No gap between rod and fork.",
    ),
    f(
        SECURE,
        "Shear Stress",
        "τ = 4T / (π d² D)",
        "two shear planes at the shaft's surface",
        PIN,
        "—",
    ),
    f(
        SECURE,
        "Pressure in Shaft",
        "p = 6T / (d D²)",
        "pressure rising linearly from the axis",
        PIN,
        "—",
    ),
    f(
        SECURE,
        "Pressure in Hub",
        "p = 4T / (d (Dh² − D²))",
        "even pressure over the walls",
        PIN,
        "—",
    ),
    f(
        RADIAL,
        "Force at the Shaft",
        "F = √((2T / D)² + Fa²)",
        "—",
        PIN,
        "—",
    ),
    f(
        RADIAL,
        "Shear Stress",
        "τ = 4F / (π d²)",
        "one shear plane",
        PIN,
        "—",
    ),
    f(
        RADIAL,
        "Pressure in Hub",
        "p = F / (d (Dh − D)/2)",
        "even over the wall",
        PIN,
        "—",
    ),
    f(
        RADIAL,
        "Pressure in Shaft",
        "p = F / (d t)",
        "t: depth in the shaft",
        PIN,
        "—",
    ),
];

const PIN: &str = "statics of the joint, derived (design::pin); the knuckle-joint pin as in Kimball and Barr, Elements of Machine Design (1909)";

/// The method in one line.
pub fn method(generator: &str) -> &'static str {
    match generator {
        DISC => {
            "Motion laws of Schwamb and Merrill (1904) and derived ones; the profile as the envelope of the follower; forces by Newton's law, contact pressure by Hertz (NASA RP-1105). Friction left out."
        }
        LINEAR => {
            "The working edge is the envelope of the follower over the cam's travel; forces by Newton's law, contact pressure by Hertz (NASA RP-1105)."
        }
        CYLINDRICAL => {
            "The groove's middle follows the motion on the developed cylinder; the walls are the roller's offset at each radius. The groove drives both ways: no spring is needed."
        }
        CLEVIS => {
            "The pin carries the rod's load in double shear and bending; the holes take it as an even pressure. Our head and split-pin proportions."
        }
        SECURE => {
            "A cross pin carries the torque in two shear planes at the shaft's surface; pressure rising from the axis in the shaft, even in the hub."
        }
        RADIAL => {
            "One radial pin carries the torque as a force at the shaft's surface, in single shear; even pressures in hub and shaft."
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique_and_formulas_have_results() {
        for list in [INPUTS, RESULTS] {
            for (i, e) in list.iter().enumerate() {
                assert!(
                    !list[..i]
                        .iter()
                        .any(|o| o.generator == e.generator && o.id == e.id),
                    "{} twice",
                    e.id
                );
                assert!(!e.what.is_empty() && !e.typical.is_empty(), "{}", e.id);
            }
        }
        for f in all_formulas() {
            let g = match f.generator {
                ANY => DISC,
                ANY_PIN => CLEVIS,
                g => g,
            };
            assert!(
                find(RESULTS, g, f.id).is_some(),
                "formula of no result: {}",
                f.id
            );
        }
        assert_eq!(normalise("Segment 3 Lift"), "Segment Lift");
        assert_eq!(normalise("Segment 12 Motion"), "Segment Motion");
        assert_eq!(normalise("Base Radius"), "Base Radius");
        assert!(find(INPUTS, LINEAR, "Segment 2 Length").is_some());
        for g in [DISC, LINEAR, CYLINDRICAL, CLEVIS, SECURE, RADIAL] {
            assert!(!method(g).is_empty());
        }
    }
}
