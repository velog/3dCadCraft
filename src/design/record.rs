//! Saved calculations (spec 6.2-design-calculators §4c, owner 2026-11-23: "the
//! reports and calculations are kept in the tree and can be reviewed, not
//! checked and forgotten").
//!
//! A [`CalcRecord`] is one calculation a generator made — Shaft, Spur Gears,
//! Key, Bearing, Compression Spring, Bolted Connection, Frame Analysis or any
//! later one — kept in the document that owns it ([`Calculations`] on
//! `document::Document`, an additive field). Each record holds its
//! [`Revision`]s, oldest first: the inputs as the generator's own JSON (so an
//! "out of date" check can compare them with the model) and, as text, the
//! input table, the results with the formulas and their numbers, the formulas'
//! sources, the messages and pass / fail checks, and the graphs. The text is a
//! snapshot: a later build that computes differently still shows what was
//! calculated then.
//!
//! The API for a generator (also Frame Analysis):
//!
//! ```
//! use cadcraft3d_core::design::record::{Calculations, CalcRecord, Owner, Revision, ResultRow, Status};
//! let mut rev = Revision::new("Spur Gears", serde_json::json!({ "module": 2.0 }));
//! rev.input("Module", "m", "2", "mm");
//! rev.result(ResultRow::new("Center Distance", "60.000 mm").formula("a = m (z1 + z2) / 2 = 2·(20 + 40) / 2 = 60 mm"));
//! rev.result(ResultRow::new("Bending safety", "2.1 ≥ 1.5").status(Status::Ok));
//! let mut calcs = Calculations::default();
//! let id = calcs.add(CalcRecord::new("design.spur_gear", "Spur Gears", rev).owned_by(Owner::occurrence(7)));
//! assert_eq!(calcs.get(id).unwrap().name, "Spur Gears1");
//! ```
//!
//! GUI-free: the browser folder and the report window are `gui/calc_records.rs`.

use serde::{Deserialize, Serialize};

use crate::document::DocumentId;

/// The saved calculations of one document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Calculations {
    /// The records, in the order they were made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub records: Vec<CalcRecord>,
    /// The next record id (ids are never reused).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub next_id: u32,
}

fn is_zero(v: &u32) -> bool {
    *v == 0
}

impl Calculations {
    /// Nothing saved.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }

    /// Adds `rec` with a new id and a name unique in the document (its name
    /// with a number: `Spur Gears1`), returns the id.
    pub fn add(&mut self, mut rec: CalcRecord) -> u32 {
        let used = self.records.iter().map(|r| r.id).max().unwrap_or(0);
        let id = self.next_id.max(used) + 1;
        self.next_id = id;
        rec.id = id;
        rec.name = self.unique_name(&rec.name);
        self.records.push(rec);
        id
    }

    /// `base` followed by the first number no record's name takes.
    pub fn unique_name(&self, base: &str) -> String {
        let base = base.trim_end_matches(|c: char| c.is_ascii_digit());
        (1..)
            .map(|k| format!("{base}{k}"))
            .find(|n| self.records.iter().all(|r| &r.name != n))
            .unwrap_or_else(|| base.to_owned())
    }

    /// The record `id`.
    pub fn get(&self, id: u32) -> Option<&CalcRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    /// The record `id`, to change.
    pub fn get_mut(&mut self, id: u32) -> Option<&mut CalcRecord> {
        self.records.iter_mut().find(|r| r.id == id)
    }

    /// Removes record `id`.
    pub fn remove(&mut self, id: u32) -> Option<CalcRecord> {
        let k = self.records.iter().position(|r| r.id == id)?;
        Some(self.records.remove(k))
    }

    /// Renames record `id`; refuses an empty name or one another record has.
    pub fn rename(&mut self, id: u32, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("the name is empty".into());
        }
        if self.records.iter().any(|r| r.id != id && r.name == name) {
            return Err(format!("another calculation is named {name}"));
        }
        let r = self.get_mut(id).ok_or("the calculation is gone")?;
        r.name = name.to_owned();
        Ok(())
    }

    /// The browser's folders: each kind with its records, kinds in the order
    /// of their first record.
    pub fn by_kind(&self) -> Vec<(&str, Vec<&CalcRecord>)> {
        let mut out: Vec<(&str, Vec<&CalcRecord>)> = Vec::new();
        for r in &self.records {
            match out.iter_mut().find(|(k, _)| *k == r.kind) {
                Some((_, v)) => v.push(r),
                None => out.push((r.kind.as_str(), vec![r])),
            }
        }
        out
    }

    /// The newest record owned by `owner`.
    pub fn latest_of(&self, owner: &Owner) -> Option<&CalcRecord> {
        self.records.iter().rev().find(|r| r.owners.contains(owner))
    }
}

/// What a calculation belongs to: an occurrence of the assembly, a part
/// document it made, an item named by its persistent id (a feature, a
/// simulation, a bolted connection). Fields left out are not part of it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Owner {
    /// An occurrence id of the assembly holding the record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<u32>,
    /// A document of the file (the generated part).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub document: Option<DocumentId>,
    /// Another persistent id (`Simulation1`, `Bolt3`, a feature id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub item: Option<String>,
}

impl Owner {
    /// An occurrence.
    pub fn occurrence(id: u32) -> Owner {
        Owner {
            occurrence: Some(id),
            ..Owner::default()
        }
    }

    /// A document.
    pub fn document(id: DocumentId) -> Owner {
        Owner {
            document: Some(id),
            ..Owner::default()
        }
    }

    /// An item by its persistent id.
    pub fn item(id: impl Into<String>) -> Owner {
        Owner {
            item: Some(id.into()),
            ..Owner::default()
        }
    }
}

/// One saved calculation with its revisions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CalcRecord {
    /// Unique in its document, never reused.
    pub id: u32,
    /// The generator's command id (`design.shaft`, `design.spur_gear`…; the
    /// constants of `design::explain`, [`FRAME_ANALYSIS`], [`BOLTED`]).
    pub kind: String,
    /// The browser's name (free to rename).
    pub name: String,
    /// What it belongs to.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub owners: Vec<Owner>,
    /// Oldest first; the last is the current one (never empty).
    pub revisions: Vec<Revision>,
}

/// Frame Analysis' kind (spec 7.1a).
pub const FRAME_ANALYSIS: &str = "assembly.frame_analysis";
/// Bolted Connection's kind (spec 6.2-bolted-connection).
pub const BOLTED: &str = "design.bolted";

/// The display name of a record kind (the browser's sub-folders).
pub fn kind_title(kind: &str) -> String {
    use super::explain::{BEARING, BEVEL, GEARS, KEY, SHAFT, SPRING, WORM};
    match kind {
        BEVEL => "Bevel Gears".into(),
        WORM => "Worm Gears".into(),
        SHAFT => "Shafts".into(),
        GEARS => "Spur Gears".into(),
        KEY => "Keys".into(),
        BEARING => "Bearings".into(),
        SPRING => "Compression Springs".into(),
        super::explain_springs::EXTENSION => "Extension Springs".into(),
        super::explain_springs::TORSION => "Torsion Springs".into(),
        super::explain_springs::BELLEVILLE => "Belleville Springs".into(),
        BOLTED => "Bolted Connections".into(),
        FRAME_ANALYSIS => "Frame Analysis".into(),
        super::explain_beam::BEAM => "Beams and Columns".into(),
        super::explain_cams::DISC => "Disc Cams".into(),
        super::explain_cams::LINEAR => "Linear Cams".into(),
        super::explain_cams::CYLINDRICAL => "Cylindrical Cams".into(),
        super::explain_cams::CLEVIS => "Clevis Pins".into(),
        super::explain_cams::SECURE => "Secure Pins".into(),
        super::explain_cams::RADIAL => "Radial Pins".into(),
        super::explain_belts::V_BELTS => "V-Belts".into(),
        super::explain_belts::SYNC_BELTS => "Synchronous Belts".into(),
        super::explain_belts::CHAINS => "Roller Chains".into(),
        super::explain_calcs::BUTT => "Butt Welds".into(),
        super::explain_calcs::FILLET_PLANE => "Fillet Welds (Plane)".into(),
        super::explain_calcs::FILLET_SPATIAL => "Fillet Welds (Spatial)".into(),
        super::explain_calcs::PLUG => "Plug and Groove Welds".into(),
        super::explain_calcs::SPOT => "Spot Welds".into(),
        super::explain_calcs::PRESS => "Press Fits".into(),
        super::explain_calcs::CONE => "Cone Joints".into(),
        super::explain_calcs::SCREW => "Power Screws".into(),
        super::explain_calcs::FITS => "Limits and Fits".into(),
        super::explain_mech::TOLERANCE => "Tolerance Chains".into(),
        super::explain_mech::STACK => "Tolerance Analyses".into(),
        super::explain_mech::SPLIT_HUB => "Separated Hubs".into(),
        super::explain_mech::SLOTTED_HUB => "Slotted Hubs".into(),
        super::explain_mech::DRUM => "Drum Brakes".into(),
        super::explain_mech::DISC => "Disc Brakes".into(),
        super::explain_mech::CONE_BRAKE => "Cone Brakes".into(),
        super::explain_mech::BAND => "Band Brakes".into(),
        super::explain_mech::BEARING_CALC => "Bearing Calculations".into(),
        other => other.rsplit('.').next().unwrap_or(other).replace('_', " "),
    }
}

impl CalcRecord {
    /// A record of one revision (id and the name's number come from
    /// [`Calculations::add`]).
    pub fn new(kind: &str, name: &str, rev: Revision) -> CalcRecord {
        CalcRecord {
            id: 0,
            kind: kind.to_owned(),
            name: name.to_owned(),
            owners: Vec::new(),
            revisions: vec![rev],
        }
    }

    /// The same, owned by `o` too.
    pub fn owned_by(mut self, o: Owner) -> CalcRecord {
        if !self.owners.contains(&o) {
            self.owners.push(o);
        }
        self
    }

    /// The current revision.
    pub fn current(&self) -> Option<&Revision> {
        self.revisions.last()
    }

    /// Keeps `rev` as a new revision (the old ones stay to compare with).
    pub fn push_revision(&mut self, rev: Revision) {
        self.revisions.push(rev);
    }

    /// Replaces the current revision by `rev`.
    pub fn replace_current(&mut self, rev: Revision) {
        self.revisions.pop();
        self.revisions.push(rev);
    }

    /// The record's state: `now` is the owner's input as it is in the model
    /// (the same JSON the generator stored), `None` when the owner is gone.
    /// A record without owners (saved from an open generator) cannot be out
    /// of date.
    pub fn state(&self, now: Option<&serde_json::Value>) -> RecordState {
        let Some(rev) = self.current() else {
            return RecordState::Missing;
        };
        if !self.owners.is_empty() {
            match now {
                None => return RecordState::Missing,
                Some(v) if *v != rev.inputs => return RecordState::OutOfDate,
                _ => {}
            }
        }
        match rev.verdict() {
            Status::Fail => RecordState::Fail,
            Status::Warning => RecordState::Warning,
            _ => RecordState::Ok,
        }
    }
}

/// A record's state in the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RecordState {
    /// Every check holds.
    Ok,
    /// A warning (a check holds only barely, a result outside its usual range).
    Warning,
    /// A check fails (safety below the required one, life too short).
    Fail,
    /// The model's input is no longer the one calculated.
    OutOfDate,
    /// What it belongs to is gone.
    Missing,
}

impl RecordState {
    /// The browser's word for it.
    pub fn label(self) -> &'static str {
        match self {
            RecordState::Ok => "OK",
            RecordState::Warning => "warning",
            RecordState::Fail => "fails",
            RecordState::OutOfDate => "out of date",
            RecordState::Missing => "component missing",
        }
    }
}

/// How a line of a report stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Status {
    /// A check that holds.
    Ok,
    /// A warning.
    Warning,
    /// A check that fails.
    Fail,
    /// A value, no check (also any state a later build adds).
    #[default]
    #[serde(other)]
    Info,
}

impl Status {
    /// How bad it is: Info < Ok < Warning < Fail.
    pub fn rank(self) -> u8 {
        match self {
            Status::Info => 0,
            Status::Ok => 1,
            Status::Warning => 2,
            Status::Fail => 3,
        }
    }
}

/// One state of a calculation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Revision {
    /// When it was calculated (`2026-11-23 14:05 UTC`).
    pub date: String,
    /// The generator's title (`Spur Gears`).
    #[serde(default)]
    pub title: String,
    /// The method, its assumptions and limits.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub method: String,
    /// The generator's input as it stores it (compared for "out of date").
    #[serde(default)]
    pub inputs: serde_json::Value,
    /// The inputs as a table.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub input_rows: Vec<InputRow>,
    /// The results.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub results: Vec<ResultRow>,
    /// The formulas used with their symbols and sources.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub formulas: Vec<FormulaRow>,
    /// Warnings and errors.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub messages: Vec<Message>,
    /// Curves (a shaft's diagrams).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub graphs: Vec<Graph>,
    /// The user's note.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// An input: its label, symbol, value and unit as shown.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct InputRow {
    /// Label.
    pub label: String,
    /// Symbol in the formulas.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub symbol: String,
    /// Value as text.
    pub value: String,
    /// Unit.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

/// A result: label, value with its unit, the formula with the numbers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ResultRow {
    /// Label.
    pub label: String,
    /// Value with its unit as text.
    pub value: String,
    /// The formula with the numbers substituted (empty: none).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub formula: String,
    /// Check state.
    #[serde(default, skip_serializing_if = "is_info")]
    pub status: Status,
}

fn is_info(s: &Status) -> bool {
    *s == Status::Info
}

impl ResultRow {
    /// A plain value.
    pub fn new(label: impl Into<String>, value: impl Into<String>) -> ResultRow {
        ResultRow {
            label: label.into(),
            value: value.into(),
            ..ResultRow::default()
        }
    }

    /// With the formula and its numbers.
    pub fn formula(mut self, f: impl Into<String>) -> ResultRow {
        self.formula = f.into();
        self
    }

    /// With a check state.
    pub fn status(mut self, s: Status) -> ResultRow {
        self.status = s;
        self
    }
}

/// A formula and its source.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FormulaRow {
    /// The result it gives.
    pub id: String,
    /// The formula.
    pub formula: String,
    /// The symbols.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub symbols: String,
    /// The source (document, equation).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
    /// Assumptions and limits.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub limits: String,
}

/// A message of the calculation.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Message {
    /// The text.
    pub text: String,
    /// Warning or error.
    #[serde(default, skip_serializing_if = "is_info")]
    pub status: Status,
}

/// A curve: `y` over `x`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Graph {
    /// Title.
    pub title: String,
    /// Unit of x.
    #[serde(default)]
    pub x_unit: String,
    /// Unit of y.
    #[serde(default)]
    pub y_unit: String,
    /// The points.
    pub points: Vec<[f64; 2]>,
}

impl Graph {
    /// A curve from `x` and `y` scaled by `k`, thinned to at most `max`
    /// points (a 400-division shaft keeps its extremes: every point that is
    /// a local maximum or minimum stays).
    pub fn sampled(
        title: &str,
        x_unit: &str,
        y_unit: &str,
        x: &[f64],
        y: &[f64],
        k: f64,
        max: usize,
    ) -> Graph {
        let n = x.len().min(y.len());
        let step = n.div_ceil(max.max(2)).max(1);
        let mut points = Vec::new();
        for i in 0..n {
            let extreme = i > 0 && i + 1 < n && {
                let (a, b, c) = (y[i - 1], y[i], y[i + 1]);
                (b >= a && b >= c && (b > a || b > c)) || (b <= a && b <= c && (b < a || b < c))
            };
            if i % step == 0 || i + 1 == n || extreme {
                points.push([round6(x[i]), round6(y[i] * k)]);
            }
        }
        Graph {
            title: title.to_owned(),
            x_unit: x_unit.to_owned(),
            y_unit: y_unit.to_owned(),
            points,
        }
    }

    /// The smallest and largest y.
    pub fn range(&self) -> (f64, f64) {
        self.points
            .iter()
            .fold((0.0f64, 0.0f64), |(lo, hi), p| (lo.min(p[1]), hi.max(p[1])))
    }
}

fn round6(v: f64) -> f64 {
    (v * 1e6).round() / 1e6
}

impl Revision {
    /// A revision made now of `title`'s calculation with `inputs`.
    pub fn new(title: &str, inputs: serde_json::Value) -> Revision {
        Revision {
            date: now_utc(),
            title: title.to_owned(),
            inputs,
            ..Revision::default()
        }
    }

    /// Adds an input row.
    pub fn input(&mut self, label: &str, symbol: &str, value: &str, unit: &str) {
        self.input_rows.push(InputRow {
            label: label.to_owned(),
            symbol: symbol.to_owned(),
            value: value.to_owned(),
            unit: unit.to_owned(),
        });
    }

    /// Adds a result.
    pub fn result(&mut self, r: ResultRow) {
        self.results.push(r);
    }

    /// Adds a message.
    pub fn message(&mut self, text: impl Into<String>, status: Status) {
        self.messages.push(Message {
            text: text.into(),
            status,
        });
    }

    /// Takes the method and every formula of `generator` from
    /// `design::explain`.
    pub fn explained_by(mut self, generator: &str) -> Revision {
        self.method = super::explain::method(generator).to_owned();
        self.formulas = super::explain::formulas(generator)
            .map(|f| FormulaRow {
                id: f.id.to_owned(),
                formula: f.formula.to_owned(),
                symbols: f.symbols.to_owned(),
                source: f.source.to_owned(),
                limits: f.limits.to_owned(),
            })
            .collect();
        self
    }

    /// The worst state of its results and messages.
    pub fn verdict(&self) -> Status {
        self.results
            .iter()
            .map(|r| r.status)
            .chain(self.messages.iter().map(|m| m.status))
            .max_by_key(|s| s.rank())
            .unwrap_or(Status::Info)
    }

    /// The report as a self-contained HTML page.
    pub fn html(&self, name: &str) -> String {
        let e = html_escape;
        let mut h = String::new();
        let title = format!("{name} ({})", self.title);
        h.push_str("<!doctype html><html><head><meta charset=\"utf-8\"><title>");
        h.push_str(&e(&title));
        h.push_str(
            "</title><style>body{font-family:sans-serif;margin:2em;max-width:62em}\
             table{border-collapse:collapse}td,th{padding:2px 8px;text-align:left;vertical-align:top;border-bottom:1px solid #ddd}\
             code{white-space:pre-wrap}.ok{color:#1a7f37}.warning{color:#9a6700}.fail{color:#cf222e}</style></head><body>",
        );
        h.push_str(&format!(
            "<h1>{}</h1><p>Calculated {}</p><p>{}</p>",
            e(&title),
            e(&self.date),
            e(&self.method)
        ));
        if !self.note.is_empty() {
            h.push_str(&format!("<p><b>Note:</b> {}</p>", e(&self.note)));
        }
        h.push_str("<h2>Inputs</h2><table><tr><th>Input</th><th>Symbol</th><th>Value</th></tr>");
        for r in &self.input_rows {
            h.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>{} {}</td></tr>",
                e(&r.label),
                e(&r.symbol),
                e(&r.value),
                e(&r.unit)
            ));
        }
        h.push_str("</table><h2>Results</h2><table><tr><th>Result</th><th>Value</th><th>Formula with the numbers</th></tr>");
        for r in &self.results {
            h.push_str(&format!(
                "<tr class=\"{}\"><td>{}</td><td>{}</td><td><code>{}</code></td></tr>",
                status_class(r.status),
                e(&r.label),
                e(&r.value),
                e(&r.formula)
            ));
        }
        h.push_str("</table>");
        if !self.messages.is_empty() {
            h.push_str("<h2>Messages</h2><ul>");
            for m in &self.messages {
                h.push_str(&format!(
                    "<li class=\"{}\">{}</li>",
                    status_class(m.status),
                    e(&m.text)
                ));
            }
            h.push_str("</ul>");
        }
        for g in &self.graphs {
            h.push_str(&format!("<h3>{} ({})</h3>", e(&g.title), e(&g.y_unit)));
            h.push_str(&svg_graph(g));
        }
        if !self.formulas.is_empty() {
            h.push_str("<h2>Formulas and sources</h2><ul>");
            for f in &self.formulas {
                h.push_str(&format!(
                    "<li><b>{}</b>: <code>{}</code><br>{}<br><i>{}</i> {}</li>",
                    e(&f.id),
                    e(&f.formula),
                    e(&f.symbols),
                    e(&f.source),
                    e(&f.limits)
                ));
            }
            h.push_str("</ul>");
        }
        h.push_str("<p><small>Saved by 3DCadCraft with the model.</small></p></body></html>");
        h
    }

    /// The report's lines for a plain-text page (PDF): (text, heading, status).
    pub fn text_lines(&self, name: &str) -> Vec<(String, bool, Status)> {
        let mut out = vec![
            (format!("{name} ({})", self.title), true, Status::Info),
            (format!("Calculated {}", self.date), false, Status::Info),
        ];
        if !self.method.is_empty() {
            out.push((self.method.clone(), false, Status::Info));
        }
        if !self.note.is_empty() {
            out.push((format!("Note: {}", self.note), false, Status::Info));
        }
        out.push(("Inputs".into(), true, Status::Info));
        for r in &self.input_rows {
            let sym = if r.symbol.is_empty() {
                String::new()
            } else {
                format!(" ({})", r.symbol)
            };
            out.push((
                format!("{}{sym}: {} {}", r.label, r.value, r.unit)
                    .trim_end()
                    .to_owned(),
                false,
                Status::Info,
            ));
        }
        out.push(("Results".into(), true, Status::Info));
        for r in &self.results {
            out.push((format!("{}: {}", r.label, r.value), false, r.status));
            if !r.formula.is_empty() {
                out.push((format!("    {}", r.formula), false, Status::Info));
            }
        }
        if !self.messages.is_empty() {
            out.push(("Messages".into(), true, Status::Info));
            for m in &self.messages {
                out.push((m.text.clone(), false, m.status));
            }
        }
        for g in &self.graphs {
            let (lo, hi) = g.range();
            out.push((
                format!("{}: from {lo:.4} to {hi:.4} {}", g.title, g.y_unit),
                false,
                Status::Info,
            ));
        }
        if !self.formulas.is_empty() {
            out.push(("Formulas and sources".into(), true, Status::Info));
            for f in &self.formulas {
                out.push((format!("{}: {}", f.id, f.formula), false, Status::Info));
                if !f.symbols.is_empty() {
                    out.push((format!("    {}", f.symbols), false, Status::Info));
                }
                if !f.source.is_empty() {
                    out.push((
                        format!("    {} {}", f.source, f.limits),
                        false,
                        Status::Info,
                    ));
                }
            }
        }
        out
    }

    /// The report as a PDF (A4, through the drawings' writer); `font` is a
    /// TrueType font for the text.
    pub fn pdf(&self, name: &str, font: Option<Vec<u8>>) -> Result<Vec<u8>, String> {
        use crate::drawing::pdf::{Page, PdfOptions, write};
        use crate::drawing::sheet::{Anchor, Prim, Weight};
        let (w, h) = (210.0, 297.0);
        let (margin, size, lead) = (15.0, 2.5, 4.6);
        // About half the height per character of a proportional font.
        let per_line = ((w - 2.0 * margin) / (size * 0.62)) as usize;
        let mut pages = Vec::new();
        let mut prims = Vec::new();
        let mut y = h - margin;
        let mut new_page = |prims: &mut Vec<Prim>, y: &mut f64| {
            pages.push(Page {
                size: (w, h),
                prims: std::mem::take(prims),
            });
            *y = h - margin;
        };
        for (text, heading, status) in self.text_lines(name) {
            let height = if heading { size * 1.4 } else { size };
            if heading && y < h - margin - 1.0 {
                y -= lead * 0.6;
            }
            let mark = match status {
                Status::Fail => "[FAILS] ",
                Status::Warning => "[WARNING] ",
                Status::Ok => "[OK] ",
                Status::Info => "",
            };
            for piece in wrap(&format!("{mark}{text}"), per_line) {
                if y < margin + lead {
                    new_page(&mut prims, &mut y);
                }
                prims.push(Prim::Text {
                    at: [margin, y],
                    height,
                    text: piece,
                    anchor: Anchor::Left,
                    angle: 0.0,
                });
                y -= if heading { lead * 1.4 } else { lead };
            }
            if heading {
                prims.push(Prim::Line {
                    a: [margin, y + lead * 0.8],
                    b: [w - margin, y + lead * 0.8],
                    weight: Weight::Thin,
                });
            }
        }
        new_page(&mut prims, &mut y);
        write(&pages, font, PdfOptions::default())
    }
}

/// Splits `t` into lines of at most `n` characters at spaces.
fn wrap(t: &str, n: usize) -> Vec<String> {
    let n = n.max(10);
    let indent: String = t.chars().take_while(|c| *c == ' ').collect();
    let mut out = Vec::new();
    let mut line = String::new();
    for word in t.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > n {
            out.push(std::mem::take(&mut line));
            line.push_str(&indent);
        }
        if line.is_empty() || line == indent {
            if line.is_empty() {
                line.push_str(&indent);
            }
        } else {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.trim().is_empty() {
        out.push(line);
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

fn status_class(s: Status) -> &'static str {
    match s {
        Status::Info => "",
        Status::Ok => "ok",
        Status::Warning => "warning",
        Status::Fail => "fail",
    }
}

fn html_escape(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A curve as inline SVG (600 × 120, the zero line, the extremes written).
fn svg_graph(g: &Graph) -> String {
    let (w, h, pad) = (600.0, 120.0, 40.0);
    let (lo, hi) = g.range();
    let span = (hi - lo).max(1e-12);
    let x0 = g.points.first().map_or(0.0, |p| p[0]);
    let x1 = g.points.last().map_or(1.0, |p| p[0]);
    let xs = (x1 - x0).max(1e-12);
    let px = |x: f64| pad + (x - x0) / xs * (w - 2.0 * pad);
    let py = |y: f64| h - 10.0 - (y - lo) / span * (h - 20.0);
    let pts: Vec<String> = g
        .points
        .iter()
        .map(|p| format!("{:.1},{:.1}", px(p[0]), py(p[1])))
        .collect();
    format!(
        "<svg width=\"{w}\" height=\"{h}\" xmlns=\"http://www.w3.org/2000/svg\">\
         <rect width=\"{w}\" height=\"{h}\" fill=\"#f6f8fa\"/>\
         <line x1=\"{pad}\" x2=\"{}\" y1=\"{:.1}\" y2=\"{:.1}\" stroke=\"#999\"/>\
         <polyline fill=\"none\" stroke=\"#0969da\" stroke-width=\"1.5\" points=\"{}\"/>\
         <text x=\"2\" y=\"{:.1}\" font-size=\"10\">{hi:.3}</text><text x=\"2\" y=\"{:.1}\" font-size=\"10\">{lo:.3}</text>\
         <text x=\"{}\" y=\"12\" font-size=\"10\" text-anchor=\"end\">{}</text></svg>",
        w - pad,
        py(0.0),
        py(0.0),
        pts.join(" "),
        py(hi) + 4.0,
        py(lo),
        w - 4.0,
        html_escape(&g.y_unit)
    )
}

/// One row of a comparison of two revisions.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// Inputs, Results or Messages.
    pub group: &'static str,
    /// The row's label.
    pub label: String,
    /// The value in the older revision (empty: not there).
    pub a: String,
    /// The value in the newer one.
    pub b: String,
}

impl Change {
    /// Whether the two differ.
    pub fn changed(&self) -> bool {
        self.a != self.b
    }
}

/// Inputs and results of `a` and `b` side by side, by label (rows of either).
pub fn compare(a: &Revision, b: &Revision) -> Vec<Change> {
    let mut out = Vec::new();
    let mut pair = |group: &'static str, xa: Vec<(String, String)>, xb: Vec<(String, String)>| {
        let mut labels: Vec<String> = xa.iter().map(|x| x.0.clone()).collect();
        for (l, _) in &xb {
            if !labels.contains(l) {
                labels.push(l.clone());
            }
        }
        for l in labels {
            let find = |v: &[(String, String)]| {
                v.iter()
                    .find(|x| x.0 == l)
                    .map(|x| x.1.clone())
                    .unwrap_or_default()
            };
            out.push(Change {
                group,
                a: find(&xa),
                b: find(&xb),
                label: l,
            });
        }
    };
    let ins = |r: &Revision| {
        r.input_rows
            .iter()
            .map(|i| {
                (
                    i.label.clone(),
                    format!("{} {}", i.value, i.unit).trim().to_owned(),
                )
            })
            .collect::<Vec<_>>()
    };
    let res = |r: &Revision| {
        r.results
            .iter()
            .map(|i| (i.label.clone(), i.value.clone()))
            .collect::<Vec<_>>()
    };
    pair("Inputs", ins(a), ins(b));
    pair("Results", res(a), res(b));
    out
}

/// The time now as `YYYY-MM-DD HH:MM UTC`.
pub fn now_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    date_of(secs)
}

/// `secs` since 1970 as `YYYY-MM-DD HH:MM UTC` (H. Hinnant's days-to-civil
/// algorithm).
pub fn date_of(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let rest = secs % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}-{m:02}-{d:02} {:02}:{:02} UTC",
        rest / 3600,
        (rest % 3600) / 60
    )
}

/// A number without trailing zeros (3 decimals at most).
pub fn num(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The unit system a report shows its values in (the stored text is
/// metric: mm, N, MPa, N·m).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Units {
    /// As calculated: mm, N, MPa, N·m, kg.
    #[default]
    Metric,
    /// US customary: in, lbf, psi, lbf·ft, lb.
    UsCustomary,
}

/// Metric unit → (US unit, factor). Longest names first, so `N·mm` is not
/// read as `N`.
const US: &[(&str, &str, f64)] = &[
    ("kg/m³", "lb/ft³", 0.062_428),
    ("N·mm", "lbf·in", 0.008_850_75),
    ("N/mm", "lbf/in", 5.710_15),
    ("N·m", "lbf·ft", 0.737_562),
    ("MPa", "psi", 145.037_7),
    ("m/s", "ft/min", 196.850_4),
    ("µm", "in", 1.0 / 25_400.0),
    ("mm", "in", 1.0 / 25.4),
    ("kg", "lb", 2.204_623),
    ("N", "lbf", 0.224_809),
];

/// `text` with every "number unit" of a known metric unit converted to
/// `units` (4 significant digits); other text stays.
pub fn convert_text(text: &str, units: Units) -> String {
    if units == Units::Metric {
        return text.to_owned();
    }
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < c.len() {
        let starts = c[i].is_ascii_digit()
            || (c[i] == '-' && c.get(i + 1).is_some_and(char::is_ascii_digit));
        let after_word = i > 0 && (c[i - 1].is_alphanumeric() || c[i - 1] == '.');
        if !starts || after_word {
            out.push(c[i]);
            i += 1;
            continue;
        }
        let mut j = i + 1;
        while j < c.len() && (c[j].is_ascii_digit() || c[j] == '.') {
            j += 1;
        }
        if j + 1 < c.len() && (c[j] == 'e' || c[j] == 'E') {
            let mut k = j + 1;
            if c[k] == '-' || c[k] == '+' {
                k += 1;
            }
            if k < c.len() && c[k].is_ascii_digit() {
                j = k;
                while j < c.len() && c[j].is_ascii_digit() {
                    j += 1;
                }
            }
        }
        let number: String = c[i..j].iter().collect();
        let rest: String = c[j..].iter().collect();
        // "40.000 / 80.000 mm": the first of a pair takes the unit after the
        // second.
        if let Some(r) = rest.strip_prefix(" / ")
            && let Some(u) = unit_after_number(r)
            && let Ok(v) = number.parse::<f64>()
        {
            out.push_str(&significant(v * u.2, 4));
            i = j;
            continue;
        }
        let unit = rest.strip_prefix(' ').and_then(|r| {
            US.iter().find(|(m, ..)| {
                r.starts_with(m)
                    && !r[m.len()..]
                        .chars()
                        .next()
                        .is_some_and(|x| x.is_alphanumeric() || x == '/' || x == '·' || x == '³')
            })
        });
        match (number.parse::<f64>(), unit) {
            (Ok(v), Some((m, us, k))) => {
                out.push_str(&significant(v * k, 4));
                out.push(' ');
                out.push_str(us);
                i = j + 1 + m.chars().count();
            }
            _ => {
                out.push_str(&number);
                i = j;
            }
        }
    }
    out
}

/// The known unit after the number `r` starts with ("80.000 mm" → mm).
fn unit_after_number(r: &str) -> Option<&'static (&'static str, &'static str, f64)> {
    let k = r
        .char_indices()
        .find(|(_, ch)| !(ch.is_ascii_digit() || *ch == '.' || *ch == '-'))
        .map_or(r.len(), |x| x.0);
    if k == 0 {
        return None;
    }
    let r = r[k..].strip_prefix(' ')?;
    US.iter().find(|(m, ..)| {
        r.starts_with(m)
            && !r[m.len()..]
                .chars()
                .next()
                .is_some_and(|x| x.is_alphanumeric() || x == '/' || x == '·' || x == '³')
    })
}

/// `v` with `n` significant digits, without trailing zeros.
fn significant(v: f64, n: i32) -> String {
    if v == 0.0 || !v.is_finite() {
        return format!("{v}");
    }
    let mag = v.abs().log10().floor() as i32;
    if !(-4..9).contains(&mag) {
        return format!("{v:.3e}");
    }
    let dec = (n - 1 - mag).max(0) as usize;
    let s = format!("{v:.dec$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    } else {
        s
    }
}

/// The Shaft Generator's calculation as a revision: the inputs, the maxima
/// along the shaft, the fatigue check of NASA RP-1123 eq. 17 and the
/// diagrams. `inputs` is what the part stores (`design::Generator::Shaft`).
pub fn shaft_revision(
    design: &super::shaft::ShaftDesign,
    loads: &super::shaft_calc::ShaftLoads,
    inputs: serde_json::Value,
) -> Revision {
    use super::shaft_calc::{Load, ReducedStress, ShaftResults, SupportKind, calculate};
    let mut rev = Revision::new("Shaft", inputs).explained_by(super::explain::SHAFT);
    let m = &loads.material;
    rev.input("Sections", "", &design.sections.len().to_string(), "");
    rev.input("Length", "L", &num(design.length()), "mm");
    rev.input("Material", "", &m.name, "");
    rev.input("Ultimate Strength", "σu", &num(m.ultimate), "MPa");
    rev.input("Yield Strength", "σy", &num(m.yield_strength), "MPa");
    rev.input(
        "Fatigue Limit (polished specimen)",
        "σ'f",
        &num(m.fatigue_limit),
        "MPa",
    );
    rev.input("Modulus of Elasticity", "E", &num(m.e), "MPa");
    rev.input("Shear Modulus", "G", &num(m.g), "MPa");
    rev.input("Density", "ρ", &num(m.density), "kg/m³");
    rev.input(
        "Use Density",
        "",
        if loads.use_density { "yes" } else { "no" },
        "",
    );
    rev.input("Divisions", "", &loads.divisions.to_string(), "");
    rev.input(
        "Reduced Stress",
        "",
        match loads.reduced {
            ReducedStress::Hmh => "HMH",
            ReducedStress::Tresca => "Tresca",
        },
        "",
    );
    let f = &loads.fatigue;
    rev.input("Surface Factor", "ka", &num(f.surface), "");
    rev.input("Reliability", "kc", f.reliability.label(), "");
    rev.input("Temperature Factor", "kd", &num(f.temperature), "");
    rev.input("Other Factors", "kf·kg·kh·ki", &num(f.other), "");
    rev.input(
        "Stress Concentration (bending)",
        "Kt",
        &num(f.kt_bending),
        "",
    );
    rev.input("Notch Sensitivity", "q", &num(f.notch_sensitivity), "");
    rev.input("Required Safety", "FS", &num(f.safety), "");
    for (k, s) in loads.supports.iter().enumerate() {
        let kind = match s.kind {
            SupportKind::Fixed => "fixed",
            SupportKind::Free => "free",
        };
        rev.input(
            &format!("Support {}", k + 1),
            "z",
            &format!("{} ({kind})", num(s.z)),
            "mm",
        );
    }
    for (k, l) in loads.loads.iter().enumerate() {
        let (what, text) = match *l {
            Load::Radial { z, force, angle } => (
                "Radial Force",
                format!(
                    "{} N at z = {} mm, {}°",
                    num(force),
                    num(z),
                    num(angle.to_degrees())
                ),
            ),
            Load::Axial { z, force } => (
                "Axial Force",
                format!("{} N at z = {} mm", num(force), num(z)),
            ),
            Load::Continuous { z0, z1, q, angle } => (
                "Continuous Load",
                format!(
                    "{} N/mm from {} to {} mm, {}°",
                    num(q),
                    num(z0),
                    num(z1),
                    num(angle.to_degrees())
                ),
            ),
            Load::Torque { z, torque } => (
                "Torque",
                format!("{} N·m at z = {} mm", num(torque / 1000.0), num(z)),
            ),
            Load::Moment { z, moment, angle } => (
                "Bending Moment",
                format!(
                    "{} N·m at z = {} mm, {}°",
                    num(moment / 1000.0),
                    num(z),
                    num(angle.to_degrees())
                ),
            ),
        };
        rev.input(&format!("Load {}: {what}", k + 1), "", &text, "");
    }
    let r = match calculate(design, loads) {
        Ok(r) => r,
        Err(e) => {
            rev.message(format!("Shaft: {e}"), Status::Fail);
            return rev;
        }
    };
    let mx = ShaftResults::max_abs;
    let at_max = |v: &[f64]| {
        let i = v
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
            .map_or(0, |x| x.0);
        (
            r.z.get(i).copied().unwrap_or(0.0),
            r.d.get(i).copied().unwrap_or(0.0),
        )
    };
    rev.result(ResultRow::new("Mass", format!("{:.3} kg", r.mass)));
    let (zb, db) = at_max(&r.bending_stress);
    let mb =
        r.z.iter()
            .position(|z| *z == zb)
            .and_then(|i| r.moment.get(i))
            .copied()
            .unwrap_or(0.0);
    rev.result(
        ResultRow::new(
            "Bending Stress σb",
            format!("{:.2} MPa", mx(&r.bending_stress)),
        )
        .formula(format!(
            "σb = 32·M / (π·d³) = 32·{:.0} / (π·{}³) = {:.2} MPa at z = {zb:.1} mm",
            mb.abs(),
            num(db),
            mx(&r.bending_stress)
        )),
    );
    let (zt, dt) = at_max(&r.torsion_stress);
    let tt =
        r.z.iter()
            .position(|z| *z == zt)
            .and_then(|i| r.torque.get(i))
            .copied()
            .unwrap_or(0.0);
    rev.result(
        ResultRow::new(
            "Torsional Stress τt",
            format!("{:.2} MPa", mx(&r.torsion_stress)),
        )
        .formula(format!(
            "τt = 16·T / (π·d³) = 16·{:.0} / (π·{}³) = {:.2} MPa at z = {zt:.1} mm",
            tt.abs(),
            num(dt),
            mx(&r.torsion_stress)
        )),
    );
    rev.result(ResultRow::new(
        "Reduced Stress σred",
        format!("{:.2} MPa", mx(&r.reduced_stress)),
    ));
    rev.result(ResultRow::new(
        "Bending Moment",
        format!("{:.2} N·m", mx(&r.moment) / 1000.0),
    ));
    rev.result(ResultRow::new(
        "Shear Force",
        format!("{:.1} N", mx(&r.shear)),
    ));
    rev.result(ResultRow::new(
        "Deflection",
        format!("{:.2} µm", mx(&r.deflection) * 1000.0),
    ));
    rev.result(ResultRow::new("Angle of Twist", format!("{:.4}°", r.twist)));
    rev.result(ResultRow::new(
        "Critical Speed",
        r.critical_rpm.map_or("—".into(), |v| format!("{v:.0} rpm")),
    ));
    for (k, re) in r.reactions.iter().enumerate() {
        rev.result(ResultRow::new(
            format!("Support {} Reaction", k + 1),
            format!("Fy {:.1} N, Fx {:.1} N, Fz {:.1} N", re[0], re[1], re[2]),
        ));
    }
    let (fs, at) = r.min_safety();
    let need = loads.fatigue.safety;
    let ok = fs >= need;
    rev.result(
        ResultRow::new(
            "Fatigue Safety",
            if ok {
                format!("{fs:.2} ≥ {need:.2}: holds, at z = {at:.1} mm")
            } else {
                format!("{fs:.2} < {need:.2}: too weak, at z = {at:.1} mm")
            },
        )
        .formula("FS = π·d³ / (32·√((M/σf)² + ¾·(T/σy)²)), RP-1123 eq. 17")
        .status(if ok { Status::Ok } else { Status::Fail }),
    );
    let safety: Vec<f64> = r.safety.iter().map(|s| s.min(20.0)).collect();
    for (title, v, k, unit) in [
        ("Shear Force", &r.shear, 1.0, "N"),
        ("Bending Moment", &r.moment, 1e-3, "N·m"),
        ("Torque", &r.torque, 1e-3, "N·m"),
        ("Deflection", &r.deflection, 1e3, "µm"),
        ("Reduced Stress", &r.reduced_stress, 1.0, "MPa"),
        ("Fatigue Safety Factor (up to 20)", &safety, 1.0, ""),
    ] {
        rev.graphs
            .push(Graph::sampled(title, "mm", unit, &r.z, v, k, 200));
    }
    rev
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rev(v: f64) -> Revision {
        let mut r = Revision::new("Key", serde_json::json!({ "torque": v }));
        r.input("Torque", "T", &num(v), "N·m");
        r.result(
            ResultRow::new("Shear", format!("{:.1} MPa", v / 10.0)).status(if v < 500.0 {
                Status::Ok
            } else {
                Status::Fail
            }),
        );
        r
    }

    #[test]
    fn ids_are_never_reused_and_names_numbered() {
        let mut c = Calculations::default();
        let a = c.add(CalcRecord::new("design.key", "Key", rev(100.0)));
        let b = c.add(CalcRecord::new("design.key", "Key", rev(100.0)));
        assert_eq!((a, b), (1, 2));
        assert_eq!(c.get(b).unwrap().name, "Key2");
        c.remove(b);
        let d = c.add(CalcRecord::new("design.key", "Key", rev(100.0)));
        assert_eq!(d, 3);
        assert_eq!(c.get(d).unwrap().name, "Key2");
        assert!(c.rename(d, "Key1").is_err());
        assert!(c.rename(d, " ").is_err());
        c.rename(d, "Hub key").unwrap();
        assert_eq!(c.by_kind().len(), 1);
        assert_eq!(c.by_kind()[0].1.len(), 2);
    }

    #[test]
    fn state_follows_the_model_and_the_checks() {
        let r = CalcRecord::new("design.key", "Key", rev(100.0)).owned_by(Owner::occurrence(4));
        let now = serde_json::json!({ "torque": 100.0 });
        assert_eq!(r.state(Some(&now)), RecordState::Ok);
        let changed = serde_json::json!({ "torque": 120.0 });
        assert_eq!(r.state(Some(&changed)), RecordState::OutOfDate);
        assert_eq!(r.state(None), RecordState::Missing);
        let bad = CalcRecord::new("design.key", "Key", rev(900.0));
        assert_eq!(bad.state(None), RecordState::Fail);
    }

    #[test]
    fn revisions_compare_by_label() {
        let mut r = CalcRecord::new("design.key", "Key", rev(100.0));
        r.push_revision(rev(200.0));
        assert_eq!(r.revisions.len(), 2);
        let ch = compare(&r.revisions[0], &r.revisions[1]);
        assert!(ch.iter().all(Change::changed));
        assert_eq!(ch[0].a, "100 N·m");
        assert_eq!(ch[0].b, "200 N·m");
        r.replace_current(rev(300.0));
        assert_eq!(r.revisions.len(), 2);
        assert!(r.current().unwrap().inputs["torque"] == 300.0);
    }

    #[test]
    fn json_round_trip_and_old_files_without_it() {
        let mut c = Calculations::default();
        let mut rv = rev(100.0).explained_by(super::super::explain::KEY);
        rv.graphs.push(Graph::sampled(
            "M",
            "mm",
            "N·m",
            &[0.0, 1.0, 2.0],
            &[0.0, 3.0, 0.0],
            1.0,
            10,
        ));
        c.add(CalcRecord::new("design.key", "Key", rv).owned_by(Owner::item("Bolt1")));
        let text = serde_json::to_string(&c).unwrap();
        let back: Calculations = serde_json::from_str(&text).unwrap();
        assert_eq!(back, c);
        // An unknown status of a later build reads as Info.
        let s: Status = serde_json::from_str("\"Critical\"").unwrap();
        assert_eq!(s, Status::Info);
        let empty: Calculations = serde_json::from_str("{}").unwrap();
        assert!(empty.is_empty());
    }

    #[test]
    fn reports_carry_everything() {
        let mut rv = rev(100.0).explained_by(super::super::explain::KEY);
        rv.message("Warning: short key", Status::Warning);
        let html = rv.html("Key1");
        assert!(html.contains("Kimball"));
        assert!(html.contains("10.0 MPa"));
        assert!(html.contains("short key"));
        let pdf = rv.pdf("Key1", None).unwrap();
        assert!(pdf.starts_with(b"%PDF"));
        assert_eq!(rv.verdict(), Status::Warning);
    }

    #[test]
    fn units_convert_only_known_quantities() {
        let us = Units::UsCustomary;
        assert_eq!(convert_text("25.4 mm", us), "1 in");
        assert_eq!(
            convert_text("100 N·m, 10 MPa", us),
            "73.76 lbf·ft, 1450 psi"
        );
        assert_eq!(convert_text("J 0.351, M8, 2 × 3", us), "J 0.351, M8, 2 × 3");
        assert_eq!(convert_text("4.000 N/mm", us), "22.84 lbf/in");
        assert_eq!(convert_text("1500 rpm", us), "1500 rpm");
        assert_eq!(convert_text("25.4 / 50.8 mm", us), "1 / 2 in");
        assert_eq!(convert_text("25.4 mm", Units::Metric), "25.4 mm");
    }

    #[test]
    fn dates_are_civil() {
        assert_eq!(date_of(0), "1970-01-01 00:00 UTC");
        // 2026-11-23 12:34 UTC.
        assert_eq!(date_of(1_795_437_240), "2026-11-23 12:34 UTC");
    }

    #[test]
    fn graphs_keep_their_extremes() {
        let x: Vec<f64> = (0..1000).map(f64::from).collect();
        let y: Vec<f64> = x.iter().map(|v| -(v - 333.0).abs()).collect();
        let g = Graph::sampled("t", "mm", "", &x, &y, 1.0, 50);
        assert!(g.points.len() <= 60);
        assert!(g.points.iter().any(|p| p[0] == 333.0));
    }

    #[test]
    fn a_shaft_revision_has_results_and_graphs() {
        let d = super::super::shaft::ShaftDesign::starter();
        let loads = super::super::shaft_calc::ShaftLoads {
            supports: vec![
                super::super::shaft_calc::Support {
                    z: 10.0,
                    kind: super::super::shaft_calc::SupportKind::Fixed,
                },
                super::super::shaft_calc::Support {
                    z: d.length() - 10.0,
                    kind: super::super::shaft_calc::SupportKind::Free,
                },
            ],
            loads: vec![super::super::shaft_calc::Load::Radial {
                z: d.length() / 2.0,
                force: 1000.0,
                angle: 0.0,
            }],
            ..Default::default()
        };
        let r = shaft_revision(&d, &loads, serde_json::Value::Null);
        assert!(r.results.iter().any(|x| x.label == "Fatigue Safety"));
        assert_eq!(r.graphs.len(), 6);
        assert!(r.formulas.iter().any(|f| f.source.contains("RP-1123")));
    }
}
