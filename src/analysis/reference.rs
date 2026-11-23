//! Reference cases of the beam solver (`tests/data/frame_reference/*.json`):
//! each a small model with outputs known from elsewhere (closed-form beam
//! theory, another solver's run of the same model, Inventor's results for
//! the same model), the tolerance of each and why. [`run`] solves a case and
//! compares; `tests/frame_reference.rs` fails beyond a tolerance, and a Frame
//! Analysis report names the cases that pass ([`passing`]).

use serde::Deserialize;
use std::collections::BTreeMap;

use super::beam::{Beam, BeamMaterial, BeamSection, Dofs, Load, Model, Real, V3};

/// The cases built into the program.
const CASES: &[&str] = &[
    include_str!("../../tests/data/frame_reference/cantilever_end_load.json"),
    include_str!("../../tests/data/frame_reference/cantilever_uniform_load.json"),
    include_str!("../../tests/data/frame_reference/simply_supported_point_load.json"),
    include_str!("../../tests/data/frame_reference/simply_supported_uniform_load.json"),
    include_str!("../../tests/data/frame_reference/fixed_fixed_uniform_load.json"),
    include_str!("../../tests/data/frame_reference/fixed_fixed_point_load.json"),
    include_str!("../../tests/data/frame_reference/propped_cantilever_uniform_load.json"),
    include_str!("../../tests/data/frame_reference/portal_frame_horizontal_load.json"),
    include_str!("../../tests/data/frame_reference/two_bar_truss.json"),
    include_str!("../../tests/data/frame_reference/tube_torsion.json"),
    include_str!("../../tests/data/frame_reference/cantilever_natural_frequencies.json"),
    include_str!("../../tests/data/frame_reference/simply_supported_natural_frequencies.json"),
    include_str!("../../tests/data/frame_reference/space_l_frame.json"),
    include_str!("../../tests/data/frame_reference/space_table_frame.json"),
    include_str!("../../tests/data/frame_reference/space_tripod.json"),
];

/// A reference case.
#[derive(Clone, Debug, Deserialize)]
pub struct Case {
    /// Its name.
    pub id: String,
    /// Where the expected values come from.
    pub source: String,
    nodes: Vec<[Real; 3]>,
    beams: Vec<CaseBeam>,
    sections: BTreeMap<String, BeamSection>,
    materials: BTreeMap<String, BeamMaterial>,
    supports: Vec<Support>,
    #[serde(default)]
    loads: Vec<CaseLoad>,
    /// Natural modes wanted (a modal case).
    #[serde(default)]
    modes: Option<usize>,
    /// The outputs compared.
    pub expected: Vec<Expected>,
}

#[derive(Clone, Debug, Deserialize)]
struct CaseBeam {
    start: usize,
    end: usize,
    u: [Real; 3],
    section: String,
    material: String,
    #[serde(default)]
    release_start: Dofs,
    #[serde(default)]
    release_end: Dofs,
}

#[derive(Clone, Debug, Deserialize)]
struct Support {
    node: usize,
    hold: Dofs,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(untagged)]
enum CaseLoad {
    Uniform {
        beam: usize,
        from: Real,
        to: Real,
        q: [Real; 3],
    },
    Node {
        node: usize,
        #[serde(default)]
        force: [Real; 3],
        #[serde(default)]
        moment: [Real; 3],
    },
}

/// One expected output.
#[derive(Clone, Debug, Deserialize)]
pub struct Expected {
    /// `displacement` (node, dof), `reaction` / `reaction_moment` (support,
    /// dof), `max_abs` (beam, quantity), `station` (beam, s, quantity),
    /// `frequency` (mode).
    pub output: String,
    /// The value.
    pub value: Real,
    /// Its unit.
    pub unit: String,
    /// Relative tolerance (absolute when the value is 0).
    pub tolerance: Real,
    /// Why that tolerance.
    pub why: String,
    #[serde(default)]
    node: Option<usize>,
    #[serde(default)]
    support: Option<usize>,
    #[serde(default)]
    dof: Option<usize>,
    #[serde(default)]
    beam: Option<usize>,
    #[serde(default)]
    s: Option<Real>,
    #[serde(default)]
    quantity: Option<String>,
    #[serde(default)]
    mode: Option<usize>,
}

impl Expected {
    /// What it is, for a table.
    pub fn label(&self) -> String {
        let mut t = self.output.clone();
        for (k, v) in [
            ("node", self.node),
            ("support", self.support),
            ("dof", self.dof),
            ("beam", self.beam),
            ("mode", self.mode),
        ] {
            if let Some(v) = v {
                t.push_str(&format!(" {k} {v}"));
            }
        }
        if let Some(q) = &self.quantity {
            t.push_str(&format!(" {q}"));
        }
        if let Some(s) = self.s {
            t.push_str(&format!(" at {s}"));
        }
        t
    }
}

/// One output of a case compared.
#[derive(Clone, Debug)]
pub struct Check {
    /// What.
    pub label: String,
    /// The unit.
    pub unit: String,
    /// Expected.
    pub expected: Real,
    /// Ours.
    pub ours: Real,
    /// Difference, % of the expected value (absolute for 0).
    pub diff: Real,
    /// Within the tolerance.
    pub ok: bool,
}

/// Every built-in case.
pub fn cases() -> Result<Vec<Case>, String> {
    CASES
        .iter()
        .map(|t| serde_json::from_str(t).map_err(|e| e.to_string()))
        .collect()
}

impl Case {
    fn model(&self) -> Result<Model, String> {
        let v = |a: &[Real; 3]| V3::new(a[0], a[1], a[2]);
        let mut beams = Vec::new();
        for b in &self.beams {
            beams.push(Beam {
                start: b.start,
                end: b.end,
                u: v(&b.u),
                section: *self
                    .sections
                    .get(&b.section)
                    .ok_or(format!("no section {}", b.section))?,
                material: *self
                    .materials
                    .get(&b.material)
                    .ok_or(format!("no material {}", b.material))?,
                release_start: b.release_start,
                release_end: b.release_end,
            });
        }
        Ok(Model {
            nodes: self.nodes.iter().map(v).collect(),
            beams,
            held: self.supports.iter().map(|s| (s.node, s.hold)).collect(),
            loads: self
                .loads
                .iter()
                .map(|l| match l {
                    CaseLoad::Uniform { beam, from, to, q } => Load::Uniform {
                        beam: *beam,
                        from: *from,
                        to: *to,
                        q: v(q),
                    },
                    CaseLoad::Node {
                        node,
                        force,
                        moment,
                    } => Load::Node {
                        node: *node,
                        force: v(force),
                        moment: v(moment),
                    },
                })
                .collect(),
            ..Default::default()
        })
    }
}

/// Solves a case and compares each expected output.
pub fn run(case: &Case) -> Result<Vec<Check>, String> {
    let m = case.model()?;
    let mut out = Vec::new();
    let freq = match case.modes {
        Some(n) => Some(m.solve_modes(n, MODAL_PIECES)?),
        None => None,
    };
    let stat = if freq.is_none() {
        Some(m.solve_static(POINTS)?)
    } else {
        None
    };
    for e in &case.expected {
        let missing = || format!("{}: {} cannot be read", case.id, e.label());
        let ours = match (e.output.as_str(), &stat, &freq) {
            ("displacement", Some(s), _) => s
                .nodes
                .get(e.node.ok_or_else(missing)?)
                .ok_or_else(missing)?[e.dof.ok_or_else(missing)?],
            ("reaction", Some(s), _) => s
                .reactions
                .get(e.support.ok_or_else(missing)?)
                .ok_or_else(missing)?[e.dof.ok_or_else(missing)?],
            ("reaction_moment", Some(s), _) => s
                .reactions
                .get(e.support.ok_or_else(missing)?)
                .ok_or_else(missing)?[e.dof.ok_or_else(missing)?]
            .abs(),
            ("max_abs", Some(s), _) => {
                let b = e.beam.ok_or_else(missing)?;
                let q = e.quantity.as_deref().ok_or_else(missing)?;
                let sec = &m.beams.get(b).ok_or_else(missing)?.section;
                s.beams[b]
                    .iter()
                    .map(|st| read(st, q, sec).map(Real::abs))
                    .collect::<Option<Vec<_>>>()
                    .ok_or_else(missing)?
                    .into_iter()
                    .fold(0.0, Real::max)
            }
            ("station", Some(s), _) => {
                let b = e.beam.ok_or_else(missing)?;
                let at = e.s.ok_or_else(missing)?;
                let q = e.quantity.as_deref().ok_or_else(missing)?;
                let sec = &m.beams.get(b).ok_or_else(missing)?.section;
                let st = s.beams[b]
                    .iter()
                    .min_by(|a, c| (a.s - at).abs().total_cmp(&(c.s - at).abs()))
                    .ok_or_else(missing)?;
                read(st, q, sec).ok_or_else(missing)?.abs()
            }
            ("frequency", _, Some(f)) => f.get(e.mode.ok_or_else(missing)?).ok_or_else(missing)?.hz,
            _ => return Err(missing()),
        };
        let (diff, ok) = if e.value == 0.0 {
            (ours.abs(), ours.abs() <= e.tolerance)
        } else {
            let d = (ours - e.value) / e.value.abs();
            (d * 100.0, d.abs() <= e.tolerance)
        };
        out.push(Check {
            label: e.label(),
            unit: e.unit.clone(),
            expected: e.value,
            ours,
            diff,
            ok,
        });
    }
    Ok(out)
}

/// A station's value by name.
fn read(st: &super::beam::Station, q: &str, c: &BeamSection) -> Option<Real> {
    Some(match q {
        "fu" => st.fu,
        "fv" => st.fv,
        "n" => st.n,
        "mu" => st.mu,
        "mv" => st.mv,
        "t" => st.t,
        "t_stress" => st.t_t(c),
        "s_max" => st.s_max(c),
        _ => return None,
    })
}

/// The ids of the cases whose every output is within its tolerance (solved
/// once per run of the program).
pub fn passing() -> &'static [String] {
    static PASS: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    PASS.get_or_init(|| {
        cases()
            .unwrap_or_default()
            .iter()
            .filter(|c| run(c).is_ok_and(|r| r.iter().all(|x| x.ok)))
            .map(|c| c.id.clone())
            .collect()
    })
}

/// "Checked against: …" for a Frame Analysis report: how many reference
/// cases pass and where their values come from.
pub fn summary() -> Option<String> {
    let all = cases().ok()?;
    let pass = passing();
    let mut sources: Vec<&str> = Vec::new();
    for c in all.iter().filter(|c| pass.contains(&c.id)) {
        let s = if c.source.starts_with("CalculiX") {
            "CalculiX runs of the same frames"
        } else if c.source.starts_with("Inventor") {
            "Inventor's results for the same model"
        } else {
            "closed-form beam theory"
        };
        if !sources.contains(&s) {
            sources.push(s);
        }
    }
    let mut t = format!(
        "Checked against: {} of {} reference cases pass ({})",
        pass.len(),
        all.len(),
        sources.join("; ")
    );
    if !all.iter().any(|c| c.source.starts_with("Inventor")) {
        t.push_str("; Inventor's results for the same models pending");
    }
    Some(t)
}

/// Result stations per beam of a static case.
const POINTS: usize = 21;

/// Elements per beam of a modal case.
const MODAL_PIECES: usize = 16;
