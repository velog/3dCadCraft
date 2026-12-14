//! Explanations of the Beam and Column Calculator (spec
//! 6.2-design-calculators §3.6, §3.12): every input and result, the
//! formulas with their sources ([`super::beam_column`] has the derivations).
//! A support's reaction rows (`Support 2 Reaction`) share one explanation.

use super::explain::{Entry, Formula};

/// Beam and Column Calculator.
pub const BEAM: &str = "design.beam_column";

/// `Support 2 Reaction` → `Support Reaction`.
pub fn normalise(id: &str) -> std::borrow::Cow<'_, str> {
    let mut w = id.split(' ');
    if let (Some("Support"), Some(n), Some(rest)) = (w.next(), w.next(), w.next())
        && n.chars().all(|c| c.is_ascii_digit())
    {
        let tail: Vec<&str> = std::iter::once(rest).chain(w).collect();
        return format!("Support {}", tail.join(" ")).into();
    }
    id.into()
}

/// The entry of `id` in `list` (None: another generator).
pub fn find(list: &'static [Entry], generator: &str, id: &str) -> Option<&'static Entry> {
    if generator != BEAM {
        return None;
    }
    let id = normalise(id);
    list.iter().find(|e| e.id == id)
}

/// The formula of result `id`.
pub fn formula(generator: &str, id: &str) -> Option<&'static Formula> {
    if generator != BEAM {
        return None;
    }
    let id = normalise(id);
    FORMULAS.iter().find(|f| f.id == id)
}

/// Every formula of `generator`.
pub fn formulas_of(generator: &str) -> impl Iterator<Item = &'static Formula> + '_ {
    FORMULAS.iter().filter(move |_| generator == BEAM)
}

/// The method in one line.
pub const METHOD: &str = "A straight bar of one section on any number of supports, solved by the Euler–Bernoulli beam \
     solver of Frame Analysis (shear deflection left out); stresses of classical strength of materials, the reduced \
     stress by the distortion-energy (HMH) or maximum-shear (Tresca–Guest) criterion. The column by Euler's formula, \
     J. B. Johnson's parabola below the slenderness where it meets Euler's curve, Rankine's formula with Ritter's \
     rational constant, and pure pressure.";

const MERRIMAN: &str = "M. Merriman, Mechanics of Materials, 10th ed. (1905)";
const SLOCUM: &str =
    "S. E. Slocum, E. L. Hancock, Text-Book on the Strength of Materials (1911), §91";
const RP1123: &str = "S. H. Loewenthal, Design of Power-Transmitting Shafts, NASA RP-1123 (1984)";
const SOLVER: &str = "the linear beam solver of Frame Analysis (analysis::beam), Euler–Bernoulli";

#[allow(clippy::too_many_arguments)]
const fn e(
    id: &'static str,
    symbol: &'static str,
    unit: &'static str,
    what: &'static str,
    typical: &'static str,
    low: &'static str,
    high: &'static str,
) -> Entry {
    Entry {
        generator: BEAM,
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
    id: &'static str,
    formula: &'static str,
    symbols: &'static str,
    source: &'static str,
    limits: &'static str,
) -> Formula {
    Formula {
        generator: BEAM,
        id,
        formula,
        symbols,
        source,
        limits,
    }
}

/// Every input.
pub const INPUTS: &[Entry] = &[
    e(
        "Section",
        "",
        "",
        "Where the section comes from: a size of the section library (a picked frame member sets it), or a shape typed by its sizes.",
        "Library for rolled and hollow sections; a typed shape for a plate or a bar of your own.",
        "—",
        "—",
    ),
    e(
        "Standard",
        "",
        "",
        "The standard of the library's sections (EN, ANSI, others).",
        "—",
        "—",
        "—",
    ),
    e(
        "Family",
        "",
        "",
        "The section family (square hollow section, IPE beam, flat bar…).",
        "—",
        "—",
        "—",
    ),
    e(
        "Size",
        "",
        "",
        "The family's size; its area, moments of inertia and section moduli come from its outline.",
        "—",
        "—",
        "—",
    ),
    e(
        "Height",
        "h",
        "mm",
        "A typed section's height (a round one's diameter); it stands vertical.",
        "—",
        "Low: little stiffness and strength against vertical loads.",
        "—",
    ),
    e(
        "Width",
        "b",
        "mm",
        "A typed section's width (horizontal).",
        "—",
        "—",
        "—",
    ),
    e(
        "Wall Thickness",
        "t",
        "mm",
        "A tube's wall, or an I-section's web.",
        "—",
        "Thin: walls may buckle locally (not checked).",
        "—",
    ),
    e(
        "Flange Thickness",
        "tf",
        "mm",
        "An I-section's flanges.",
        "—",
        "—",
        "—",
    ),
    e(
        "Flip Section",
        "",
        "",
        "Turns the section a quarter turn: its height lies horizontal, Ix and Iy swap.",
        "Off for a beam standing upright (its strong axis against vertical loads).",
        "—",
        "—",
    ),
    e(
        "Beam Length",
        "L",
        "mm",
        "The bar's length; a picked frame member gives it. Supports and loads are placed along it from its start.",
        "—",
        "—",
        "Long: deflection grows with L³ (a point load), L⁴ (a uniform one).",
    ),
    e(
        "Material",
        "",
        "",
        "A material of the library; it fills the four values below (they stay editable).",
        "—",
        "—",
        "—",
    ),
    e(
        "Young's Modulus",
        "E",
        "MPa",
        "Stiffness of the material: deflections and the buckling load are proportional to 1 / E and E.",
        "Steel 210 000, aluminium 69 000, stainless 193 000 MPa.",
        "—",
        "—",
    ),
    e(
        "Shear Modulus",
        "G",
        "MPa",
        "Stiffness against twist: the angle of twist follows from it.",
        "E / (2 (1 + ν)), about 0.38 E for metals.",
        "—",
        "—",
    ),
    e(
        "Density",
        "ρ",
        "kg/m³",
        "The material's density: the bar's mass and, with Use Density, its own weight as a load.",
        "Steel 7850, aluminium 2700 kg/m³.",
        "—",
        "—",
    ),
    e(
        "Yield Strength",
        "σy",
        "MPa",
        "The stress where the material starts to yield: the beam's reduced stress and the column's short-column limit are held to it.",
        "S235: 235 MPa, S355: 355 MPa, 6061-T6: 276 MPa.",
        "—",
        "—",
    ),
    e(
        "Calculation",
        "",
        "",
        "What is checked: the bar as a beam (loads across it on supports), as a column (an axial load that may buckle it), or both.",
        "—",
        "—",
        "—",
    ),
    e(
        "Use Density",
        "",
        "",
        "The bar's own weight acts as a uniform load downwards (ρ g A).",
        "On, unless the loads already include it.",
        "—",
        "—",
    ),
    e(
        "Use Shear Displacement Ratio",
        "",
        "",
        "Adds the deflection by shear to that by bending (short, deep beams). Not calculated yet.",
        "Off for slender beams (L / h above about 10).",
        "—",
        "—",
    ),
    e(
        "Shear Displacement Ratio",
        "κ",
        "",
        "How unevenly shear spreads over the section (1.18 for a round, 1.2 for a rectangle). Not used yet.",
        "1.18 … 1.2",
        "—",
        "—",
    ),
    e(
        "Number of Beam Divisions",
        "",
        "",
        "Stations along the beam for the results and the graphs; the values are exact at every station whatever their number.",
        "100 … 500",
        "Few: the graphs are coarse.",
        "—",
    ),
    e(
        "Mode of Reduced Stress",
        "",
        "",
        "How bending, tension, shear and torsion are joined into one stress: HMH (distortion energy) or Tresca-Guest (maximum shear).",
        "HMH for ductile metals; Tresca-Guest is a little more cautious.",
        "—",
        "—",
    ),
    e(
        "Safety Factor",
        "k",
        "",
        "The beam's reduced stress must stay below σy / k.",
        "1.5 … 3 for static loads.",
        "Low: little margin for loads you did not foresee.",
        "High: a heavier beam than needed.",
    ),
    e(
        "Axial Load",
        "F",
        "N",
        "The largest compressive force along the column.",
        "—",
        "—",
        "—",
    ),
    e(
        "End Conditions",
        "",
        "",
        "How the column's ends are held; it sets the coefficient below.",
        "Both ends pinned when unsure: the safe choice for most frames.",
        "—",
        "—",
    ),
    e(
        "Coefficient for End Conditions",
        "n",
        "",
        "Multiplies Euler's load π² E I / L² (1/4 fixed and free, 1 both pinned, 2.05 fixed and pinned, 4 both fixed); the effective length is L / √n.",
        "Real ends are seldom quite fixed: values below the theoretical ones are safer.",
        "—",
        "High: the column is taken as stronger than it may be.",
    ),
    e(
        "Required Safety Factor",
        "ks",
        "",
        "The column's critical force must be at least this many times the load.",
        "2 … 10 (higher for slender columns, whose buckling gives no warning).",
        "—",
        "—",
    ),
    // The list of loads and supports.
    e(
        "Loads and Supports",
        "",
        "",
        "The supports and the loads along the beam, each at its distance from the start. Add them with the buttons; a row's values are edited in place.",
        "Two supports (or one restraint) at least.",
        "—",
        "—",
    ),
    e(
        "Support",
        "",
        "",
        "Fixed Support holds the beam across and along it (it takes the axial load), Free Support only across (it slides), Restraint clamps it (no turn either).",
        "One Fixed and one Free for a simply supported beam; one Restraint for a cantilever.",
        "—",
        "—",
    ),
    e(
        "Position",
        "x",
        "mm",
        "The distance from the beam's start.",
        "—",
        "—",
        "—",
    ),
    e(
        "Angle",
        "φ",
        "°",
        "The direction across the beam, in the section's plane from the horizontal: 90° up, 270° down.",
        "270° for weight; 0° or 180° for a sideways load.",
        "—",
        "—",
    ),
    e(
        "Load",
        "",
        "",
        "The load's size: N for a force, N/mm for a continuous load, N·mm for a moment or torque.",
        "—",
        "—",
        "—",
    ),
    e(
        "End",
        "x2",
        "mm",
        "Where a continuous load ends.",
        "—",
        "—",
        "—",
    ),
];

/// Every result.
pub const RESULTS: &[Entry] = &[
    e(
        "Section",
        "",
        "",
        "The section calculated (library size or typed shape).",
        "—",
        "—",
        "—",
    ),
    e("Area", "A", "mm²", "The section's area.", "—", "—", "—"),
    e(
        "Moment of Inertia Ix",
        "Ix",
        "mm⁴",
        "Second moment about the horizontal axis: stiffness against vertical bending.",
        "—",
        "—",
        "—",
    ),
    e(
        "Moment of Inertia Iy",
        "Iy",
        "mm⁴",
        "Second moment about the vertical axis: stiffness against sideways bending.",
        "—",
        "—",
        "—",
    ),
    e(
        "Section Modulus Wx",
        "Wx",
        "mm³",
        "Ix over the farthest fibre: the bending stress is M / Wx.",
        "—",
        "—",
        "—",
    ),
    e(
        "Section Modulus Wy",
        "Wy",
        "mm³",
        "Iy over the farthest fibre.",
        "—",
        "—",
        "—",
    ),
    e("Mass", "m", "kg", "The bar's mass (A L ρ).", "—", "—", "—"),
    e(
        "Support Reaction",
        "R",
        "N",
        "The force (and a restraint's moment) the support gives the beam: vertical, horizontal and along it.",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Shear Force",
        "V",
        "N",
        "The largest shear force along the beam (both planes together).",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Bending Moment",
        "M",
        "N·m",
        "The largest bending moment along the beam and where it is.",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Bending Stress",
        "σb",
        "MPa",
        "The largest stress of bending at the section's farthest fibre.",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Shear Stress",
        "τ",
        "MPa",
        "The largest mean shear stress over the shear area.",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Torsional Stress",
        "τt",
        "MPa",
        "The largest stress of twist.",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Tension Stress",
        "σt",
        "MPa",
        "The largest stress of the axial force (compression negative).",
        "—",
        "—",
        "—",
    ),
    e(
        "Maximum Reduced Stress",
        "σred",
        "MPa",
        "The stresses joined into one by the chosen criterion; held to σy / k.",
        "—",
        "Above σy / k: a larger section, a stronger material or more supports.",
        "—",
    ),
    e(
        "Maximum Deflection",
        "f",
        "mm",
        "The largest displacement across the beam and where it is.",
        "Often held to L / 250 … L / 500 for machine frames.",
        "—",
        "—",
    ),
    e(
        "Beam Safety",
        "k",
        "",
        "Yield strength over the largest reduced stress; checked against the Safety Factor.",
        "—",
        "—",
        "—",
    ),
    e(
        "Slenderness Ratio",
        "λ",
        "",
        "Effective length over the least radius of gyration: L / (r √n).",
        "Below about 30 a column fails by crushing, above the limit by buckling.",
        "—",
        "—",
    ),
    e(
        "Least Radius of Gyration",
        "r",
        "mm",
        "√(Imin / A): how far the section's area lies from its weaker axis.",
        "—",
        "—",
        "—",
    ),
    e(
        "Limit Slenderness",
        "λc",
        "",
        "Where Johnson's parabola meets Euler's curve (σ = σy / 2): above it the column buckles elastically.",
        "—",
        "—",
        "—",
    ),
    e(
        "Compressive Stress",
        "σ",
        "MPa",
        "The axial load over the area.",
        "—",
        "—",
        "—",
    ),
    e(
        "Euler Formula",
        "σE",
        "MPa",
        "Elastic buckling: critical stress, critical force, the largest force at the required safety and the safety.",
        "Valid above the limit slenderness only.",
        "—",
        "—",
    ),
    e(
        "Johnson Formula",
        "σJ",
        "MPa",
        "Buckling of intermediate columns (J. B. Johnson's parabola); Euler's past the limit.",
        "—",
        "—",
        "—",
    ),
    e(
        "Rankine Formula",
        "σR",
        "MPa",
        "Rankine's column formula (for comparison: it joins crushing and buckling in one curve).",
        "—",
        "—",
        "—",
    ),
    e(
        "Pure Pressure",
        "σP",
        "MPa",
        "A short column crushed without buckling: σ = σy.",
        "—",
        "—",
        "—",
    ),
    e(
        "Column Safety",
        "ksc",
        "",
        "Critical force (Johnson below the limit, Euler above) over the load; checked against the Required Safety Factor.",
        "—",
        "Below the required factor: a larger section, a shorter column or firmer ends.",
        "—",
    ),
];

/// The formulas.
pub const FORMULAS: &[Formula] = &[
    f(
        "Support Reaction",
        "Σ F = 0, Σ M = 0, with the beam's bending for more supports than statics fixes",
        "R reactions",
        SOLVER,
        "Linear, small deflections.",
    ),
    f(
        "Maximum Bending Moment",
        "M(x) from the statics of the beam up to x",
        "M bending moment",
        SOLVER,
        "—",
    ),
    f(
        "Maximum Bending Stress",
        "σb = |Mv| / Wx + |Mh| / Wy  (round: √(Mv² + Mh²) / W)",
        "Mv, Mh moments in the vertical and horizontal planes",
        MERRIMAN,
        "Chapter V, the flexure formula; elastic range.",
    ),
    f(
        "Maximum Shear Stress",
        "τ = √((Vv / Av)² + (Vh / Ah)²)",
        "V shear forces, A shear areas",
        MERRIMAN,
        "A mean value: the peak in a web or at a round's axis is higher.",
    ),
    f(
        "Maximum Torsional Stress",
        "τt = |T| / Wt",
        "T torque, Wt torsional modulus",
        MERRIMAN,
        "Chapter X; open sections by Saint-Venant's approximation.",
    ),
    f(
        "Maximum Tension Stress",
        "σt = N / A",
        "N axial force",
        MERRIMAN,
        "—",
    ),
    f(
        "Maximum Reduced Stress",
        "HMH: σred = √(σ² + 3 τ²); Tresca-Guest: σred = √(σ² + 4 τ²); σ = σb + |σt|, τ = τ + τt",
        "—",
        RP1123,
        "eq. 5–6 forms; the stresses' peaks are taken at one point (cautious).",
    ),
    f(
        "Maximum Deflection",
        "E I y″ = −M, solved with the supports",
        "y deflection",
        SOLVER,
        "Shear deflection left out.",
    ),
    f(
        "Beam Safety",
        "k = σy / σred,max",
        "—",
        RP1123,
        "Static yield only (no fatigue).",
    ),
    f(
        "Slenderness Ratio",
        "λ = L / (r √n),  r = √(Imin / A)",
        "n coefficient for end conditions",
        MERRIMAN,
        "Art. 77–78.",
    ),
    f(
        "Euler Formula",
        "σE = π² E / λ²,  Fcr = σE A,  Fmax = Fcr / ks,  ksc = Fcr / F",
        "—",
        MERRIMAN,
        "Art. 78, eq. (78)′; elastic buckling, above λc.",
    ),
    f(
        "Johnson Formula",
        "σJ = σy (1 − σy λ² / (4 π² E))  for λ < λc = π √(2 E / σy)",
        "—",
        SLOCUM,
        "The parabola with its vertex at σy, tangent to Euler's curve.",
    ),
    f(
        "Rankine Formula",
        "σR = σy / (1 + σy λ² / (π² E))",
        "—",
        MERRIMAN,
        "Art. 80; the constant φ = σy / (n π² E) is Ritter's (Art. 85).",
    ),
    f(
        "Column Safety",
        "ksc = min(σJ, σy) A / F",
        "—",
        SLOCUM,
        "Straight, centrally loaded column; eccentricity left out.",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entries_are_unique_and_formulas_have_results() {
        for list in [INPUTS, RESULTS] {
            for (i, e) in list.iter().enumerate() {
                assert!(!list[..i].iter().any(|o| o.id == e.id), "{} twice", e.id);
                assert!(!e.what.is_empty() && !e.typical.is_empty(), "{}", e.id);
            }
        }
        for f in FORMULAS {
            assert!(find(RESULTS, BEAM, f.id).is_some(), "{}", f.id);
        }
        assert_eq!(normalise("Support 3 Reaction"), "Support Reaction");
        assert!(find(RESULTS, BEAM, "Support 12 Reaction").is_some());
    }
}
