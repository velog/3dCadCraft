//! Explanations of the belt and chain generators (spec
//! 6.2-design-calculators §3.6, §3.8): every input and result of V-Belts,
//! Synchronous Belts and Roller Chains, the formulas with their sources.
//! Fields the three share are listed once under [`ANY`] and found for each
//! of them through [`super::explain::input`].

use super::explain::{Entry, Formula};

/// V-Belts.
pub const V_BELTS: &str = "design.v_belts";
/// Synchronous Belts.
pub const SYNC_BELTS: &str = "design.sync_belts";
/// Roller Chains.
pub const CHAINS: &str = "design.chains";
/// The fields every belt and chain generator shares.
pub const ANY: &str = "design.belt_or_chain";

/// Whether `generator` is one of the three.
pub fn is_drive(generator: &str) -> bool {
    matches!(generator, V_BELTS | SYNC_BELTS | CHAINS)
}

/// The entry of `id` in `list` for `generator`: its own, else the shared
/// one.
pub fn find(list: &'static [Entry], generator: &str, id: &str) -> Option<&'static Entry> {
    if !is_drive(generator) {
        return None;
    }
    list.iter()
        .find(|e| e.generator == generator && e.id == id)
        .or_else(|| list.iter().find(|e| e.generator == ANY && e.id == id))
}

const KB: &str = "D. S. Kimball, J. H. Barr, Elements of Machine Design (1909), Chapter XII";
const MH: &str = "E. Oberg, F. D. Jones, Machinery's Handbook (1924), Chain Transmission";
const MHB: &str =
    "E. Oberg, F. D. Jones, Machinery's Handbook (1924), Lengths of Open and Crossed Belts";
const GEOM: &str = "plane geometry: common tangents of the pitch circles";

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
    // ---------------------------------------------------------- shared
    e(
        ANY,
        "Mid Plane Offset",
        "",
        "mm",
        "Moves the belt's plane off the picked plane, along its normal.",
        "0 when the picked face is the pulleys' middle.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Bore 1",
        "",
        "mm",
        "The driving pulley's bore (0: none). A picked cylinder gives it.",
        "The shaft's diameter at the seat.",
        "Too small: the pulley does not go on the shaft.",
        "Too large: no rim is left under the grooves or teeth (refused).",
    ),
    e(
        ANY,
        "Bore 2",
        "",
        "mm",
        "The second pulley's bore (0: none).",
        "The driven shaft's diameter.",
        "—",
        "No rim is left under the grooves or teeth (refused).",
    ),
    e(
        ANY,
        "Center Distance",
        "C",
        "mm",
        "The distance between the two pulleys' axes before the belt's length is met; pulley 2 then slides along the line of centres to the standard length. Two picked axes give it.",
        "Belts: about 0.7 … 2 × (D + d); chains: 30 … 50 pitches, at least the sprockets' radii plus a few teeth.",
        "Small wraps on the small pulley: less grip, more teeth out of mesh.",
        "Long spans flap and sag; chains whip.",
    ),
    e(
        ANY,
        "Idler",
        "",
        "",
        "Adds a flat idler pressing on a span; it increases the wrap or takes up slack.",
        "Off for two-pulley drives.",
        "—",
        "—",
    ),
    e(
        ANY,
        "On the Back",
        "",
        "",
        "When on, the idler presses the upper span from outside (on the belt's back); when off, it runs inside the loop on the lower span.",
        "Back-side idlers on the slack side, close to the larger pulley.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Idler Diameter",
        "",
        "mm",
        "The idler's outside diameter.",
        "At least the small pulley's size for belts (bending on the back fatigues the belt).",
        "Small idlers bend the belt hard and shorten its life.",
        "—",
    ),
    e(
        ANY,
        "Idler Position",
        "",
        "mm",
        "Where along the line of centres, from pulley 1, the idler presses.",
        "Near the larger pulley on the slack side.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Idler Deflection",
        "",
        "mm",
        "How far the idler pushes the span past its straight line.",
        "A few millimetres up to about a fifth of the span.",
        "0: the idler only touches.",
        "Large: the belt bends sharply and wears.",
    ),
    e(
        ANY,
        "Lock Belt Length",
        "",
        "",
        "When on, the belt keeps its length and only a typed length changes it (Inventor); when off, the nearest standard length is taken as the pulleys change.",
        "Off while designing.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Create Belt as",
        "",
        "",
        "Solid makes a band round the pulleys (no teeth), Sketch only the pitch line.",
        "Solid to check the space it needs.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Insert Chain as",
        "",
        "",
        "Solid makes a band of the plates' height round the sprockets, Sketch only the pitch line.",
        "Solid to check the space it needs.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Type of Load Calculation",
        "",
        "",
        "Which two of power, speed and torque are given; the third follows (T = P / ω).",
        "Power and speed of the motor.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Power (kW)",
        "P",
        "kW",
        "The power at the driving pulley (pulley 1).",
        "The motor's rated power.",
        "Too low: the drive comes out too weak for the real load.",
        "Too high: more belts or a larger chain than needed.",
    ),
    e(
        ANY,
        "Speed (rpm)",
        "n1",
        "rpm",
        "The driving pulley's speed.",
        "Motors: 720, 960, 1450, 2900 rpm.",
        "—",
        "Belts: centrifugal tension grows with v²; chains: noise and wear grow with speed.",
    ),
    e(
        ANY,
        "Torque (N·m)",
        "T",
        "N·m",
        "The torque at the driving pulley.",
        "T = 9550 P / n with P in kW.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Service Factor",
        "Ks",
        "",
        "Multiplies the power for shocks and daily hours; the drive is sized for P·Ks.",
        "1.0 smooth, 8 h; 1.2 fans, pumps; 1.4 conveyors, compressors; 1.6–2.0 crushers and heavy shocks.",
        "Too low: belts slip or break, chains wear early.",
        "Too high: an oversized drive.",
    ),
    e(
        ANY,
        "Custom Belt Properties",
        "",
        "",
        "When on, the allowed tension and the mass below are typed (the belt maker's values); when off, the typical values of the section are used.",
        "On whenever the maker's catalogue is at hand.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Number of Teeth 1",
        "z1",
        "",
        "Teeth of the driving pulley or sprocket.",
        "Synchronous: at least the profile's minimum; chains: 17–25 for smooth running (Machinery's Handbook: 8 or 9 teeth ruin a roller chain).",
        "Few teeth: rough running, wear, few teeth in mesh.",
        "Large and heavy drives.",
    ),
    e(
        ANY,
        "Number of Teeth 2",
        "z2",
        "",
        "Teeth of the second pulley or sprocket; z2 / z1 is the ratio.",
        "Chains: at most about 120; ratios up to about 1 : 5 (Machinery's Handbook).",
        "—",
        "Very large sprockets: the chain rides up as it wears.",
    ),
    // ---------------------------------------------------------- V-belts
    e(
        V_BELTS,
        "Belt",
        "",
        "",
        "The V-belt section (ISO 4184): narrow SPZ … SPC or classical Z … E. It sets the groove, the smallest pulley and the belt's strength.",
        "SPZ up to about 5 kW, SPA 3–15 kW, SPB 10–40 kW, SPC above (at motor speeds).",
        "Too small a section: many belts.",
        "Too large: big pulleys (the smallest datum diameter grows).",
    ),
    e(
        V_BELTS,
        "Number of Belts",
        "z",
        "",
        "Belts side by side in grooves of the same pulleys.",
        "1 … 6; more belts share the load unevenly.",
        "Too few: the belts slip (Belts Needed shows how many).",
        "Wide pulleys, uneven sharing.",
    ),
    e(
        V_BELTS,
        "Datum Length",
        "Ld",
        "mm",
        "The belt's length on the datum line (0: the standard length nearest to the drawn drive). Pulley 2 slides to meet it.",
        "A length of the maker's series (R40 numbers 400 … 12500 here).",
        "—",
        "—",
    ),
    e(
        V_BELTS,
        "Datum Diameter 1",
        "dd1",
        "mm",
        "The driving pulley's datum diameter, where the belt's datum width lies (0: a default above the section's smallest).",
        "At least the section's smallest (SPZ 63, SPA 90, SPB 140, SPC 224); larger bends the belt less.",
        "Below the smallest: the belt bends too sharply and fails early (a warning).",
        "Higher belt speed, larger drive.",
    ),
    e(
        V_BELTS,
        "Datum Diameter 2",
        "dd2",
        "mm",
        "The driven pulley's datum diameter; dd2 / dd1 is the ratio (slip of 1–2 % left out).",
        "The ratio times dd1.",
        "—",
        "—",
    ),
    e(
        V_BELTS,
        "Type of Calculation",
        "",
        "",
        "Strength Check checks the given belts against the load; Design Number of Belts finds how many belts the load needs.",
        "—",
        "—",
        "—",
    ),
    e(
        V_BELTS,
        "Friction Coefficient",
        "μ",
        "",
        "Friction between belt and pulley on a flat face; the groove raises it to μ / sin(θg/2).",
        "Rubber V-belts on cast iron 0.2–0.3; Kimball and Barr give 0.30 for leather on iron.",
        "Too low: more belts than needed.",
        "Too high: the belt slips sooner than computed.",
    ),
    e(
        V_BELTS,
        "Allowed Tension per Belt (N)",
        "t1",
        "N",
        "The tight side's tension one belt may carry (the maker's rating): the pull is limited by it less the centrifugal tension.",
        "Typical: SPZ 400, SPA 650, SPB 1050, SPC 1800 N; the maker's values differ.",
        "Too low: more belts.",
        "Too high: the belts wear and stretch early.",
    ),
    e(
        V_BELTS,
        "Mass per Metre (kg/m)",
        "q",
        "kg/m",
        "One belt's mass per metre: its centrifugal tension q·v² takes part of the allowed tension.",
        "SPZ 0.07, SPA 0.12, SPB 0.20, SPC 0.37 kg/m.",
        "—",
        "—",
    ),
    // -------------------------------------------------- synchronous belts
    e(
        SYNC_BELTS,
        "Belt",
        "",
        "",
        "The tooth profile; HTD round teeth 3M … 14M or the inch series MXL … XH. It sets the pitch, the teeth and the belt's strength.",
        "3M, 5M small drives; 8M, 14M power drives; XL, L, H older machines.",
        "—",
        "—",
    ),
    e(
        SYNC_BELTS,
        "Belt Width",
        "b",
        "mm",
        "The belt's width (a standard width of the profile); the pulleys are 2 mm wider.",
        "The profile's list (5M: 9, 15, 25 mm).",
        "Too narrow: the teeth shear (Width Needed shows the least).",
        "—",
    ),
    e(
        SYNC_BELTS,
        "Belt Teeth",
        "zb",
        "",
        "The belt's number of teeth (0: the nearest to the drawn drive); its length is zb × pitch.",
        "A length of the maker's list.",
        "—",
        "—",
    ),
    e(
        SYNC_BELTS,
        "Type of Calculation",
        "",
        "",
        "Strength Check checks the given width against the load; Design Belt Width finds the narrowest width that carries it.",
        "—",
        "—",
        "—",
    ),
    e(
        SYNC_BELTS,
        "Tension Factor",
        "f",
        "",
        "The installation tension; the slack side keeps (f − 1) × the effective pull, so the teeth do not jump.",
        "1.1–1.3 (slack side 10–30 % of the pull).",
        "Below 1.1: the belt may jump teeth under load.",
        "Above 1.3: bearing loads and belt wear grow.",
    ),
    e(
        SYNC_BELTS,
        "Allowed Pull per Width (N/mm)",
        "Fa",
        "N/mm",
        "The pull one mm of the belt's width carries with six or more teeth in mesh (the maker's rating at the speed).",
        "Typical: 3M 5, 5M 10, 8M 20, 14M 40 N/mm; the maker's tables depend on speed and pulley.",
        "Too low: a wider belt than needed.",
        "Too high: teeth shear or the belt jumps.",
    ),
    e(
        SYNC_BELTS,
        "Mass per Metre and Width (kg/(m·mm))",
        "q",
        "kg/(m·mm)",
        "The belt's mass per metre and mm of width, for its centrifugal tension.",
        "5M about 0.004.",
        "—",
        "—",
    ),
    // ------------------------------------------------------------ chains
    e(
        CHAINS,
        "Chain",
        "",
        "",
        "The roller chain (ISO 606): B series (European) or A series (ANSI 40 … 120). It sets the pitch, roller, strength and mass.",
        "08B (½ in) small drives; 12B–16B machines; larger for heavy loads.",
        "—",
        "Long pitches run rough at speed (Machinery's Handbook: the impact grows with the pitch squared).",
    ),
    e(
        CHAINS,
        "Number of Chain Strands",
        "",
        "",
        "Simplex, duplex or triplex: the strands share the load.",
        "1; 2–3 for more power without a longer pitch.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Chain Links",
        "",
        "",
        "How the number of links is rounded (Even Only needs no offset link; Odd or Even; Custom is typed).",
        "Even Only: an odd number needs an offset link, which weakens the chain.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Number of Chain Links",
        "X",
        "",
        "The chain's links when Chain Links is Custom; the second sprocket slides to fit them.",
        "An even number.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Efficiency",
        "η",
        "",
        "The power the chain delivers over what it takes.",
        "0.97–0.99 (0.98 usual).",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Required Service Life (h)",
        "",
        "h",
        "The life the drive should reach (Inventor rates wear with it; no free source gives that rating, so it is not used yet).",
        "15 000 h.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Maximum Chain Elongation",
        "",
        "",
        "The stretch by wear the drive allows, as a fraction (not used yet).",
        "0.02–0.03.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Environment",
        "",
        "",
        "Clean or soiled (abrasive dust) surroundings (not used yet).",
        "Clean indoors.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Lubrication",
        "",
        "",
        "How the chain is oiled (not used yet).",
        "Drip or bath at moderate speeds.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Custom Chain Properties",
        "",
        "",
        "When on, the tensile strength and mass below are typed (the maker's); when off, the ISO 606 values are used.",
        "On with a catalogue at hand.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Tensile Strength (kN)",
        "Fu",
        "kN",
        "One strand's minimum breaking load.",
        "ISO 606: 08B 18, 12B 29, 16B 60 kN.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Specific Mass (kg/m)",
        "q",
        "kg/m",
        "One strand's mass per metre, for the centrifugal force q·v².",
        "08B 0.70, 16B 2.7 kg/m.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Static Safety Factor (minimum)",
        "SS min",
        "",
        "The least breaking load over the greatest span tension accepted.",
        "7–10; Machinery's Handbook keeps the working pull a small fraction (about a tenth) of the strength, less still under shocks.",
        "Too low: the chain may break under a shock.",
        "Too high: a heavier chain than needed.",
    ),
    e(
        CHAINS,
        "Limit Chain Bearing Area Pressure",
        "",
        "",
        "When on, the pins' bearing pressure is checked against the permissible value; when off, it is only shown.",
        "On.",
        "—",
        "—",
    ),
    e(
        CHAINS,
        "Permissible Pressure (MPa)",
        "p allow",
        "MPa",
        "The pressure the pins may bear on their projected area (pin diameter × bush length).",
        "About 6.9 MPa (1000 lb/in², Machinery's Handbook); 14–20 MPa at slow speeds.",
        "—",
        "Fast wear and stretch.",
    ),
];

/// The results.
pub const RESULTS: &[Entry] = &[
    e(
        ANY,
        "Datum Length",
        "Ld",
        "mm",
        "The belt's length on its datum line after pulley 2 slid to a standard length.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Belt Length",
        "L",
        "mm",
        "The synchronous belt's pitch length and its teeth.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Chain Length",
        "L",
        "mm",
        "The chain's length and its links.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Center Distance",
        "C",
        "mm",
        "The axes' distance after the length was met.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Pitch Diameter",
        "d",
        "mm",
        "The circle the belt's pitch line or the chain's pins run on.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Arc of Contact",
        "θ",
        "°",
        "How far round the pulley the belt lies.",
        "At least 120° on a driving or driven pulley.",
        "Below 120°: little grip, few teeth in mesh.",
        "—",
    ),
    e(
        ANY,
        "Transmission Ratio",
        "i",
        "",
        "Driver's speed over the driven pulley's.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Belt Speed",
        "v",
        "m/s",
        "The belt's speed on the driver's pitch circle.",
        "V-belts up to 30 m/s.",
        "—",
        "Centrifugal tension takes the grip.",
    ),
    e(
        ANY,
        "Effective Pull",
        "Fp",
        "N",
        "The force the belt or chain transmits: P·Ks / v.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Centrifugal Tension",
        "z",
        "N",
        "The tension the belt's own mass adds going round: q·v².",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Pull per Belt",
        "f",
        "N",
        "What one belt can pull on the point of slipping on the weakest pulley.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Tight Side Tension",
        "t1",
        "N",
        "The tension of the span running onto the driver.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Slack Side Tension",
        "t2",
        "N",
        "The tension of the span leaving the driver.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Installation Tension",
        "t0",
        "N",
        "The tension each span is set to at rest (the mean of t1 and t2, Kimball and Barr's rough rule).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Shaft Load",
        "Fr",
        "N",
        "The force of both spans on the driver's shaft (all belts).",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Belts Needed",
        "z",
        "",
        "The belts the load needs.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Safety",
        "S",
        "",
        "What the drive can carry over the load (1 or more passes).",
        "1.0 or more.",
        "Below 1: the belt slips or shears.",
        "—",
    ),
    e(
        ANY,
        "Teeth in Mesh (fewest)",
        "ze",
        "",
        "Whole teeth in mesh on the pulley with the fewest.",
        "6 or more.",
        "Below 6: the allowed pull falls in proportion and teeth may jump.",
        "—",
    ),
    e(
        ANY,
        "Width Needed",
        "b min",
        "mm",
        "The narrowest belt that carries the load.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Chain Speed",
        "v",
        "m/s",
        "The chain's mean speed: z1·p·n1 / 60.",
        "Up to about 15 m/s with good lubrication.",
        "—",
        "—",
    ),
    e(
        ANY,
        "Design Power",
        "PD",
        "kW",
        "The power the chain is sized for: P·Ks.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Centrifugal Force",
        "Fc",
        "N",
        "The tension the chain's mass adds: q·v².",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Maximum Tension",
        "Fmax",
        "N",
        "The tight span's tension: Fp + Fc.",
        "—",
        "—",
        "—",
    ),
    e(
        ANY,
        "Static Safety Factor",
        "SS",
        "",
        "Breaking load of all strands over the greatest tension.",
        "7 or more.",
        "Below the minimum: a larger chain or more strands.",
        "—",
    ),
    e(
        ANY,
        "Bearing Pressure",
        "p",
        "MPa",
        "The pull over the pins' projected area.",
        "Up to about 6.9 MPa.",
        "—",
        "Fast wear.",
    ),
    e(
        ANY,
        "Chordal Speed Variation",
        "Δv/v",
        "%",
        "How much the chain's speed pulses as each link climbs onto the smallest sprocket (it runs as a polygon).",
        "Below 2 % with 17 or more teeth.",
        "—",
        "Vibration and noise.",
    ),
];

/// The formulas.
pub const FORMULAS: &[Formula] = &[
    f(
        ANY,
        "Datum Length",
        "L = Σ spans + Σ r·θ; two pulleys: 2C·cos φ + π(D + d)/2 + φ(D − d), sin φ = (D − d)/(2C)",
        "C centre distance, D, d diameters, θ arcs of contact",
        MHB,
        "Open belts; no allowance for the belt's thickness off its pitch line.",
    ),
    f(
        ANY,
        "Belt Length",
        "L = zb·p",
        "zb belt teeth, p pitch",
        GEOM,
        "—",
    ),
    f(
        ANY,
        "Chain Length",
        "X = Σ spans / p + Σ z·θ / 2π; two sprockets ≈ 2C/p + (z1 + z2)/2 + ((z2 − z1)/2π)²·p/C",
        "X links, p pitch, C centre distance, z teeth",
        MH,
        "The length is rounded to whole (even) links and the second sprocket moved to fit.",
    ),
    f(
        ANY,
        "Pitch Diameter",
        "belts: d = z·p / π; chains: d = p / sin(180° / z)",
        "z teeth, p pitch",
        MH,
        "V-belts: the datum diameter itself.",
    ),
    f(
        ANY,
        "Arc of Contact",
        "θ = angle between the two spans' normals at the pulley",
        "",
        GEOM,
        "—",
    ),
    f(
        ANY,
        "Effective Pull",
        "Fp = P·Ks / v",
        "P power, Ks service factor, v belt or chain speed",
        MH,
        "The chain pull of Machinery's Handbook (C = 33 000 H / V in its units).",
    ),
    f(
        ANY,
        "Centrifugal Tension",
        "z = q·v²",
        "q mass per metre, v speed",
        KB,
        "§131: it adds to both spans and takes from the grip.",
    ),
    f(
        ANY,
        "Pull per Belt",
        "f = (t1 − z)·(1 − e^(−μ'θ)), μ' = μ / sin(θg / 2)",
        "t1 allowed tension, μ friction, θg groove angle, θ arc of contact",
        KB,
        "§131 eq. 8, §140 Table XX; on the pulley with the smallest μ'θ.",
    ),
    f(
        ANY,
        "Tight Side Tension",
        "V-belts: t1 = z + Fp·e^(μ'θ) / (e^(μ'θ) − 1); synchronous: t1 = t2 + Fp",
        "",
        KB,
        "On the point of slipping (§131 eq. 6).",
    ),
    f(
        ANY,
        "Slack Side Tension",
        "V-belts: t2 = t1 − Fp; synchronous: t2 = (f − 1)·Fp + z",
        "f tension factor",
        KB,
        "—",
    ),
    f(
        ANY,
        "Installation Tension",
        "t0 = (t1 + t2) / 2",
        "",
        KB,
        "§131: a rough rule; the sum grows when driving.",
    ),
    f(
        ANY,
        "Belts Needed",
        "z = ⌈Fp / f⌉",
        "",
        KB,
        "Belts share the load evenly (in practice not quite).",
    ),
    f(
        ANY,
        "Teeth in Mesh (fewest)",
        "ze = ⌊z·θ / 2π⌋",
        "",
        GEOM,
        "Below 6 the allowed pull is reduced in proportion (ours).",
    ),
    f(
        ANY,
        "Width Needed",
        "b = Fp / (Fa·ke − q·v²)",
        "Fa allowed pull per mm, ke = min(ze, 6) / 6",
        GEOM,
        "The maker's rating method may differ.",
    ),
    f(
        ANY,
        "Static Safety Factor",
        "SS = n·Fu / (Fp + q·n·v²)",
        "n strands, Fu strength of one strand",
        MH,
        "Static only; dynamic and wear ratings are not in a free source.",
    ),
    f(
        ANY,
        "Bearing Pressure",
        "p = Fp / (d2·b2·n)",
        "d2 pin diameter, b2 bush length, n strands",
        MH,
        "Machinery's Handbook: about 1000 lb/in² (6.9 MPa).",
    ),
    f(
        ANY,
        "Chordal Speed Variation",
        "Δv/v = 1 − cos(180° / z)",
        "z teeth of the smallest sprocket",
        GEOM,
        "—",
    ),
];

/// The calculation's assumptions and limits.
pub fn method(generator: &str) -> &'static str {
    match generator {
        V_BELTS => {
            "Friction drive on the point of slipping (Kimball and Barr §131: Euler's ratio of the tensions with the belt's \
             centrifugal tension; §140: the groove's wedge raises the friction to μ / sin(θg/2)). The pulley with the least \
             grip decides. Belt life, bending stress and the makers' power ratings are not computed: the allowed tension per \
             belt stands for them."
        }
        SYNC_BELTS => {
            "Toothed belts carry the pull by their teeth: the allowed pull per width (the maker's rating) reduced when fewer \
             than six teeth are in mesh; the installation tension keeps the slack side at (f − 1) of the pull. Tooth \
             shapes of the pulleys are schematic in the model."
        }
        CHAINS => {
            "Machinery's Handbook (1924): sprocket diameters, the chain's length in links, the chain pull P / v kept a \
             small fraction of the breaking load and the pins' bearing pressure under about 1000 lb/in². Wear life, \
             lubrication and the makers' power ratings are not in a free source and are not computed."
        }
        _ => "",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique_and_every_formula_has_a_result() {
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
        for f in FORMULAS {
            assert!(
                find(RESULTS, V_BELTS, f.id).is_some(),
                "formula of no result: {}",
                f.id
            );
        }
        for g in [V_BELTS, SYNC_BELTS, CHAINS] {
            assert!(!method(g).is_empty());
            assert!(super::super::explain::input(g, "Service Factor").is_some());
        }
        assert!(find(INPUTS, "design.key", "Service Factor").is_none());
    }
}
