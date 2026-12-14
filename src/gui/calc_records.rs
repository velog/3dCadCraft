//! Saved calculations in the browser and their report window (spec
//! 6.2-design-calculators §4c; data in `design::record`).
//!
//! - Every calculating generator's OK saves a record in the document it works
//!   in (the assembly), owned by the occurrences it made or edited; Edit's OK
//!   adds a revision to the record of that component. **Save Calculation** in
//!   a generator's Results keeps the calculation without OK (no owner).
//! - The browser's **Calculations** folder lists them by kind, each with its
//!   icon, name and state (OK / warning / fails / out of date / component
//!   missing). A click opens the read-only report; the menu offers Open,
//!   Recalculate, Edit in its generator, Rename, Delete, Export HTML / PDF and
//!   Compare Revisions.
//!
//! Another generator (Frame Analysis, Bolted Connection) needs three things:
//! build a `design::record::Revision`, add a `CalcRecord` with its owners
//! through [`CadCraftApp::calc_save`], and teach [`CadCraftApp::calc_input_now`]
//! (out of date) and [`revision_from_inputs`] (Recalculate) its kind.

use eframe::egui::{self, RichText};

use super::CadCraftApp;
use super::asm_planned::AsmPlanned;
use super::icons::Icon;
use super::part_planned::PartDialog;
use crate::design::explain;
use crate::design::record::{
    self, CalcRecord, Calculations, Owner, RecordState, Revision, Status, Units,
};
use crate::document::DocumentId;

/// The windows of saved calculations.
#[derive(Default)]
pub(super) struct CalcUi {
    /// The open report: document, record, revision shown.
    report: Option<(DocumentId, u32, usize)>,
    /// The comparison: document, record, older and newer revision.
    compare: Option<(DocumentId, u32, usize, usize)>,
    /// Rename: document, record, the text typed, focus asked.
    rename: Option<(DocumentId, u32, String, bool)>,
    /// Recalculate's question: document, record, the new revision.
    recalc: Option<(DocumentId, u32, Revision)>,
}

fn units_id() -> egui::Id {
    egui::Id::new("calc_report_units")
}

/// The unit system results are shown in.
pub(super) fn units(ctx: &egui::Context) -> Units {
    ctx.data(|d| d.get_temp(units_id())).unwrap_or_default()
}

/// The Results' unit drop-down (Metric / US Customary).
pub(super) fn units_combo(ui: &mut egui::Ui) {
    let mut u = units(ui.ctx());
    egui::ComboBox::from_id_salt("calc_units")
        .selected_text(unit_text(u))
        .show_ui(ui, |ui| {
            for v in [Units::Metric, Units::UsCustomary] {
                ui.selectable_value(&mut u, v, unit_text(v));
            }
        })
        .response
        .on_hover_text("The units the results are shown in (the calculation stays in mm, N, MPa)");
    ui.ctx().data_mut(|d| d.insert_temp(units_id(), u));
}

fn unit_text(u: Units) -> &'static str {
    match u {
        Units::Metric => "Metric (mm, N, MPa)",
        Units::UsCustomary => "US (in, lbf, psi)",
    }
}

fn save_id() -> egui::Id {
    egui::Id::new("calc_save_request")
}

/// Save Calculation pressed in a generator (taken by `calc_windows`).
pub(super) fn request_save(ctx: &egui::Context) {
    ctx.data_mut(|d| d.insert_temp(save_id(), true));
}

/// The command's kind of a generator panel (`design.shaft`…).
pub(super) fn kind_of(d: &PartDialog) -> Option<&'static str> {
    if super::shaft::is_shaft(d) {
        Some(explain::SHAFT)
    } else {
        super::explain::generator_of(d)
    }
}

/// The bolted connection owning record `rec` (`bolt:<id>`).
fn bolt_of(rec: &CalcRecord) -> Option<u32> {
    rec.owners
        .iter()
        .find_map(|o| o.item.as_deref()?.strip_prefix("bolt:")?.parse().ok())
}

pub(super) fn planned_of(command: &str) -> Option<AsmPlanned> {
    Some(match command {
        explain::GEARS => AsmPlanned::SpurGear,
        explain::KEY => AsmPlanned::Key,
        explain::BEARING => AsmPlanned::Bearing,
        explain::SPRING => AsmPlanned::CompressionSpring,
        explain::BEVEL => AsmPlanned::BevelGear,
        explain::WORM => AsmPlanned::WormGear,
        crate::design::explain_springs::EXTENSION => AsmPlanned::ExtensionSpring,
        crate::design::explain_springs::TORSION => AsmPlanned::TorsionSpring,
        crate::design::explain_springs::BELLEVILLE => AsmPlanned::BellevilleSpring,
        crate::design::explain_cams::DISC => AsmPlanned::DiscCam,
        crate::design::explain_cams::LINEAR => AsmPlanned::LinearCam,
        crate::design::explain_cams::CYLINDRICAL => AsmPlanned::CylindricalCam,
        crate::design::explain_cams::CLEVIS => AsmPlanned::ClevisPin,
        crate::design::explain_cams::SECURE => AsmPlanned::SecurePin,
        crate::design::explain_cams::RADIAL => AsmPlanned::RadialPin,
        crate::design::explain_belts::V_BELTS => AsmPlanned::VBelts,
        crate::design::explain_belts::SYNC_BELTS => AsmPlanned::SyncBelts,
        crate::design::explain_belts::CHAINS => AsmPlanned::RollerChains,
        crate::design::explain_beam::BEAM => AsmPlanned::BeamColumn,
        crate::design::explain_calcs::BUTT => AsmPlanned::ButtWeld,
        crate::design::explain_calcs::FILLET_PLANE => AsmPlanned::FilletWeldPlane,
        crate::design::explain_calcs::FILLET_SPATIAL => AsmPlanned::FilletWeldSpatial,
        crate::design::explain_calcs::PLUG => AsmPlanned::PlugWeld,
        crate::design::explain_calcs::SPOT => AsmPlanned::SpotWeld,
        crate::design::explain_calcs::PRESS => AsmPlanned::PressFit,
        crate::design::explain_calcs::CONE => AsmPlanned::ConeJoint,
        crate::design::explain_calcs::SCREW => AsmPlanned::PowerScrew,
        crate::design::explain_calcs::FITS => AsmPlanned::LimitsFits,
        crate::design::explain_mech::TOLERANCE => AsmPlanned::ToleranceCalc,
        crate::design::explain_mech::STACK => AsmPlanned::ToleranceAnalysis,
        crate::design::explain_mech::SPLIT_HUB => AsmPlanned::SeparatedHub,
        crate::design::explain_mech::SLOTTED_HUB => AsmPlanned::SlottedHub,
        crate::design::explain_mech::DRUM => AsmPlanned::DrumBrake,
        crate::design::explain_mech::DISC => AsmPlanned::DiscBrake,
        crate::design::explain_mech::CONE_BRAKE => AsmPlanned::ConeBrake,
        crate::design::explain_mech::BAND => AsmPlanned::BandBrake,
        crate::design::explain_mech::BEARING_CALC => AsmPlanned::BearingCalc,
        _ => return None,
    })
}

/// The generator's input of panel `d` as a record stores it: the shaft's
/// `design::Generator`, the other panels' `design::Element`.
fn dialog_inputs(d: &PartDialog) -> serde_json::Value {
    if super::shaft::is_shaft(d) {
        let g = crate::design::Generator::Shaft {
            design: d.shaft.design.clone(),
            loads: Some(d.shaft.loads.clone()),
        };
        return serde_json::to_value(g).unwrap_or_default();
    }
    let e = crate::design::Element {
        command: kind_of(d).unwrap_or_default().to_owned(),
        index: 0,
        values: d.values(),
        extra: if super::beam_window::is_beam(d) {
            d.beam.to_extra()
        } else if super::mech_calc::has_chain(d) {
            d.chain.to_extra()
        } else {
            Default::default()
        },
    };
    serde_json::to_value(e).unwrap_or_default()
}

/// The panel of a stored generator input (the Beam and Column Calculator's
/// supports and loads too).
fn dialog_from(p: AsmPlanned, e: &crate::design::Element) -> PartDialog {
    let mut d = PartDialog::from_values(p, &e.values);
    if p == AsmPlanned::BeamColumn
        && let Some(b) = super::beam_window::BeamList::from_extra(&e.extra)
    {
        d.beam = b;
    }
    if matches!(p, AsmPlanned::ToleranceCalc | AsmPlanned::ToleranceAnalysis) {
        if let Some(c) = super::mech_calc::ChainList::from_extra(&e.extra) {
            d.chain = c;
        } else if p == AsmPlanned::ToleranceAnalysis {
            d.chain.rows.clear();
        }
        // The stored members stand: the faces are not picked again.
        d.chain.seen = format!("{:?}", d.refs.get("stack").cloned().unwrap_or_default());
    }
    d
}

/// The calculation of panel `d` as a revision with `inputs`.
pub(super) fn revision_from_dialog(d: &PartDialog, inputs: serde_json::Value) -> Option<Revision> {
    if super::shaft::is_shaft(d) {
        return Some(record::shaft_revision(
            &d.shaft.design,
            &d.shaft.loads,
            inputs,
        ));
    }
    let g = super::explain::generator_of(d)?;
    let lines = super::gear_key::lines_of(d)?;
    let mut rev = Revision::new(d.kind.title(), inputs).explained_by(g);
    let beam = super::beam_window::is_beam(d);
    for v in d.values() {
        // Rows the chosen modes hide (a typed section's sizes under
        // Library) were no input of this calculation.
        if beam
            && (super::beam_window::tab_hidden(d, v.tab)
                || super::beam_window::row_hidden(d, v.tab, &v.label))
        {
            continue;
        }
        let e = explain::input(g, &v.label);
        let label = v.label.split(" (").next().unwrap_or(&v.label);
        let unit = e.map_or("", |e| e.unit);
        rev.input(
            label,
            e.map_or("", |e| e.symbol),
            &super::gear_key::value_text(d, &v),
            unit,
        );
    }
    if beam && !super::beam_window::tab_hidden(d, 1) {
        for (label, text) in d.beam.input_lines() {
            rev.input(&label, "", &text, "");
        }
    }
    if super::mech_calc::has_chain(d) {
        for (label, text) in d.chain.input_lines() {
            rev.input(&label, "", &text, "");
        }
    }
    if beam && let Ok(c) = super::beam_window::calculate(d, &d.beam) {
        rev.graphs = super::beam_window::graphs(&c);
    }
    rev.results = lines.rows;
    for w in lines.warnings {
        rev.message(w, Status::Warning);
    }
    if let Some(e) = lines.error {
        rev.message(e, Status::Fail);
    }
    if !lines.note.is_empty() {
        rev.message(lines.note, Status::Info);
    }
    Some(rev)
}

/// The calculation of stored `inputs` of `kind` made again (Recalculate of a
/// record without a component, and of one with: its current input).
pub(super) fn revision_from_inputs(
    kind: &str,
    inputs: &serde_json::Value,
) -> Result<Revision, String> {
    if kind == explain::SHAFT {
        let g: crate::design::Generator =
            serde_json::from_value(inputs.clone()).map_err(|e| format!("the stored shaft: {e}"))?;
        let crate::design::Generator::Shaft { design, loads } = g;
        return Ok(record::shaft_revision(
            &design,
            &loads.unwrap_or_default(),
            inputs.clone(),
        ));
    }
    if kind == record::FRAME_ANALYSIS {
        return Err("Simulate the simulation again, then Publish › Report adds a revision".into());
    }
    if kind == record::BOLTED {
        let c: crate::design::bolt::BoltCase = serde_json::from_value(inputs.clone())
            .map_err(|e| format!("the stored connection: {e}"))?;
        return Ok(super::bolted_calc::revision(&c));
    }
    let Some(p) = planned_of(kind) else {
        return Err(format!(
            "this build cannot calculate a {} again",
            record::kind_title(kind)
        ));
    };
    let e: crate::design::Element =
        serde_json::from_value(inputs.clone()).map_err(|e| format!("the stored input: {e}"))?;
    let d = dialog_from(p, &e);
    revision_from_dialog(&d, inputs.clone()).ok_or_else(|| "nothing to calculate".into())
}

fn state_color(s: RecordState) -> egui::Color32 {
    let t = super::theme::tokens();
    match s {
        RecordState::Ok => t.ok,
        RecordState::Warning | RecordState::OutOfDate => t.warning,
        RecordState::Fail | RecordState::Missing => t.error,
    }
}

fn status_color(s: Status) -> Option<egui::Color32> {
    let t = super::theme::tokens();
    match s {
        Status::Info => None,
        Status::Ok => Some(t.ok),
        Status::Warning => Some(t.warning),
        Status::Fail => Some(t.error),
    }
}

fn kind_icon(kind: &str) -> Icon {
    match kind {
        explain::SHAFT => Icon::Shaft,
        explain::GEARS => Icon::SpurGear,
        explain::KEY => Icon::KeyJoint,
        explain::BEARING => Icon::Bearing,
        explain::SPRING => Icon::CompSpring,
        explain::BEVEL => Icon::BevelGear,
        explain::WORM => Icon::WormGear,
        crate::design::explain_springs::EXTENSION => Icon::ExtSpring,
        crate::design::explain_springs::TORSION => Icon::TorsionSpring,
        crate::design::explain_springs::BELLEVILLE => Icon::Belleville,
        record::BOLTED => Icon::Bolt,
        record::FRAME_ANALYSIS => Icon::BeamColumn,
        crate::design::explain_beam::BEAM => Icon::BeamColumn,
        crate::design::explain_calcs::BUTT => Icon::ButtWeld,
        crate::design::explain_calcs::FILLET_PLANE => Icon::FilletWeld,
        crate::design::explain_calcs::FILLET_SPATIAL => Icon::FilletWeldSpatial,
        crate::design::explain_calcs::PLUG => Icon::PlugWeld,
        crate::design::explain_calcs::SPOT => Icon::SpotWeld,
        crate::design::explain_calcs::PRESS => Icon::PressFit,
        crate::design::explain_calcs::CONE => Icon::ConeJoint,
        crate::design::explain_calcs::SCREW => Icon::PowerScrew,
        crate::design::explain_calcs::FITS => Icon::LimitsFits,
        crate::design::explain_mech::TOLERANCE => Icon::ToleranceCalc,
        crate::design::explain_mech::STACK => Icon::ToleranceAnalysis,
        crate::design::explain_mech::SPLIT_HUB => Icon::SeparatedHub,
        crate::design::explain_mech::SLOTTED_HUB => Icon::SlottedHub,
        crate::design::explain_mech::DRUM => Icon::DrumBrake,
        crate::design::explain_mech::DISC => Icon::DiscBrake,
        crate::design::explain_mech::CONE_BRAKE => Icon::ConeBrake,
        crate::design::explain_mech::BAND => Icon::BandBrake,
        crate::design::explain_mech::BEARING_CALC => Icon::BearingCalc,
        _ => Icon::CalcReport,
    }
}

/// What the browser's menu of a record asked for.
enum Act {
    Open(u32),
    Recalc(u32),
    Edit(u32),
    Rename(u32),
    Delete(u32),
    Html(u32),
    Pdf(u32),
    Compare(u32),
}

impl CadCraftApp {
    /// The saved calculations of document `doc`.
    pub(super) fn calcs(&self, doc: DocumentId) -> Option<&Calculations> {
        Some(&self.project.document(doc)?.calculations)
    }

    /// Changes the calculations of `doc` as one Undo step (`label`).
    fn calcs_edit<R>(
        &mut self,
        doc: DocumentId,
        label: &str,
        f: impl FnOnce(&mut Calculations) -> Result<R, String>,
    ) -> Result<R, String> {
        let mut c = self.calcs(doc).ok_or("the document is gone")?.clone();
        let r = f(&mut c)?;
        self.history.break_coalescing();
        self.checkpoint(label);
        if let Some(d) = self.project.document_mut(doc) {
            d.calculations = c;
        }
        self.history.break_coalescing();
        Ok(r)
    }

    /// Saves `rec` in document `doc` without an Undo step of its own (the
    /// generator's OK made one); a record of the same kind already owned by
    /// its first owner gets `rec`'s revision instead. Returns the record id.
    pub(super) fn calc_save(&mut self, doc: DocumentId, rec: CalcRecord) -> Option<u32> {
        let c = &mut self.project.document_mut(doc)?.calculations;
        if let Some(o) = rec.owners.first()
            && let Some(id) = c
                .records
                .iter()
                .rev()
                .find(|r| r.kind == rec.kind && r.owners.contains(o))
                .map(|r| r.id)
            && let Some(r) = c.get_mut(id)
        {
            for o in &rec.owners {
                if !r.owners.contains(o) {
                    r.owners.push(o.clone());
                }
            }
            for v in rec.revisions {
                r.push_revision(v);
            }
            return Some(id);
        }
        Some(c.add(rec))
    }

    /// The input of record `rec`'s component as the model has it now (the
    /// JSON its generator stores), `None` when the component is gone. A
    /// component whose input this build cannot read counts as unchanged.
    pub(super) fn calc_input_now(
        &self,
        doc: DocumentId,
        rec: &CalcRecord,
    ) -> Option<serde_json::Value> {
        let stored = || rec.current().map(|r| r.inputs.clone());
        // A Frame Analysis report reads its simulation's inputs now.
        if rec.kind == record::FRAME_ANALYSIS {
            let item = rec.owners.iter().find_map(|o| o.item.clone())?;
            let a = match self.project.document(doc).map(|d| &d.data) {
                Some(crate::document::DocumentData::Assembly(a)) => a,
                _ => return stored(),
            };
            let sim = a
                .simulations
                .iter()
                .find(|s| super::frame_analysis::report_owner(&s.name) == item)?;
            return serde_json::to_value(sim.inputs()).ok();
        }
        if doc != self.part_id {
            return stored();
        }
        // A bolted connection's calculation reads the connection's inputs.
        if rec.kind == record::BOLTED {
            let id = bolt_of(rec)?;
            let b = self.assembly()?.bolts.iter().find(|b| b.id == id)?;
            return serde_json::to_value(b.calc.as_ref()?).ok();
        }
        for o in &rec.owners {
            if let Some(occ) = o.occurrence {
                let a = self.assembly()?;
                a.find(occ)?;
                if rec.kind == explain::SHAFT {
                    if let Some((_, design, loads)) = self.shaft_of(occ) {
                        let g = crate::design::Generator::Shaft { design, loads };
                        return serde_json::to_value(g).ok();
                    }
                } else if let Some((_, e)) = self.element_of(occ)
                    && e.command == rec.kind
                {
                    return serde_json::to_value(e).ok();
                }
            } else if let Some(d) = o.document {
                self.project.document(d)?;
            }
        }
        stored()
    }

    /// Opens the report window on record `id` of `doc` (its last revision).
    pub(super) fn calc_open(&mut self, doc: DocumentId, id: u32) {
        let n = self
            .calcs(doc)
            .and_then(|c| c.get(id))
            .map_or(0, |r| r.revisions.len().saturating_sub(1));
        self.calc.report = Some((doc, id, n));
    }

    /// Record `rec`'s state now.
    pub(super) fn calc_state(&self, doc: DocumentId, rec: &CalcRecord) -> RecordState {
        rec.state(self.calc_input_now(doc, rec).as_ref())
    }

    /// The calculation after a generator's OK: the components it made (new
    /// occurrences since `before`) or edited own the record.
    pub(super) fn calc_after_ok(&mut self, d: &PartDialog, before: &[u32]) {
        let Some(kind) = kind_of(d) else {
            return;
        };
        let doc = self.part_id;
        let Some(a) = self.assembly() else {
            return;
        };
        let mut occs: Vec<u32> = d.element_edit.iter().map(|(o, _)| *o).collect();
        if let Some((_, o)) = d.shaft.editing {
            occs.push(o);
        }
        if occs.is_empty() {
            occs = a
                .occurrences
                .iter()
                .map(|o| o.id)
                .filter(|id| !before.contains(id))
                .collect();
        }
        let name = occs
            .first()
            .and_then(|&o| a.find(o))
            .map_or_else(|| d.kind.title().to_owned(), |o| o.name.clone());
        let mut owners: Vec<Owner> = occs.iter().map(|&o| Owner::occurrence(o)).collect();
        for &o in &occs {
            if let Some(x) = a.find(o)
                && x.component.library.is_none()
            {
                owners.push(Owner::document(x.component.base().document));
            }
        }
        let probe = CalcRecord {
            owners: owners.clone(),
            ..CalcRecord::new(kind, &name, Revision::default())
        };
        let inputs = self
            .calc_input_now(doc, &probe)
            .filter(|v| !v.is_null())
            .unwrap_or_else(|| dialog_inputs(d));
        let Some(rev) = revision_from_dialog(d, inputs) else {
            return;
        };
        let mut rec = CalcRecord::new(kind, &name, rev);
        rec.owners = owners;
        self.calc_save(doc, rec);
    }

    /// OK of the Beam and Column Calculator: the panel's calculation as a
    /// record owned by frame member `member` (an occurrence of the active
    /// assembly; a member of a frame subassembly names the record only), a
    /// new revision of the member's last one. One Undo step; the record's
    /// name.
    pub(super) fn beam_save(
        &mut self,
        d: &PartDialog,
        member: Option<u32>,
    ) -> Result<String, String> {
        let kind = crate::design::explain_beam::BEAM;
        let rev = revision_from_dialog(d, dialog_inputs(d)).ok_or("nothing to calculate")?;
        let pick = d
            .picks_of("member")
            .first()
            .map(|w| super::frame_select::pick_name(w).to_owned());
        let owner = member.filter(|&o| {
            self.assembly()
                .and_then(|a| a.find(o))
                .is_some_and(|x| Some(&x.name) == pick.as_ref())
        });
        let name = pick.unwrap_or_else(|| d.kind.title().to_owned());
        let doc = self.part_id;
        let title = d.kind.title();
        self.calcs_edit(doc, title, |c| {
            if let Some(o) = owner {
                let who = Owner::occurrence(o);
                if let Some(id) = c
                    .records
                    .iter()
                    .rev()
                    .find(|r| r.kind == kind && r.owners.contains(&who))
                    .map(|r| r.id)
                    && let Some(r) = c.get_mut(id)
                {
                    r.push_revision(rev);
                    return Ok(r.name.clone());
                }
                let id = c.add(CalcRecord::new(kind, &name, rev).owned_by(who));
                return Ok(c.get(id).map(|r| r.name.clone()).unwrap_or_default());
            }
            let id = c.add(CalcRecord::new(kind, &name, rev));
            Ok(c.get(id).map(|r| r.name.clone()).unwrap_or_default())
        })
    }

    /// Save Calculation of the open generator: a record without a component
    /// (the panel's values, not applied to the model). One Undo step.
    fn calc_save_dialog(&mut self) {
        let Some(d) = self.part_planned.clone() else {
            return;
        };
        self.calc_save_from(
            &d,
            "Saved from the open generator; not applied to the model",
        );
    }

    /// A record of panel `d`'s calculation without a component, its
    /// revision noted `note`; one Undo step. False when nothing was saved.
    pub(super) fn calc_save_from(&mut self, d: &PartDialog, note: &str) -> bool {
        let Some(kind) = kind_of(d) else {
            return false;
        };
        let Some(mut rev) = revision_from_dialog(d, dialog_inputs(d)) else {
            return false;
        };
        rev.note = note.into();
        let title = d.kind.title().to_owned();
        let doc = self.part_id;
        let r = self.calcs_edit(doc, "Save Calculation", |c| {
            let id = c.add(CalcRecord::new(kind, &title, rev));
            Ok(c.get(id).map(|r| r.name.clone()).unwrap_or_default())
        });
        let ok = r.is_ok();
        self.file_status = Some(match r {
            Ok(n) => Ok(format!("Save Calculation: {n} kept in Calculations")),
            Err(e) => Err(format!("Save Calculation: {e}")),
        });
        ok
    }

    /// Calculation Report... of a component: the newest record it owns (a
    /// component placed before records existed gets one from its stored input).
    pub(super) fn element_report(&mut self, occ: u32) {
        let doc = self.part_id;
        let owner = Owner::occurrence(occ);
        if let Some(r) = self.calcs(doc).and_then(|c| c.latest_of(&owner)) {
            self.calc.report = Some((doc, r.id, r.revisions.len().saturating_sub(1)));
            return;
        }
        let (kind, inputs) = if let Some((_, e)) = self.element_of(occ) {
            (
                e.command.clone(),
                serde_json::to_value(&e).unwrap_or_default(),
            )
        } else if let Some((_, design, loads)) = self.shaft_of(occ) {
            let g = crate::design::Generator::Shaft { design, loads };
            (
                explain::SHAFT.to_owned(),
                serde_json::to_value(g).unwrap_or_default(),
            )
        } else {
            return;
        };
        let rev = match revision_from_inputs(&kind, &inputs) {
            Ok(r) => r,
            Err(e) => {
                self.file_status = Some(Err(format!("Calculation Report: {e}")));
                return;
            }
        };
        let name = self
            .assembly()
            .and_then(|a| a.find(occ))
            .map_or_else(String::new, |o| o.name.clone());
        let rec = CalcRecord::new(&kind, &name, rev).owned_by(owner);
        if let Ok(id) = self.calcs_edit(doc, "Calculation Report", |c| Ok(c.add(rec))) {
            self.calc.report = Some((doc, id, 0));
        }
    }

    /// Whether occurrence `occ` has a calculation to report.
    pub(super) fn has_calc_report(&self, occ: u32) -> bool {
        self.element_of(occ).is_some()
            || self.shaft_of(occ).is_some()
            || self
                .calcs(self.part_id)
                .is_some_and(|c| c.latest_of(&Owner::occurrence(occ)).is_some())
    }

    /// The browser's Calculations folder of document `doc`: a sub-folder per
    /// kind, each record with its icon, name and state.
    pub(super) fn calcs_tree(&mut self, ui: &mut egui::Ui, doc: DocumentId) {
        let Some(c) = self.calcs(doc) else {
            return;
        };
        if c.is_empty() {
            return;
        }
        type Row = (u32, String, RecordState, usize);
        let folders: Vec<(String, String, Vec<Row>)> = c
            .by_kind()
            .into_iter()
            .map(|(k, rs)| {
                (
                    k.to_owned(),
                    record::kind_title(k),
                    rs.iter()
                        .map(|r| {
                            (
                                r.id,
                                r.name.clone(),
                                self.calc_state(doc, r),
                                r.revisions.len(),
                            )
                        })
                        .collect(),
                )
            })
            .collect();
        let open = self.calc.report.map(|(_, id, _)| id);
        let mut act = None;
        super::asm_browser::fold(ui, ("calc_folder", format!("{doc:?}")), false, |ui| {
            super::panels::tree_icon(ui, Icon::CalcReport);
            ui.label(super::i18n::tr("Calculations").into_owned());
        })
        .body(|ui| {
            for (kind, title, rows) in &folders {
                super::asm_browser::fold(ui, ("calc_kind", kind.as_str()), true, |ui| {
                    super::panels::tree_icon(ui, kind_icon(kind));
                    ui.label(super::i18n::tr(title).into_owned());
                })
                .body(|ui| {
                    for (id, name, state, revs) in rows {
                        ui.horizontal(|ui| {
                            super::panels::tree_icon(ui, kind_icon(kind));
                            // The state first: a long name is cut at the panel's edge.
                            ui.label(
                                RichText::new(state.label())
                                    .color(state_color(*state))
                                    .small(),
                            );
                            let r = ui.selectable_label(open == Some(*id), name);
                            let r = r.on_hover_text(format!(
                                "{name}: {}, {revs} revision{}. Click: the report",
                                state.label(),
                                if *revs == 1 { "" } else { "s" }
                            ));
                            if r.clicked() {
                                act = Some(Act::Open(*id));
                            }
                            r.context_menu(|ui| {
                                let mut b = |ui: &mut egui::Ui, t: &str, a: Act| {
                                    if ui.button(t).clicked() {
                                        act = Some(a);
                                        ui.close();
                                    }
                                };
                                b(ui, "Open", Act::Open(*id));
                                b(ui, "Recalculate...", Act::Recalc(*id));
                                b(ui, "Edit in Generator...", Act::Edit(*id));
                                ui.separator();
                                b(ui, "Rename", Act::Rename(*id));
                                b(ui, "Delete", Act::Delete(*id));
                                ui.separator();
                                b(ui, "Export HTML...", Act::Html(*id));
                                b(ui, "Export PDF...", Act::Pdf(*id));
                                if *revs > 1 {
                                    b(ui, "Compare Revisions...", Act::Compare(*id));
                                }
                            });
                        });
                    }
                });
            }
        });
        if let Some(a) = act {
            self.calc_act(doc, a);
        }
    }

    fn calc_act(&mut self, doc: DocumentId, a: Act) {
        let last = |s: &Self, id: u32| {
            s.calcs(doc)
                .and_then(|c| c.get(id))
                .map_or(0, |r| r.revisions.len().saturating_sub(1))
        };
        match a {
            Act::Open(id) => self.calc.report = Some((doc, id, last(self, id))),
            Act::Recalc(id) => self.calc_recalculate(doc, id),
            Act::Edit(id) => self.calc_edit_generator(doc, id),
            Act::Rename(id) => {
                let name = self
                    .calcs(doc)
                    .and_then(|c| c.get(id))
                    .map(|r| r.name.clone())
                    .unwrap_or_default();
                self.calc.rename = Some((doc, id, name, false));
            }
            Act::Delete(id) => {
                let r = self.calcs_edit(doc, "Delete Calculation", |c| {
                    c.remove(id)
                        .map(|r| r.name)
                        .ok_or_else(|| "it is gone".into())
                });
                if self.calc.report.is_some_and(|(_, i, _)| i == id) {
                    self.calc.report = None;
                }
                self.file_status = Some(match r {
                    Ok(n) => Ok(format!(
                        "Delete Calculation: {n} deleted (Undo brings it back)"
                    )),
                    Err(e) => Err(format!("Delete Calculation: {e}")),
                });
            }
            Act::Html(id) => self.calc_export(doc, id, last(self, id), false),
            Act::Pdf(id) => self.calc_export(doc, id, last(self, id), true),
            Act::Compare(id) => {
                let n = last(self, id);
                self.calc.compare = Some((doc, id, n.saturating_sub(1), n));
            }
        }
    }

    /// Recalculate: the calculation made again from the component's input
    /// as it is now (or the stored input of a record without one); the
    /// question whether to keep the old one as a revision follows.
    fn calc_recalculate(&mut self, doc: DocumentId, id: u32) {
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            return;
        };
        let Some(inputs) = self.calc_input_now(doc, &rec) else {
            self.file_status = Some(Err(format!(
                "Recalculate: the component of {} is gone",
                rec.name
            )));
            return;
        };
        match revision_from_inputs(&rec.kind, &inputs) {
            Ok(r) => self.calc.recalc = Some((doc, id, r)),
            Err(e) => self.file_status = Some(Err(format!("Recalculate: {e}"))),
        }
    }

    /// Edit in Generator: the generator opens on the component's input, else
    /// on the record's stored input.
    fn calc_edit_generator(&mut self, doc: DocumentId, id: u32) {
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            return;
        };
        if rec.kind == record::BOLTED {
            match bolt_of(&rec).filter(|b| {
                doc == self.part_id
                    && self
                        .assembly()
                        .is_some_and(|a| a.bolts.iter().any(|x| x.id == *b))
            }) {
                Some(b) => self.bolt_edit(b),
                None => {
                    self.file_status = Some(Err(
                        "Edit in Generator: the bolted connection is gone".into()
                    ))
                }
            }
            return;
        }
        if doc == self.part_id
            && let Some(occ) = rec.owners.iter().find_map(|o| o.occurrence)
            && self.assembly().and_then(|a| a.find(occ)).is_some()
        {
            if rec.kind == explain::SHAFT && self.shaft_of(occ).is_some() {
                self.shaft_edit(occ);
                return;
            }
            if self.element_of(occ).is_some() {
                self.element_edit(occ);
                return;
            }
        }
        let Some(inputs) = rec.current().map(|r| r.inputs.clone()) else {
            return;
        };
        if rec.kind == explain::SHAFT {
            if let Ok(crate::design::Generator::Shaft { design, loads }) =
                serde_json::from_value(inputs)
            {
                let mut d = PartDialog::new(AsmPlanned::Shaft);
                d.shaft.design = design;
                if let Some(l) = loads {
                    d.shaft.loads = l;
                }
                d.active = None;
                self.part_planned = Some(d);
            }
            return;
        }
        let (Some(p), Ok(e)) = (
            planned_of(&rec.kind),
            serde_json::from_value::<crate::design::Element>(inputs),
        ) else {
            self.file_status = Some(Err(format!(
                "Edit in Generator: no generator for {}",
                record::kind_title(&rec.kind)
            )));
            return;
        };
        let mut d = dialog_from(p, &e);
        d.active = None;
        self.part_planned = Some(d);
    }

    /// Writes revision `rev` of record `id` as HTML or PDF next to the file.
    fn calc_export(&mut self, doc: DocumentId, id: u32, rev: usize, pdf: bool) {
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            return;
        };
        let Some(r) = rec.revisions.get(rev) else {
            return;
        };
        let dir = std::path::Path::new(self.file_path.trim())
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .map_or_else(std::env::temp_dir, std::path::Path::to_path_buf);
        let stem: String = rec
            .name
            .chars()
            .map(|c| if c.is_alphanumeric() { c } else { '_' })
            .collect();
        let suffix = if rec.revisions.len() > 1 {
            format!("-rev{}", rev + 1)
        } else {
            String::new()
        };
        let what = if pdf { "Export PDF" } else { "Export HTML" };
        let path = dir.join(format!(
            "{stem}{suffix}-calculation.{}",
            if pdf { "pdf" } else { "html" }
        ));
        let bytes = if pdf {
            let font = egui::FontDefinitions::default()
                .font_data
                .get(super::theme::SHEET_FONT)
                .map(|f| f.font.to_vec());
            r.pdf(&rec.name, font)
        } else {
            let mut h = r.html(&rec.name);
            if let Some(c) = checked_against(&rec.kind) {
                h = h.replacen("</h1>", &format!("</h1><p class=\"ok\">{c}</p>"), 1);
            }
            Ok(h.into_bytes())
        };
        let res = bytes.and_then(|b| std::fs::write(&path, b).map_err(|e| e.to_string()));
        self.file_status = Some(match res {
            Ok(()) => Ok(format!("{what}: written to {}", path.display())),
            Err(e) => Err(format!("{what}: {e}")),
        });
    }

    /// The windows of saved calculations (report, comparison, rename,
    /// Recalculate's question) and Save Calculation's request.
    pub(super) fn calc_windows(&mut self, ctx: &egui::Context) {
        if ctx
            .data_mut(|d| d.remove_temp::<bool>(save_id()))
            .unwrap_or(false)
        {
            self.calc_save_dialog();
        }
        self.calc_report_window(ctx);
        self.calc_compare_window(ctx);
        self.calc_rename_window(ctx);
        self.calc_recalc_window(ctx);
    }

    fn calc_report_window(&mut self, ctx: &egui::Context) {
        let Some((doc, id, mut rev)) = self.calc.report else {
            return;
        };
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            self.calc.report = None;
            return;
        };
        rev = rev.min(rec.revisions.len().saturating_sub(1));
        let Some(r) = rec.revisions.get(rev).cloned() else {
            return;
        };
        let state = self.calc_state(doc, &rec);
        let mut open = true;
        let mut act = None;
        let title = format!("Calculation Report: {}", rec.name);
        let w = egui::Window::new(title.as_str())
            .id(egui::Id::new("calc_record_window"))
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_size([640.0, 600.0]);
        self.layout
            .place("calc_report", ctx.content_rect(), true, w)
            .show(ctx, |ui| {
                egui::Panel::bottom("calc_record_buttons").show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let mut b = |ui: &mut egui::Ui, t: &str, tip: &str, a: Act| {
                            if ui.button(t).on_hover_text(tip).clicked() {
                                act = Some(a);
                            }
                        };
                        b(ui, "Recalculate...", "The calculation again with the model as it is now", Act::Recalc(id));
                        b(ui, "Edit in Generator...", "Opens the generator on these values", Act::Edit(id));
                        b(ui, "Export HTML...", "Writes this revision next to the file", Act::Html(id));
                        b(ui, "Export PDF...", "Writes this revision as a PDF next to the file", Act::Pdf(id));
                        if rec.revisions.len() > 1 {
                            b(ui, "Compare...", "This revision beside another", Act::Compare(id));
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    super::panels::tree_icon(ui, kind_icon(&rec.kind));
                    ui.label(RichText::new(&r.title).strong());
                    ui.label(RichText::new(state.label()).color(state_color(state)));
                    if rec.revisions.len() > 1 {
                        egui::ComboBox::from_id_salt("calc_record_rev")
                            .selected_text(format!("Revision {} of {}", rev + 1, rec.revisions.len()))
                            .show_ui(ui, |ui| {
                                for (k, x) in rec.revisions.iter().enumerate() {
                                    ui.selectable_value(&mut rev, k, format!("Revision {}: {}", k + 1, x.date));
                                }
                            });
                    }
                    units_combo(ui);
                });
                ui.label(RichText::new(format!("Calculated {}", r.date)).weak());
                if state == RecordState::OutOfDate {
                    ui.colored_label(
                        super::theme::tokens().warning,
                        "The component's input has changed since: Recalculate to bring the calculation up to date",
                    );
                }
                egui::ScrollArea::vertical().show(ui, |ui| report_body(ui, &rec.kind, &r));
            });
        if !open {
            self.calc.report = None;
            return;
        }
        if let Some(x) = &mut self.calc.report {
            x.2 = rev;
        }
        match act {
            Some(Act::Html(_)) => self.calc_export(doc, id, rev, false),
            Some(Act::Pdf(_)) => self.calc_export(doc, id, rev, true),
            Some(Act::Compare(_)) => {
                let other = if rev == 0 { 1 } else { rev - 1 };
                self.calc.compare = Some((doc, id, other.min(rev), other.max(rev)));
            }
            Some(a) => self.calc_act(doc, a),
            None => {}
        }
    }

    fn calc_compare_window(&mut self, ctx: &egui::Context) {
        let Some((doc, id, mut a, mut b)) = self.calc.compare else {
            return;
        };
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            self.calc.compare = None;
            return;
        };
        let n = rec.revisions.len();
        if n < 2 {
            self.calc.compare = None;
            return;
        }
        let mut open = true;
        let mut only = ctx
            .data(|d| d.get_temp::<bool>(egui::Id::new("calc_compare_only")))
            .unwrap_or(true);
        let w = egui::Window::new(format!("Compare Revisions: {}", rec.name))
            .id(egui::Id::new("calc_compare_window"))
            .open(&mut open)
            .resizable(true)
            .collapsible(false)
            .default_size([620.0, 480.0]);
        self.layout
            .place("calc_compare", ctx.content_rect(), true, w)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    let pick = |ui: &mut egui::Ui, salt: &str, v: &mut usize| {
                        egui::ComboBox::from_id_salt(salt)
                            .selected_text(format!("Revision {}", *v + 1))
                            .show_ui(ui, |ui| {
                                for (k, x) in rec.revisions.iter().enumerate() {
                                    ui.selectable_value(
                                        v,
                                        k,
                                        format!("Revision {}: {}", k + 1, x.date),
                                    );
                                }
                            });
                    };
                    pick(ui, "calc_cmp_a", &mut a);
                    ui.label("with");
                    pick(ui, "calc_cmp_b", &mut b);
                    ui.checkbox(&mut only, "Only what changed");
                });
                let (ra, rb) = (&rec.revisions[a.min(n - 1)], &rec.revisions[b.min(n - 1)]);
                let changes = record::compare(ra, rb);
                let u = units(ui.ctx());
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("calc_compare_grid")
                        .num_columns(3)
                        .striped(true)
                        .show(ui, |ui| {
                            ui.label(RichText::new("").strong());
                            ui.label(
                                RichText::new(format!("Revision {} ({})", a + 1, ra.date)).strong(),
                            );
                            ui.label(
                                RichText::new(format!("Revision {} ({})", b + 1, rb.date)).strong(),
                            );
                            ui.end_row();
                            let mut group = "";
                            for c in &changes {
                                if only && !c.changed() {
                                    continue;
                                }
                                if c.group != group {
                                    group = c.group;
                                    ui.label(RichText::new(group).strong());
                                    ui.end_row();
                                }
                                ui.label(&c.label);
                                let col = |t: String| {
                                    if c.changed() {
                                        RichText::new(t).color(super::theme::tokens().warning)
                                    } else {
                                        RichText::new(t)
                                    }
                                };
                                ui.label(col(record::convert_text(&c.a, u)));
                                ui.label(col(record::convert_text(&c.b, u)));
                                ui.end_row();
                            }
                        });
                    if changes.iter().all(|c| !c.changed()) {
                        ui.label(RichText::new("The two revisions are the same").weak());
                    }
                });
            });
        ctx.data_mut(|d| d.insert_temp(egui::Id::new("calc_compare_only"), only));
        self.calc.compare = open.then_some((doc, id, a, b));
    }

    fn calc_rename_window(&mut self, ctx: &egui::Context) {
        let Some((doc, id, mut text, focused)) = self.calc.rename.take() else {
            return;
        };
        let mut done = None;
        let mut open = true;
        egui::Window::new("Rename Calculation")
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .id(egui::Id::new("calc_rename_window"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                let r = ui.text_edit_singleline(&mut text);
                if !focused {
                    super::valuefield::focus_all(ui.ctx(), &r, &text);
                }
                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                ui.horizontal(|ui| {
                    if ui.add(super::theme::ok_button("OK")).clicked() || enter {
                        done = Some(true);
                    }
                    if ui.button("Cancel").clicked() {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) => {
                let t = text.clone();
                if let Err(e) = self.calcs_edit(doc, "Rename Calculation", |c| c.rename(id, &t)) {
                    self.file_status = Some(Err(format!("Rename Calculation: {e}")));
                    self.calc.rename = Some((doc, id, text, true));
                }
            }
            Some(false) => {}
            None if open => self.calc.rename = Some((doc, id, text, true)),
            None => {}
        }
    }

    fn calc_recalc_window(&mut self, ctx: &egui::Context) {
        let Some((doc, id, rev)) = self.calc.recalc.take() else {
            return;
        };
        let Some(rec) = self.calcs(doc).and_then(|c| c.get(id)).cloned() else {
            return;
        };
        let changes = rec
            .current()
            .map(|c| {
                record::compare(c, &rev)
                    .into_iter()
                    .filter(|c| c.changed())
                    .count()
            })
            .unwrap_or(0);
        let mut choice = None;
        let mut open = true;
        let mut cancel = false;
        egui::Window::new(format!("Recalculate {}", rec.name))
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .id(egui::Id::new("calc_recalc_window"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .show(ctx, |ui| {
                ui.label(if changes == 0 {
                    "The new calculation gives the same inputs and results.".to_owned()
                } else {
                    format!("The new calculation differs in {changes} input or result rows.")
                });
                ui.label(format!(
                    "The new result: {}",
                    match rev.verdict() {
                        Status::Fail => "a check fails",
                        Status::Warning => "with warnings",
                        _ => "every check holds",
                    }
                ));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui
                        .button("Keep Old as Revision")
                        .on_hover_text(
                            "Adds the new calculation; the old one stays to compare with",
                        )
                        .clicked()
                    {
                        choice = Some(true);
                    }
                    if ui
                        .button("Replace")
                        .on_hover_text("The new calculation takes the current one's place")
                        .clicked()
                    {
                        choice = Some(false);
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        match choice {
            Some(keep) => {
                let n = rec.revisions.len();
                let r = self.calcs_edit(doc, "Recalculate", |c| {
                    let r = c.get_mut(id).ok_or("it is gone")?;
                    if keep {
                        r.push_revision(rev);
                    } else {
                        r.replace_current(rev);
                    }
                    Ok(r.revisions.len())
                });
                match r {
                    Ok(len) => {
                        self.calc.report = Some((doc, id, len.saturating_sub(1)));
                        self.file_status = Some(Ok(format!(
                            "Recalculate: {} {}",
                            rec.name,
                            if keep && len > n {
                                format!("has revision {len}")
                            } else {
                                "replaced".into()
                            }
                        )));
                    }
                    Err(e) => self.file_status = Some(Err(format!("Recalculate: {e}"))),
                }
            }
            None if open && !cancel => self.calc.recalc = Some((doc, id, rev)),
            None => {}
        }
    }
}

/// A revision's report: inputs, results (the formula with the numbers on
/// hover and under each), messages, graphs, the method, formulas and sources.
fn report_body(ui: &mut egui::Ui, kind: &str, r: &Revision) {
    let u = units(ui.ctx());
    if let Some(v) = checked_against(kind) {
        ui.add(egui::Label::new(RichText::new(v).small().color(super::theme::tokens().ok)).wrap())
            .on_hover_text(
                "The calculator's reference cases (tests/data/calc_reference): the worked examples of its sources,                  catalogue numbers and Inventor's results for the same inputs, each within its stated tolerance",
            );
    }
    if !r.note.is_empty() {
        ui.label(RichText::new(&r.note).italics());
    }
    egui::CollapsingHeader::new(RichText::new("Inputs").strong())
        .id_salt("calc_rep_inputs")
        .default_open(true)
        .show(ui, |ui| {
            egui::Grid::new("calc_rep_inputs_grid")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    for i in &r.input_rows {
                        ui.label(&i.label);
                        ui.label(RichText::new(&i.symbol).italics());
                        let v = format!("{} {}", i.value, i.unit);
                        ui.label(record::convert_text(v.trim(), u));
                        ui.end_row();
                    }
                });
        });
    egui::CollapsingHeader::new(RichText::new("Results").strong())
        .id_salt("calc_rep_results")
        .default_open(true)
        .show(ui, |ui| {
            for x in &r.results {
                let text = RichText::new(format!(
                    "{}: {}",
                    x.label,
                    record::convert_text(&x.value, u)
                ));
                let text = match status_color(x.status) {
                    Some(c) => text.color(c),
                    None => text,
                };
                ui.add(egui::Label::new(text).wrap());
                if !x.formula.is_empty() {
                    ui.indent(("calc_rep_f", &x.label), |ui| {
                        ui.add(
                            egui::Label::new(RichText::new(&x.formula).small().monospace()).wrap(),
                        );
                    });
                }
            }
        });
    if !r.messages.is_empty() {
        egui::CollapsingHeader::new(RichText::new("Messages").strong())
            .id_salt("calc_rep_msgs")
            .default_open(true)
            .show(ui, |ui| {
                for m in &r.messages {
                    let t = RichText::new(&m.text);
                    let t = match status_color(m.status) {
                        Some(c) => t.color(c),
                        None => t.weak(),
                    };
                    ui.add(egui::Label::new(t).wrap());
                }
            });
    }
    if !r.graphs.is_empty() {
        egui::CollapsingHeader::new(RichText::new("Graphs").strong())
            .id_salt("calc_rep_graphs")
            .default_open(true)
            .show(ui, |ui| {
                for g in &r.graphs {
                    ui.label(RichText::new(&g.title).strong());
                    graph(ui, g);
                }
            });
    }
    egui::CollapsingHeader::new(RichText::new("Method, formulas and sources").strong())
        .id_salt("calc_rep_formulas")
        .default_open(false)
        .show(ui, |ui| {
            if !r.method.is_empty() {
                ui.add(egui::Label::new(&r.method).wrap());
                ui.add_space(4.0);
            }
            for f in &r.formulas {
                ui.add(
                    egui::Label::new(RichText::new(format!("{}: {}", f.id, f.formula)).strong())
                        .wrap(),
                );
                if !f.symbols.is_empty() {
                    ui.add(egui::Label::new(RichText::new(&f.symbols).small()).wrap());
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("{} {}", f.source, f.limits))
                            .small()
                            .weak(),
                    )
                    .wrap(),
                );
                ui.add_space(3.0);
            }
        });
}

/// A saved curve: its line, the zero line, the extremes, the value under the
/// cursor.
fn graph(ui: &mut egui::Ui, g: &record::Graph) {
    let t = super::theme::tokens();
    let w = ui.available_width().max(200.0);
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 90.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 3.0, t.field);
    let inner = rect.shrink2(egui::vec2(44.0, 12.0));
    let (lo, hi) = g.range();
    let span = (hi - lo).max(1e-12);
    let x0 = g.points.first().map_or(0.0, |q| q[0]);
    let x1 = g.points.last().map_or(1.0, |q| q[0]);
    let xs = (x1 - x0).max(1e-12);
    let x = |v: f64| inner.left() + ((v - x0) / xs) as f32 * inner.width();
    let y = |v: f64| inner.bottom() - ((v - lo) / span) as f32 * inner.height();
    p.line_segment(
        [
            egui::pos2(inner.left(), y(0.0)),
            egui::pos2(inner.right(), y(0.0)),
        ],
        egui::Stroke::new(1.0, t.text_weak),
    );
    let pts: Vec<egui::Pos2> = g
        .points
        .iter()
        .map(|q| egui::pos2(x(q[0]), y(q[1])))
        .collect();
    p.add(egui::Shape::line(pts, egui::Stroke::new(1.5, t.accent)));
    let font = egui::FontId::proportional(11.0);
    p.text(
        egui::pos2(rect.left() + 3.0, y(hi)),
        egui::Align2::LEFT_CENTER,
        format!("{hi:.3}"),
        font.clone(),
        t.text_weak,
    );
    if lo < 0.0 {
        p.text(
            egui::pos2(rect.left() + 3.0, y(lo)),
            egui::Align2::LEFT_CENTER,
            format!("{lo:.3}"),
            font.clone(),
            t.text_weak,
        );
    }
    p.text(
        rect.right_top() + egui::vec2(-4.0, 2.0),
        egui::Align2::RIGHT_TOP,
        &g.y_unit,
        font.clone(),
        t.text_weak,
    );
    if let Some(h) = resp.hover_pos()
        && !g.points.is_empty()
    {
        let xv = x0 + f64::from(((h.x - inner.left()) / inner.width()).clamp(0.0, 1.0)) * xs;
        let i = g
            .points
            .partition_point(|q| q[0] < xv)
            .min(g.points.len() - 1);
        let q = g.points[i];
        p.line_segment(
            [
                egui::pos2(x(q[0]), rect.top()),
                egui::pos2(x(q[0]), rect.bottom()),
            ],
            egui::Stroke::new(1.0, t.text_weak),
        );
        p.text(
            egui::pos2(x(q[0]) + 4.0, rect.top() + 2.0),
            egui::Align2::LEFT_TOP,
            format!("{:.1} {}: {:.4} {}", q[0], g.x_unit, q[1], g.y_unit),
            font,
            t.text,
        );
    }
}

impl CadCraftApp {
    /// A generator's OK whose parts take the kernel a while (gear teeth, a
    /// shaft's sections, a hub's groove): `work` builds them as a background
    /// job (`parts_job`; the panel stays open, its OK waits), then `finish`
    /// puts them into the project on the main thread as one Undo step and
    /// returns the status text; the calculation is saved with the components
    /// and the panel closes. Nothing is made on an error (rule 5), nor when
    /// the panel was closed meanwhile.
    pub(super) fn generator_job(
        &mut self,
        command: &'static str,
        d: &PartDialog,
        work: impl FnOnce() -> Result<Vec<crate::part::PartDocument>, String> + Send + 'static,
        finish: impl FnOnce(
            &mut Self,
            &PartDialog,
            Vec<crate::part::PartDocument>,
        ) -> Result<String, String>
        + 'static,
    ) {
        let before = self.assembly_occurrence_ids();
        let snapshot = (self.project.clone(), (*self.linked()).clone());
        let d = d.clone();
        self.parts_job(command, work, move |app, r| {
            if app.part_planned.as_ref().map(|p| p.kind) != Some(d.kind) {
                if r.is_ok() {
                    app.file_status = Some(Err(format!(
                        "{command}: the panel was closed; nothing was placed"
                    )));
                }
                return;
            }
            match r.and_then(|parts| finish(app, &d, parts)) {
                Ok(text) => {
                    app.file_status = Some(Ok(text));
                    app.calc_after_ok(&d, &before);
                    app.generated_after_ok(&d, &snapshot);
                    app.part_planned = None;
                }
                Err(e) => {
                    app.file_status = Some(Err(super::background::with_cmd(command, e)));
                }
            }
        });
    }

    /// OK of a calculating generator (Shaft, Spur Gears, Key, Bearing,
    /// Compression Spring): the generator's own OK, then its calculation
    /// saved with the components it made (same Undo step). The generators
    /// that build on a worker (`generator_job`) return false here and do
    /// both when their job ends.
    pub(super) fn design_ok(&mut self, d: &PartDialog) -> bool {
        let before = self.assembly_occurrence_ids();
        let snapshot = (self.project.clone(), (*self.linked()).clone());
        let done = match d.kind {
            super::part_planned::Planned::Asm(AsmPlanned::Shaft) => self.shaft_ok(d),
            super::part_planned::Planned::Asm(AsmPlanned::SpurGear) => self.gear_ok(d),
            super::part_planned::Planned::Asm(AsmPlanned::Key) => self.key_ok(d),
            super::part_planned::Planned::Asm(AsmPlanned::Bearing) => self.bearing_ok(d),
            super::part_planned::Planned::Asm(AsmPlanned::CompressionSpring) => self.spring_ok(d),
            super::part_planned::Planned::Asm(AsmPlanned::BevelGear | AsmPlanned::WormGear) => {
                self.more_ok(d)
            }
            super::part_planned::Planned::Asm(
                AsmPlanned::ExtensionSpring
                | AsmPlanned::TorsionSpring
                | AsmPlanned::BellevilleSpring,
            ) => self.spring_kind_ok(d),
            super::part_planned::Planned::Asm(
                AsmPlanned::DiscCam | AsmPlanned::LinearCam | AsmPlanned::CylindricalCam,
            ) => self.cam_ok(d),
            super::part_planned::Planned::Asm(
                AsmPlanned::ClevisPin | AsmPlanned::SecurePin | AsmPlanned::RadialPin,
            ) => self.pin_ok(d),
            super::part_planned::Planned::Asm(
                AsmPlanned::VBelts | AsmPlanned::SyncBelts | AsmPlanned::RollerChains,
            ) => self.belt_ok(d),
            _ => return false,
        };
        if done {
            self.calc_after_ok(d, &before);
            self.generated_after_ok(d, &snapshot);
        }
        done
    }
}

/// "Checked against: …" of a calculator kind (its reference cases run once
/// per session).
fn checked_against(kind: &str) -> Option<String> {
    if kind == record::FRAME_ANALYSIS {
        static FA: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
        return FA.get_or_init(crate::analysis::reference::summary).clone();
    }
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let m = CACHE.get_or_init(Default::default);
    let mut m = m.lock().ok()?;
    m.entry(kind.to_owned())
        .or_insert_with(|| crate::design::reference::summary(kind))
        .clone()
}
