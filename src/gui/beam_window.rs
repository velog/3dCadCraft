//! Beam and Column Calculator (spec 6.2-design-calculators §3.12): the
//! pages, the bar read from the panel ([`crate::design::beam_column`]), the
//! list of supports and loads, the results of the window and OK: the
//! calculation saved with the assembly (no part is placed). A picked frame
//! member proposes its section, length and material; a material of the list
//! fills its four values; an end condition its coefficient. Checks only warn.

use eframe::egui::{self, RichText};

use super::part_planned::{Page, PartDialog, Planned};
use crate::command::flow::PickKind;
use crate::design::beam_column::{
    BeamInput, BeamResults, BeamStation, ColumnInput, ColumnResults, END_CONDITIONS, Load,
    Material, Reduced, SectionNumbers, Support, SupportKind,
};
use crate::design::explain_beam::BEAM;
use crate::design::record::{Graph, ResultRow, Status};
use crate::part::frame::{Library, Section};

use super::part_planned::Row::{Check, Combo, Head, Note, Num, Radio, Sel};

const MEMBERS: &[PickKind] = &[PickKind::Body];

/// The section types of the Section list.
pub(super) const SECTION_TYPES: &[&str] = &[
    "Library",
    "Rectangle",
    "Round",
    "Rectangular Tube",
    "Round Tube",
    "I-Section",
];

/// The materials offered first (the library's others follow in the GUI).
const MATERIALS: &[&str] = &[
    "Steel S235",
    "Steel S355",
    "Stainless Steel 304",
    "Aluminium 6061-T6",
];

/// The Note row the list of supports and loads takes the place of.
pub(super) const LIST: &str = "Loads and Supports";

const MODEL: &[super::part_planned::Row] = &[
    Sel(
        "member",
        "Frame Member",
        "select the frame member to check (optional: it gives the section, length and material)",
        MEMBERS,
    ),
    Head("Section"),
    Combo("Section", SECTION_TYPES, 0),
    Combo("Standard", &["EN"], 0),
    Combo("Family", &["Square hollow section (EN 10219)"], 0),
    Combo("Size", &["50x50x3"], 7),
    Num("Height", 60.0, " mm"),
    Num("Width", 40.0, " mm"),
    Num("Wall Thickness", 3.0, " mm"),
    Num("Flange Thickness", 5.0, " mm"),
    Check("Flip Section", false),
    Head("Beam"),
    Num("Beam Length", 1000.0, " mm"),
    Combo("Material", MATERIALS, 0),
    Num("Young's Modulus", 210_000.0, " MPa"),
    Num("Shear Modulus", 80_769.0, " MPa"),
    Num("Density", 7850.0, " kg/m³"),
    Num("Yield Strength", 235.0, " MPa"),
    Radio("Calculation", &["Beam", "Column", "Beam and Column"], 2),
];

const BEAM_ROWS: &[super::part_planned::Row] = &[
    Note(LIST),
    Head("Calculation Properties"),
    Check("Use Density", true),
    Check("Use Shear Displacement Ratio", false),
    Num("Shear Displacement Ratio", 1.18, ""),
    Num("Number of Beam Divisions", 200.0, ""),
    Combo("Mode of Reduced Stress", &["HMH", "Tresca-Guest"], 0),
    Num("Safety Factor", 1.5, ""),
];

const END_NAMES: &[&str] = &[
    "Fixed and Free",
    "Both Ends Pinned",
    "Fixed and Pinned",
    "Both Ends Fixed",
];

const COLUMN_ROWS: &[super::part_planned::Row] = &[
    Num("Axial Load", 10_000.0, " N"),
    Combo("End Conditions", END_NAMES, 1),
    Num("Coefficient for End Conditions", 1.0, ""),
    Num("Required Safety Factor", 2.5, ""),
];

/// The calculator's pages (tab 0 Model, 1 Beam, 2 Column).
pub(super) const PAGES: &[Page] = &[
    Page("Model", MODEL),
    Page("Beam", BEAM_ROWS),
    Page("Column", COLUMN_ROWS),
];

/// Options shown without their logic.
pub(super) const ROWS_LATER: &[&str] =
    &["Use Shear Displacement Ratio", "Shear Displacement Ratio"];

/// What the follow-up last saw of the panel (a change of one of these
/// proposes values).
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Seen {
    member: Vec<String>,
    material: usize,
    ends: usize,
}

/// One item of the list (which the picture marks).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    /// A support.
    Support(usize),
    /// A load.
    Load(usize),
}

/// The supports and loads of the panel.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct BeamList {
    /// Supports.
    pub supports: Vec<Support>,
    /// Loads.
    pub loads: Vec<Load>,
    /// The beam length the positions are for (a new length scales them).
    pub length: f64,
    /// The panel as the follow-up last saw it.
    pub seen: Option<Seen>,
    /// The item under the cursor or being edited.
    pub lit: Option<Item>,
}

impl Default for BeamList {
    fn default() -> Self {
        BeamList {
            supports: vec![
                Support {
                    x: 0.0,
                    kind: SupportKind::Fixed,
                },
                Support {
                    x: 1000.0,
                    kind: SupportKind::Free,
                },
            ],
            loads: vec![Load::Force {
                x: 500.0,
                force: 1000.0,
                angle: 270.0,
            }],
            length: 1000.0,
            seen: None,
            lit: None,
        }
    }
}

impl BeamList {
    /// The beam's length became `l`: every position scales with it.
    pub(super) fn follow_length(&mut self, l: f64) {
        if !(l.is_finite() && l > 0.0) || (l - self.length).abs() < 1e-9 {
            return;
        }
        let k = if self.length > 0.0 {
            l / self.length
        } else {
            1.0
        };
        for s in &mut self.supports {
            s.x = (s.x * k).clamp(0.0, l);
        }
        for ld in &mut self.loads {
            *ld.x_mut() = (ld.x() * k).clamp(0.0, l);
            if let Load::Continuous { x1, .. } = ld {
                *x1 = (*x1 * k).clamp(0.0, l);
            }
        }
        self.length = l;
    }

    /// The list as numbers for a saved input (`design::Element::extra`).
    pub(super) fn to_extra(&self) -> std::collections::BTreeMap<String, f64> {
        let mut m = std::collections::BTreeMap::new();
        m.insert("length".into(), self.length);
        for (i, s) in self.supports.iter().enumerate() {
            m.insert(format!("s{i}.x"), s.x);
            let k = SupportKind::ALL
                .iter()
                .position(|k| *k == s.kind)
                .unwrap_or(0);
            m.insert(format!("s{i}.kind"), k as f64);
        }
        for (i, l) in self.loads.iter().enumerate() {
            let (x, x1, v, a) = match *l {
                Load::Force { x, force, angle } => (x, x, force, angle),
                Load::Axial { x, force } => (x, x, force, 0.0),
                Load::Continuous { x0, x1, q, angle } => (x0, x1, q, angle),
                Load::Moment { x, moment, angle } => (x, x, moment, angle),
                Load::Torque { x, torque } => (x, x, torque, 0.0),
            };
            m.insert(format!("l{i}.kind"), l.kind() as f64);
            m.insert(format!("l{i}.x"), x);
            m.insert(format!("l{i}.x1"), x1);
            m.insert(format!("l{i}.v"), v);
            m.insert(format!("l{i}.a"), a);
        }
        m
    }

    /// The list of a saved input (`None`: the input holds none).
    pub(super) fn from_extra(m: &std::collections::BTreeMap<String, f64>) -> Option<BeamList> {
        let length = *m.get("length")?;
        let mut b = BeamList {
            supports: Vec::new(),
            loads: Vec::new(),
            length,
            seen: None,
            lit: None,
        };
        for i in 0.. {
            let (Some(&x), Some(&k)) = (m.get(&format!("s{i}.x")), m.get(&format!("s{i}.kind")))
            else {
                break;
            };
            let kind = SupportKind::ALL
                .get(k as usize)
                .copied()
                .unwrap_or_default();
            b.supports.push(Support { x, kind });
        }
        for i in 0.. {
            let Some(&k) = m.get(&format!("l{i}.kind")) else {
                break;
            };
            let g = |s: &str| m.get(&format!("l{i}.{s}")).copied().unwrap_or(0.0);
            let (x, x1, v, a) = (g("x"), g("x1"), g("v"), g("a"));
            b.loads.push(match k as usize {
                1 => Load::Axial { x, force: v },
                2 => Load::Continuous {
                    x0: x,
                    x1,
                    q: v,
                    angle: a,
                },
                3 => Load::Moment {
                    x,
                    moment: v,
                    angle: a,
                },
                4 => Load::Torque { x, torque: v },
                _ => Load::Force {
                    x,
                    force: v,
                    angle: a,
                },
            });
        }
        Some(b)
    }

    /// Each item as an input line of the report: label and text.
    pub(super) fn input_lines(&self) -> Vec<(String, String)> {
        let mut v = Vec::new();
        for (i, s) in self.supports.iter().enumerate() {
            v.push((
                format!("Support {}", i + 1),
                format!("{} at {} mm", s.kind.label(), fmt(s.x)),
            ));
        }
        for (i, l) in self.loads.iter().enumerate() {
            v.push((format!("Load {}", i + 1), load_text(l)));
        }
        v
    }
}

/// A number without trailing zeros (at most 2 decimals).
fn fmt(v: f64) -> String {
    super::cam_picture::fmt(v)
}

/// A load in words.
pub(super) fn load_text(l: &Load) -> String {
    match *l {
        Load::Force { x, force, angle } => {
            format!("Force {} N at {} mm, {}°", fmt(force), fmt(x), fmt(angle))
        }
        Load::Axial { x, force } => format!("Axial Force {} N at {} mm", fmt(force), fmt(x)),
        Load::Continuous { x0, x1, q, angle } => format!(
            "Continuous Load {} N/mm from {} to {} mm, {}°",
            fmt(q),
            fmt(x0),
            fmt(x1),
            fmt(angle)
        ),
        Load::Moment { x, moment, angle } => format!(
            "Bending Moment {} N·m at {} mm, {}°",
            fmt(moment / 1000.0),
            fmt(x),
            fmt(angle)
        ),
        Load::Torque { x, torque } => {
            format!("Torque {} N·m at {} mm", fmt(torque / 1000.0), fmt(x))
        }
    }
}

/// The panel's values.
pub(super) trait Values {
    /// A number row.
    fn num(&self, tab: usize, label: &str) -> Option<f64>;
    /// A drop-down's or radio row's index.
    fn index(&self, tab: usize, label: &str) -> usize;
    /// A check box.
    fn check(&self, tab: usize, label: &str) -> bool;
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
}

/// Is `d` the Beam and Column Calculator?
pub(super) fn is_beam(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(super::asm_planned::AsmPlanned::BeamColumn)
}

/// What the calculation covers: (beam, column).
pub(super) fn covers(v: &dyn Values) -> (bool, bool) {
    match v.index(0, "Calculation") {
        0 => (true, false),
        1 => (false, true),
        _ => (true, true),
    }
}

/// A beam panel's tab `ti` not calculated is hidden.
pub(super) fn tab_hidden(d: &PartDialog, ti: usize) -> bool {
    if !is_beam(d) {
        return false;
    }
    let (beam, column) = covers(d);
    (ti == 1 && !beam) || (ti == 2 && !column)
}

/// A row of the Model tab the section type does not use is hidden.
pub(super) fn row_hidden(d: &PartDialog, ti: usize, label: &str) -> bool {
    is_beam(d) && ti == 0 && !row_used(d.index(0, "Section"), label)
}

fn row_used(section: usize, label: &str) -> bool {
    let library = section == 0;
    match label {
        "Standard" | "Family" | "Size" => library,
        "Height" => !library,
        "Width" => matches!(section, 1 | 3 | 5),
        "Wall Thickness" => matches!(section, 3..=5),
        "Flange Thickness" => section == 5,
        _ => true,
    }
}

/// The library the lists come from (the built-in one in tests).
fn library() -> std::sync::Arc<Library> {
    if cfg!(test) {
        std::sync::Arc::new(Library::builtin().clone())
    } else {
        Library::current()
    }
}

/// The section the Model tab describes (`Err`: why it is none).
pub(super) fn section_of(v: &dyn Values) -> Result<Section, String> {
    let n = |l: &str| v.num(0, l).unwrap_or(0.0);
    let line = match v.index(0, "Section") {
        0 => {
            let lib = library();
            let pick = |list: Vec<&str>, l: &str| {
                let i = v.index(0, l).min(list.len().saturating_sub(1));
                list.get(i).map(|s| (*s).to_owned())
            };
            let std = pick(lib.standards(), "Standard").ok_or("the section table is empty")?;
            let fam = pick(lib.families(&std), "Family").ok_or("the standard has no family")?;
            let size = pick(lib.sizes(&fam), "Size").ok_or("the family has no size")?;
            return lib
                .find(&fam, &size)
                .cloned()
                .ok_or_else(|| format!("{fam} {size} is not in the section table"));
        }
        k => {
            let (h, b, t, tf) = (
                n("Height"),
                n("Width"),
                n("Wall Thickness"),
                n("Flange Thickness"),
            );
            let pos = |x: f64, what: &str| {
                if x.is_finite() && x > 0.0 {
                    Ok(())
                } else {
                    Err(format!("the section's {what} must be positive"))
                }
            };
            pos(h, "height")?;
            if row_used(k, "Width") {
                pos(b, "width")?;
            }
            if row_used(k, "Wall Thickness") {
                pos(t, "wall thickness")?;
            }
            match k {
                1 => format!("Typed,Typed,flat,{b}x{h},0,{b},{h}"),
                2 => format!("Typed,Typed,bar,Ø{h},{h}"),
                3 => {
                    if 2.0 * t >= h.min(b) {
                        return Err("the tube's wall must be thinner than half its sides".into());
                    }
                    format!(
                        "Typed,Typed,rhs,{h}x{b}x{t},{h},{b},{t},,,{},{}",
                        2.0 * t,
                        t
                    )
                }
                4 => {
                    if 2.0 * t >= h {
                        return Err("the tube's wall must be thinner than half its diameter".into());
                    }
                    format!("Typed,Typed,chs,Ø{h}x{t},{h},,{t}")
                }
                _ => {
                    pos(tf, "flange thickness")?;
                    if t >= b || 2.0 * tf >= h {
                        return Err(
                            "the I-section's web must be thinner than its width and its flanges thinner than half its height"
                                .into(),
                        );
                    }
                    format!("Typed,Typed,ibeam,I {h}x{b},{h},{b},,{t},{tf},0")
                }
            }
        }
    };
    let (lib, bad) = Library::parse(&line);
    if !bad.is_empty() {
        return Err("the section cannot be read".into());
    }
    lib.sections
        .into_iter()
        .next()
        .ok_or_else(|| "the section cannot be read".into())
}

/// The section's name for the results.
fn section_name(s: &Section) -> String {
    if s.standard == "Typed" {
        format!("{} {}", typed_name(s), s.size)
    } else {
        format!("{} {}", s.family, s.size)
    }
}

fn typed_name(s: &Section) -> &'static str {
    use crate::part::frame::Shape;
    match s.shape {
        Shape::Flat => "Rectangle",
        Shape::Bar => "Round",
        Shape::Rhs | Shape::Shs => "Rectangular Tube",
        Shape::Chs => "Round Tube",
        _ => "I-Section",
    }
}

/// The material's numbers.
pub(super) fn material_of(v: &dyn Values) -> Material {
    let n = |l: &str, d: f64| v.num(0, l).unwrap_or(d);
    Material {
        e: n("Young's Modulus", 210_000.0),
        g: n("Shear Modulus", 80_769.0),
        density: n("Density", 7850.0),
        yield_strength: n("Yield Strength", 235.0),
    }
}

/// The beam calculation's input.
pub(super) fn beam_input(v: &dyn Values, list: &BeamList) -> Result<BeamInput, String> {
    let s = section_of(v)?;
    Ok(BeamInput {
        length: v.num(0, "Beam Length").unwrap_or(1000.0),
        section: SectionNumbers::of(&s, v.check(0, "Flip Section")),
        material: material_of(v),
        supports: list.supports.clone(),
        loads: list.loads.clone(),
        own_weight: v.check(1, "Use Density"),
        divisions: v
            .num(1, "Number of Beam Divisions")
            .unwrap_or(200.0)
            .round() as usize,
        reduced: if v.index(1, "Mode of Reduced Stress") == 1 {
            Reduced::Tresca
        } else {
            Reduced::Hmh
        },
    })
}

/// The column calculation's input.
pub(super) fn column_input(v: &dyn Values) -> Result<ColumnInput, String> {
    let s = section_of(v)?;
    let c = SectionNumbers::of(&s, false);
    let m = material_of(v);
    Ok(ColumnInput {
        length: v.num(0, "Beam Length").unwrap_or(1000.0),
        area: c.area,
        i_min: c.ix.min(c.iy),
        e: m.e,
        yield_strength: m.yield_strength,
        force: v.num(2, "Axial Load").unwrap_or(0.0),
        ends: v.num(2, "Coefficient for End Conditions").unwrap_or(1.0),
        safety: v.num(2, "Required Safety Factor").unwrap_or(2.5),
    })
}

/// Everything the calculator found.
pub(super) struct Calc {
    /// The section.
    pub section: Section,
    /// The beam's results (None: not asked for).
    pub beam: Option<(BeamInput, BeamResults)>,
    /// The column's results.
    pub column: Option<(ColumnInput, ColumnResults)>,
}

/// Calculates what the panel asks for.
pub(super) fn calculate(v: &dyn Values, list: &BeamList) -> Result<Calc, String> {
    let section = section_of(v)?;
    let (b, c) = covers(v);
    let beam = if b {
        let i = beam_input(v, list)?;
        let r = i.solve()?;
        Some((i, r))
    } else {
        None
    };
    let column = if c {
        let i = column_input(v)?;
        let r = i.solve()?;
        Some((i, r))
    } else {
        None
    };
    Ok(Calc {
        section,
        beam,
        column,
    })
}

fn kn(f: f64) -> String {
    if f.abs() >= 10_000.0 {
        format!("{:.2} kN", f / 1000.0)
    } else {
        format!("{f:.1} N")
    }
}

/// The results, warnings and the error that stopped them.
pub(super) fn results(
    v: &dyn Values,
    list: &BeamList,
) -> (Vec<ResultRow>, Vec<String>, Option<String>) {
    let c = match calculate(v, list) {
        Ok(c) => c,
        Err(e) => return (Vec::new(), Vec::new(), Some(e)),
    };
    let mut rows = Vec::new();
    let mut warn = Vec::new();
    let n = SectionNumbers::of(&c.section, v.check(0, "Flip Section"));
    rows.push(ResultRow::new("Section", section_name(&c.section)));
    rows.push(ResultRow::new("Area", format!("{:.1} mm²", n.area)));
    rows.push(ResultRow::new(
        "Moment of Inertia Ix",
        format!("{:.4} cm⁴", n.ix / 1e4),
    ));
    rows.push(ResultRow::new(
        "Moment of Inertia Iy",
        format!("{:.4} cm⁴", n.iy / 1e4),
    ));
    rows.push(ResultRow::new(
        "Section Modulus Wx",
        format!("{:.4} cm³", n.wx / 1e3),
    ));
    rows.push(ResultRow::new(
        "Section Modulus Wy",
        format!("{:.4} cm³", n.wy / 1e3),
    ));
    let m = material_of(v);
    let length = v.num(0, "Beam Length").unwrap_or(0.0);
    rows.push(ResultRow::new(
        "Mass",
        format!("{:.3} kg", n.area * length * m.density * 1e-9),
    ));
    if let Some((i, r)) = &c.beam {
        let k = v.num(1, "Safety Factor").unwrap_or(1.5).max(1e-9);
        for (j, s) in r.reactions.iter().enumerate() {
            let mut t = format!(
                "vertical {}, horizontal {}, along {}",
                kn(s.force[1]),
                kn(s.force[2]),
                kn(s.force[0])
            );
            if s.kind == SupportKind::Restraint {
                t.push_str(&format!(
                    ", moment {:.2} N·m",
                    s.moment[0].hypot(s.moment[1]) / 1000.0
                ));
            }
            rows.push(
                ResultRow::new(format!("Support {} Reaction", j + 1), t).formula(format!(
                    "{} at x = {} mm: |R| = {}",
                    s.kind.label(),
                    fmt(s.x),
                    kn(s.radial())
                )),
            );
        }
        let (vmax, vx) = r.max_of(|s| s.shear[0].hypot(s.shear[1]));
        rows.push(
            ResultRow::new("Maximum Shear Force", kn(vmax))
                .formula(format!("at x = {} mm", fmt(vx))),
        );
        let (mmax, mx) = r.max_of(|s| s.moment[0].hypot(s.moment[1]));
        rows.push(
            ResultRow::new(
                "Maximum Bending Moment",
                format!("{:.2} N·m", mmax / 1000.0),
            )
            .formula(format!("at x = {} mm", fmt(mx))),
        );
        let (sb, sbx) = r.max_of(|s| s.bending);
        rows.push(
            ResultRow::new("Maximum Bending Stress", format!("{sb:.2} MPa"))
                .formula(format!("σb = |Mv| / Wx + |Mh| / Wy at x = {} mm", fmt(sbx))),
        );
        let (ts, _) = r.max_of(|s| s.shear_stress);
        rows.push(ResultRow::new(
            "Maximum Shear Stress",
            format!("{ts:.2} MPa"),
        ));
        let (tt, _) = r.max_of(|s| s.torsion);
        rows.push(
            ResultRow::new("Maximum Torsional Stress", format!("{tt:.2} MPa"))
                .formula(format!("τt = |T| / Wt, Wt = {:.0} mm³", i.section.wt)),
        );
        let (st, _) = r.max_of(|s| s.tension);
        rows.push(ResultRow::new(
            "Maximum Tension Stress",
            format!("{st:.2} MPa"),
        ));
        let (red, rx) = r.max_of(|s| s.reduced);
        let allowed = m.yield_strength / k;
        let ok = red <= allowed;
        rows.push(
            ResultRow::new("Maximum Reduced Stress", format!("{red:.2} MPa"))
                .formula(format!(
                    "{} at x = {} mm; allowed σy / k = {:.0} / {} = {:.1} MPa",
                    if i.reduced == Reduced::Tresca {
                        "Tresca-Guest"
                    } else {
                        "HMH"
                    },
                    fmt(rx),
                    m.yield_strength,
                    fmt(k),
                    allowed
                ))
                .status(if ok { Status::Ok } else { Status::Fail }),
        );
        if !ok {
            warn.push(format!(
                "the reduced stress {red:.1} MPa exceeds σy / k = {allowed:.1} MPa"
            ));
        }
        let (f, fx) = r.max_deflection();
        rows.push(
            ResultRow::new("Maximum Deflection", format!("{f:.4} mm")).formula(format!(
                "at x = {} mm (L / {:.0})",
                fmt(fx),
                if f > 1e-12 { length / f } else { f64::INFINITY }
            )),
        );
        let safety = if red > 1e-12 {
            m.yield_strength / red
        } else {
            f64::INFINITY
        };
        rows.push(
            ResultRow::new("Beam Safety", format!("{safety:.2}"))
                .formula(format!(
                    "k = σy / σred = {:.0} / {red:.2}, required {}",
                    m.yield_strength,
                    fmt(k)
                ))
                .status(if ok { Status::Ok } else { Status::Fail }),
        );
        warn.extend(r.warnings.iter().cloned());
    }
    if let Some((i, r)) = &c.column {
        rows.push(
            ResultRow::new("Slenderness Ratio", format!("{:.1}", r.slenderness)).formula(format!(
                "λ = L / (r √n) = {} / ({:.2} · √{})",
                fmt(i.length),
                r.r_min,
                fmt(i.ends)
            )),
        );
        rows.push(ResultRow::new(
            "Least Radius of Gyration",
            format!("{:.2} mm", r.r_min),
        ));
        rows.push(
            ResultRow::new("Limit Slenderness", format!("{:.1}", r.limit)).formula(format!(
                "λc = π √(2 E / σy) = π √(2 · {:.0} / {:.0})",
                i.e, i.yield_strength
            )),
        );
        rows.push(ResultRow::new(
            "Compressive Stress",
            format!("{:.2} MPa", r.stress),
        ));
        let line = |c: &crate::design::beam_column::ColumnCheck| {
            format!(
                "σ {:.1} MPa, Fcr {}, Fmax {}, k {:.2}",
                c.stress,
                kn(c.critical),
                kn(c.max_force),
                c.safety
            )
        };
        rows.push(
            ResultRow::new("Euler Formula", line(&r.euler)).formula(format!(
                "σE = π² E / λ² = π² · {:.0} / {:.1}²{}",
                i.e,
                r.slenderness,
                if r.slenderness < r.limit {
                    " (below λc: not valid)"
                } else {
                    ""
                }
            )),
        );
        rows.push(ResultRow::new("Johnson Formula", line(&r.johnson)).formula(
            if r.slenderness < r.limit {
                format!(
                    "σJ = σy (1 − σy λ² / (4 π² E)) = {:.0} (1 − {:.0} · {:.1}² / (4 π² · {:.0}))",
                    i.yield_strength, i.yield_strength, r.slenderness, i.e
                )
            } else {
                "λ ≥ λc: Euler's curve".to_owned()
            },
        ));
        rows.push(
            ResultRow::new("Rankine Formula", line(&r.rankine)).formula(format!(
                "σR = σy / (1 + σy λ² / (π² E)) = {:.0} / (1 + {:.0} · {:.1}² / (π² · {:.0}))",
                i.yield_strength, i.yield_strength, r.slenderness, i.e
            )),
        );
        rows.push(ResultRow::new("Pure Pressure", line(&r.pure)));
        let ok = r.governing.safety >= i.safety;
        rows.push(
            ResultRow::new("Column Safety", format!("{:.2}", r.governing.safety))
                .formula(format!(
                    "ksc = Fcr / F = {} / {}, required {}",
                    kn(r.governing.critical),
                    kn(i.force),
                    fmt(i.safety)
                ))
                .status(if ok { Status::Ok } else { Status::Fail }),
        );
        if !ok {
            warn.push(format!(
                "the column's safety {:.2} is below the required {}",
                r.governing.safety,
                fmt(i.safety)
            ));
        }
    }
    (rows, warn, None)
}

/// The quantities along the beam a graph can show: title, unit, scale.
pub(super) const CURVES: &[(&str, &str, f64)] = &[
    ("Shear Force, vertical plane", "N", 1.0),
    ("Bending Moment, vertical plane", "N·m", 1e-3),
    (
        "Deflection Angle, vertical plane",
        "°",
        180.0 / std::f64::consts::PI,
    ),
    ("Deflection, vertical plane", "mm", 1.0),
    ("Shear Force, horizontal plane", "N", 1.0),
    ("Bending Moment, horizontal plane", "N·m", 1e-3),
    (
        "Deflection Angle, horizontal plane",
        "°",
        180.0 / std::f64::consts::PI,
    ),
    ("Deflection, horizontal plane", "mm", 1.0),
    ("Reduced Stress", "MPa", 1.0),
];

/// Curve `k` of [`CURVES`] at a station (unscaled).
pub(super) fn curve(s: &BeamStation, k: usize) -> f64 {
    match k {
        0 => s.shear[0],
        1 => s.moment[0],
        2 => s.slope[0],
        3 => s.deflection[0],
        4 => s.shear[1],
        5 => s.moment[1],
        6 => s.slope[1],
        7 => s.deflection[1],
        _ => s.reduced,
    }
}

/// The graphs along the beam (those not zero everywhere) and the column's
/// critical stress over the slenderness, for the report.
pub(super) fn graphs(c: &Calc) -> Vec<Graph> {
    let mut g = Vec::new();
    if let Some((_, r)) = &c.beam {
        let x: Vec<f64> = r.stations.iter().map(|s| s.x).collect();
        for (k, (title, unit, scale)) in CURVES.iter().enumerate() {
            let y: Vec<f64> = r.stations.iter().map(|s| curve(s, k)).collect();
            if y.iter().any(|v| v.abs() > 1e-12) {
                g.push(Graph::sampled(title, "mm", unit, &x, &y, *scale, 200));
            }
        }
    }
    if let Some((i, r)) = &c.column {
        let top = (r.limit * 2.0).max(r.slenderness * 1.3);
        let lam: Vec<f64> = (1..=100).map(|k| top * k as f64 / 100.0).collect();
        let sig: Vec<f64> = lam
            .iter()
            .map(|&l| {
                ColumnInput {
                    length: l * r.r_min * i.ends.sqrt(),
                    ..*i
                }
                .solve()
                .map_or(0.0, |x| x.governing.stress)
            })
            .collect();
        g.push(Graph::sampled(
            "Critical Stress over Slenderness (Johnson, then Euler)",
            "",
            "MPa",
            &lam,
            &sig,
            1.0,
            100,
        ));
    }
    g
}

/// The window's lines of the calculator.
pub(super) fn lines_of(d: &PartDialog) -> Option<super::gear_key::Lines> {
    if !is_beam(d) {
        return None;
    }
    let (rows, warnings, error) = results(d, &d.beam);
    Some(super::gear_key::Lines {
        rows,
        warnings,
        error,
        note: crate::design::explain::method(BEAM),
    })
}

/// The list of supports and loads in the Beam tab: each item a row of its
/// own values, with Add and Delete.
pub(super) fn list_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    let length = d.num(0, "Beam Length").unwrap_or(1000.0);
    super::explain::plabel_help(ui, LIST, Some(BEAM));
    let b = &mut d.beam;
    let mut drop_support = None;
    let mut drop_load = None;
    let mut lit = None;
    let tr = super::i18n::tr;
    ui.vertical(|ui| {
        ui.label(RichText::new(tr("Supports")).strong());
        ui.horizontal_wrapped(|ui| {
            for k in SupportKind::ALL {
                if ui
                    .small_button(format!("+ {}", tr(k.label())))
                    .on_hover_text(tr("Adds it at the beam's middle"))
                    .clicked()
                {
                    b.supports.push(Support {
                        x: length / 2.0,
                        kind: k,
                    });
                }
            }
        });
        for (i, s) in b.supports.iter_mut().enumerate() {
            let r = ui.horizontal(|ui| {
                ui.label(format!("{}.", i + 1));
                egui::ComboBox::from_id_salt(("beam_support_kind", i))
                    .selected_text(tr(s.kind.label()))
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        for k in SupportKind::ALL {
                            ui.selectable_value(&mut s.kind, k, tr(k.label()));
                        }
                    });
                ui.label("x");
                ui.add(super::valuefield::ExprValue::new(&mut s.x).suffix(" mm"));
                if ui.small_button("x").on_hover_text(tr("Delete")).clicked() {
                    drop_support = Some(i);
                }
            });
            if r.response.contains_pointer() {
                lit = Some(Item::Support(i));
            }
        }
        ui.add_space(4.0);
        ui.label(RichText::new(tr("Loads")).strong());
        ui.horizontal_wrapped(|ui| {
            for (k, name) in Load::KINDS.iter().enumerate() {
                if ui
                    .small_button(format!("+ {}", tr(name)))
                    .on_hover_text(tr("Adds it at the beam's middle"))
                    .clicked()
                {
                    b.loads.push(Load::new(k, length / 2.0, length));
                }
            }
        });
        for (i, l) in b.loads.iter_mut().enumerate() {
            // Two lines a load: its name, value and delete button, then
            // where it acts (a single wrapped line ran past the pane).
            let r = ui.vertical(|ui| {
                let qty = |ui: &mut egui::Ui, v: &mut f64, unit: &'static str| {
                    ui.add(super::valuefield::ExprValue::new(v).unit(unit));
                };
                let field = |ui: &mut egui::Ui, v: &mut f64, unit: &'static str| {
                    ui.add(super::valuefield::ExprValue::new(v).suffix(unit));
                };
                ui.horizontal(|ui| {
                    ui.label(format!("{}. {}", i + 1, tr(Load::KINDS[l.kind()])));
                    match l {
                        Load::Force { force, .. } | Load::Axial { force, .. } => {
                            qty(ui, force, "N")
                        }
                        Load::Continuous { q, angle, .. } => {
                            qty(ui, q, "N/mm");
                            field(ui, angle, "°");
                        }
                        Load::Moment { moment, .. } => qty(ui, moment, "N·mm"),
                        Load::Torque { torque, .. } => qty(ui, torque, "N·mm"),
                    }
                });
                ui.horizontal(|ui| {
                    ui.label("    x");
                    match l {
                        Load::Force { x, angle, .. } | Load::Moment { x, angle, .. } => {
                            field(ui, x, " mm");
                            field(ui, angle, "°");
                        }
                        Load::Axial { x, .. } | Load::Torque { x, .. } => field(ui, x, " mm"),
                        Load::Continuous { x0, x1, .. } => {
                            field(ui, x0, " mm");
                            ui.label("…");
                            field(ui, x1, " mm");
                        }
                    }
                    if ui.small_button("x").on_hover_text(tr("Delete")).clicked() {
                        drop_load = Some(i);
                    }
                });
            });
            if r.response.contains_pointer() {
                lit = Some(Item::Load(i));
            }
        }
    });
    ui.end_row();
    if let Some(i) = drop_support {
        b.supports.remove(i);
    }
    if let Some(i) = drop_load {
        b.loads.remove(i);
    }
    b.lit = lit;
}

impl super::CadCraftApp {
    /// Once a frame while the calculator is open: a newly picked frame
    /// member proposes its section, length and material; a new material its
    /// four values; a new end condition its coefficient; a new length moves
    /// the supports and loads with it.
    pub(super) fn beam_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        if !is_beam(d) {
            return;
        }
        let member = d.picks_of("member").to_vec();
        let now = Seen {
            member: member.clone(),
            material: d.index(0, "Material"),
            ends: d.index(2, "End Conditions"),
        };
        let before = d.beam.seen.clone();
        let picked = self.picked_members(d, "member").first().copied();
        // The member's section, length and material.
        let from_member = match picked {
            Some(occ) if before.as_ref().is_none_or(|b| b.member != member) => {
                self.member_for_beam(occ)
            }
            _ => None,
        };
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        if let Some((family, size, length, material)) = from_member {
            let lib = Library::current();
            if let Some(s) = lib.find(&family, &size) {
                d.set_index(0, "Section", 0);
                if let Some(k) = lib.standards().iter().position(|x| *x == s.standard) {
                    d.set_index(0, "Standard", k);
                }
                if let Some(k) = lib.families(&s.standard).iter().position(|x| *x == family) {
                    d.set_index(0, "Family", k);
                }
                if let Some(k) = lib.sizes(&family).iter().position(|x| *x == size) {
                    d.set_index(0, "Size", k);
                }
            }
            if let Some(l) = length {
                d.set_num(0, "Beam Length", l);
            }
            if let Some(m) = material
                && let Some(k) = super::frame::frame_combo(d, 0, "Material")
                    .and_then(|v| v.iter().position(|x| *x == m))
            {
                d.set_index(0, "Material", k);
            }
        }
        let now = Seen {
            material: d.index(0, "Material"),
            ..now
        };
        if let Some(b) = &before {
            if b.material != now.material
                && let Some(name) = super::frame::frame_choice(d, 0, "Material")
                && let Some(m) = crate::materials::with_user().material(&name)
            {
                if let Some(e) = m.youngs_modulus {
                    d.set_num(0, "Young's Modulus", e * 1000.0);
                    d.set_num(0, "Shear Modulus", (e * 1000.0 / 2.6).round());
                }
                d.set_num(0, "Density", m.density * 1000.0);
                if let Some(y) = m.yield_strength {
                    d.set_num(0, "Yield Strength", y);
                }
            }
            if b.ends != now.ends
                && let Some(&(_, n)) = END_CONDITIONS.get(now.ends)
            {
                d.set_num(2, "Coefficient for End Conditions", n);
            }
        }
        let l = d.num(0, "Beam Length").unwrap_or(1000.0);
        d.beam.follow_length(l);
        d.beam.seen = Some(now);
    }

    /// A frame member's family, size, length and material name.
    fn member_for_beam(&self, occ: u32) -> Option<(String, String, Option<f64>, Option<String>)> {
        let a = self.frame_asm()?;
        let m = a
            .frames
            .iter()
            .flat_map(|f| &f.members)
            .find(|m| m.occurrence == occ)?;
        let c = a.find(occ)?.component;
        let (material, length) = self
            .with_part(c, |p| {
                (p.material.clone(), crate::assembly::frame::outer_length(p))
            })
            .unwrap_or((None, None));
        Some((m.family.clone(), m.size.clone(), length, material))
    }

    /// OK of the calculator: the calculation saved in the Calculations
    /// folder (owned by the picked member), one Undo step. No part.
    pub(super) fn beam_ok(&mut self, d: &PartDialog) -> bool {
        let title = d.kind.title();
        if let Err(e) = calculate(d, &d.beam) {
            self.file_status = Some(Err(format!("{title}: {e}")));
            return false;
        }
        let owner = self.picked_members(d, "member").first().copied();
        match self.beam_save(d, owner) {
            Ok(name) => {
                let (_, warn, _) = results(d, &d.beam);
                let mut text = format!("{title}: {name} kept in Calculations");
                if let Some(w) = warn.first() {
                    text.push_str(&format!(" (Warning: {w})"));
                }
                self.file_status = Some(Ok(text));
                true
            }
            Err(e) => {
                self.file_status = Some(Err(format!("{title}: {e}")));
                false
            }
        }
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::cam_window::tests::Panel;
    use super::*;

    /// The pages' defaults with the check boxes.
    pub(in crate::gui) struct Values3 {
        pub p: Panel,
        pub checks: std::collections::HashMap<(usize, String), bool>,
    }

    impl Values3 {
        pub fn new() -> Self {
            let mut checks = std::collections::HashMap::new();
            for (t, page) in PAGES.iter().enumerate() {
                for r in page.1 {
                    if let Check(l, d) = *r {
                        checks.insert((t, l.to_owned()), d);
                    }
                }
            }
            let mut p = Panel::of(PAGES);
            // Radio rows are not in Panel.
            p.idx.insert((0, "Calculation".into()), 2);
            Values3 { p, checks }
        }
    }

    impl Values for Values3 {
        fn num(&self, tab: usize, label: &str) -> Option<f64> {
            super::super::cam_window::Values::num(&self.p, tab, label)
        }
        fn index(&self, tab: usize, label: &str) -> usize {
            super::super::cam_window::Values::index(&self.p, tab, label)
        }
        fn check(&self, tab: usize, label: &str) -> bool {
            self.checks
                .get(&(tab, label.to_owned()))
                .copied()
                .unwrap_or(false)
        }
    }

    /// The calculator works from its defaults (no picks), its checks hold
    /// and every result is explained.
    #[test]
    fn defaults_pass_their_checks() {
        let v = Values3::new();
        let s = section_of(&v).unwrap();
        assert_eq!(s.size, "50x50x3");
        let (rows, warn, err) = results(&v, &BeamList::default());
        assert!(err.is_none() && warn.is_empty(), "{err:?} {warn:?}");
        assert!(rows.iter().all(|r| r.status != Status::Fail), "{rows:?}");
        for r in &rows {
            assert!(
                crate::design::explain::result(BEAM, &r.label).is_some(),
                "no explanation of {}",
                r.label
            );
        }
        let c = calculate(&v, &BeamList::default()).unwrap();
        assert!(graphs(&c).len() >= 5);
    }

    /// Every typed section builds; a wall too thick is refused.
    #[test]
    fn typed_sections() {
        let mut v = Values3::new();
        for k in 1..SECTION_TYPES.len() {
            v.p.idx.insert((0, "Section".into()), k);
            let s = section_of(&v).unwrap_or_else(|e| panic!("{k}: {e}"));
            let n = SectionNumbers::of(&s, false);
            n.validate().unwrap();
            let (_, _, err) = results(&v, &BeamList::default());
            assert!(err.is_none(), "{k}: {err:?}");
        }
        // A rectangle 40 wide, 60 high: Ix = b h³ / 12.
        v.p.idx.insert((0, "Section".into()), 1);
        let n = SectionNumbers::of(&section_of(&v).unwrap(), false);
        assert!((n.ix - 40.0 * 60f64.powi(3) / 12.0).abs() < 1.0, "{n:?}");
        v.p.idx.insert((0, "Section".into()), 3);
        v.p.nums.insert((0, "Wall Thickness".into()), 25.0);
        assert!(section_of(&v).is_err());
    }

    /// The list survives a saved input; a new length scales it.
    #[test]
    fn list_round_trip_and_length() {
        let mut b = BeamList::default();
        b.loads.push(Load::Continuous {
            x0: 100.0,
            x1: 900.0,
            q: 2.0,
            angle: 180.0,
        });
        b.supports.push(Support {
            x: 250.0,
            kind: SupportKind::Restraint,
        });
        let back = BeamList::from_extra(&b.to_extra()).unwrap();
        assert_eq!(back.supports, b.supports);
        assert_eq!(back.loads, b.loads);
        b.follow_length(2000.0);
        assert_eq!(b.supports[1].x, 2000.0);
        assert_eq!(b.loads[0].x(), 1000.0);
    }
}
