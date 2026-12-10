//! **Design Doctor** (spec 0.22): the window listing every problem of the active part, assembly
//! or drawing, the selected row's cause and treatments, Fix All Safe, and the status bar's
//! marker.
//!
//! The rows come from `crate::doctor` (GUI-free); every treatment goes through the command that
//! already owns it — Sketch Doctor's `treat` on a copy of the part (`part_job`, one Undo step,
//! refused = unchanged), Suppress Features, the assembly's `asm_try` — and the list is found again
//! afterwards (ids change).

use eframe::egui::{self, RichText};

use super::icons::Icon;
use super::{CadCraftApp, Selection};
use crate::doctor::{self, Issue, Remedy, Severity, Subject};
use crate::document::DocumentId;

/// The Design Doctor window's state.
#[derive(Default)]
pub(super) struct DesignDoctorUi {
    /// The window is shown.
    pub open: bool,
    /// What the last analysis found.
    pub issues: Vec<Issue>,
    /// The row shown below the list (index into `issues`).
    pub selected: Option<usize>,
    /// The last treatment's outcome.
    pub message: Option<Result<String, String>>,
    /// The part state the list was found in (Undo generation, document): another state is
    /// analyzed again while the window is open.
    seen: Option<(u64, DocumentId)>,
    /// The marker's count of sketch and health rows, by the part state it was found in.
    counted: Option<(CountKey, usize)>,
    /// The marker's count of body rows (Repair Bodies' Find Errors), by the body's signature.
    bodies: Option<(DocumentId, String, usize)>,
}

/// The part state the marker's sketch count belongs to: Undo generation, document, and a cheap
/// summary of the sketches (sizes, health) and `feature_health`, which a background OK or a drop
/// in a sketch changes without a new generation.
type CountKey = (u64, DocumentId, u64);

/// A cheap summary of a part's sketches and health for the marker's cache key.
fn sketch_summary(part: &crate::part::PartDocument) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for ps in &part.sketches {
        ps.id.hash(&mut h);
        ps.health.is_some().hash(&mut h);
        ps.sketch.points().count().hash(&mut h);
        ps.sketch.entities().count().hash(&mut h);
        ps.sketch.constraints().count().hash(&mut h);
    }
    let mut health: Vec<(&String, &String)> = part.feature_health.iter().collect();
    health.sort();
    health.hash(&mut h);
    h.finish()
}

/// The colour of a row of `s`.
fn severity_color(s: Severity) -> egui::Color32 {
    let t = super::theme::tokens();
    match s {
        Severity::Error => t.error,
        Severity::Warning => t.warning,
    }
}

impl CadCraftApp {
    /// The command: opens the window on the active document's problems.
    pub(super) fn design_doctor_start(&mut self) {
        self.design_doctor.open = true;
        self.design_doctor.message = None;
        self.design_doctor_analyze();
    }

    /// Finds the active document's problems again.
    pub(super) fn design_doctor_analyze(&mut self) {
        let issues = if self.is_drawing() {
            let sheet = self.drawing().and_then(|d| d.sheet());
            let orphans: Vec<(u32, String, String)> = self
                .drw
                .orphans
                .iter()
                .map(|(id, why)| {
                    let word = sheet
                        .and_then(|s| s.annotations.iter().find(|a| a.id == *id))
                        .map_or_else(
                            || "Annotation".to_owned(),
                            |a| super::drawing_annot::kind_word(&a.kind),
                        );
                    (*id, format!("{word} {id}"), why.clone())
                })
                .collect();
            doctor::annotation_issues(&orphans)
        } else if let Some(a) = self.assembly() {
            let patterns = self.asm.pattern_health.borrow().clone();
            doctor::assembly_issues(a, &self.cons.last, &patterns)
        } else {
            doctor::part_issues(self.part())
        };
        let d = &mut self.design_doctor;
        d.selected = match d.selected {
            Some(k) if k < issues.len() => Some(k),
            _ => (!issues.is_empty()).then_some(0),
        };
        d.issues = issues;
        d.seen = Some((self.history.generation(), self.part_id));
    }

    /// How many problems the status bar's marker shows: the rows the window lists. A part's
    /// Sketch Doctor findings are counted again only when its state changed (and not while a
    /// button is held: a drag counts once it ends), its bodies only when the body's signature
    /// changed (rule 20).
    fn design_doctor_count(&mut self, held: bool) -> usize {
        if self.is_drawing() {
            return self.drw.orphans.len();
        }
        if self.is_assembly() {
            return self.cons.last.sick.len() + self.asm.pattern_health.borrow().len();
        }
        let key: CountKey = (
            self.history.generation(),
            self.part_id,
            sketch_summary(self.part()),
        );
        let sketches = match &self.design_doctor.counted {
            Some((k, n)) if *k == key || held => *n,
            _ => {
                let _t = super::frame_trace::span("design doctor count");
                let n = doctor::sketch_health_count(self.part());
                self.design_doctor.counted = Some((key, n));
                n
            }
        };
        let body = self.body_key();
        let bodies = match &self.design_doctor.bodies {
            Some((d, k, n)) if (*d == self.part_id && *k == body) || held => *n,
            _ => {
                let _t = super::frame_trace::span("design doctor bodies");
                let n = doctor::body_issues(self.part()).len();
                self.design_doctor.bodies = Some((self.part_id, body, n));
                n
            }
        };
        sketches + bodies
    }

    /// The status bar's marker: `n problems` in the error colour; a click opens the window.
    pub(super) fn doctor_marker(&mut self, ui: &mut egui::Ui) {
        let held = ui.input(|i| i.pointer.any_down());
        let n = self.design_doctor_count(held);
        if n == 0 {
            return;
        }
        let text = if n == 1 {
            "1 problem".to_owned()
        } else {
            format!("{n} problems")
        };
        let r = ui
            .add(
                egui::Label::new(
                    RichText::new(text)
                        .color(super::theme::tokens().error)
                        .strong(),
                )
                .sense(egui::Sense::click()),
            )
            .on_hover_text("The document has problems: click for the Design Doctor (DD)");
        if r.clicked() {
            self.design_doctor_start();
        }
        ui.separator();
    }

    /// The icon of a row: Sketch Doctor's picture of the problem, else its subject's icon.
    fn doctor_row_icon(&self, ui: &mut egui::Ui, issue: &Issue) {
        let (r, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        if let Some(kind) = issue.sketch_kind {
            super::sketch_doctor::paint_kind(ui.painter(), r, kind, severity_color(issue.severity));
            return;
        }
        let icon = match &issue.subject {
            Subject::Sketch { .. } => Icon::Sketch,
            Subject::Sketch3d { .. } => Icon::Sketch3d,
            Subject::Feature { index, .. } => self
                .part()
                .features
                .get(*index)
                .map_or(Icon::DesignDoctor, |f| super::panels::feature_look(f).0),
            Subject::PartItem { .. } => Icon::DesignDoctor,
            Subject::Body { .. } => Icon::RepairBodies,
            Subject::Relationship(_) | Subject::Assembly => Icon::Coincident,
            Subject::ComponentPattern(_) => Icon::AsmPattern,
            Subject::Annotation(_) => Icon::Dimension,
        };
        super::icons::paint(ui.painter(), r, icon, &super::icons::Palette::enabled());
    }

    /// Selects row `k`'s subject in the browser and the view.
    fn design_doctor_select(&mut self, k: usize) {
        self.design_doctor.selected = Some(k);
        let Some(issue) = self.design_doctor.issues.get(k).cloned() else {
            return;
        };
        match issue.subject {
            Subject::Sketch { index, id } => {
                if self.part().sketches.get(index).is_some_and(|s| s.id == id)
                    && self.editing.is_none()
                {
                    self.selection = Selection::Sketch(index);
                }
            }
            Subject::Feature { index, id } => {
                if self
                    .part()
                    .features
                    .get(index)
                    .is_some_and(|f| f.id() == id)
                {
                    self.selection = Selection::Feature(index);
                }
            }
            Subject::Relationship(id) => {
                let ends = self
                    .assembly()
                    .and_then(|a| a.constraint(id))
                    .map(|c| [c.a.occurrence(), c.b.occurrence()]);
                self.cons.selected = Some(id);
                self.cons.more.clear();
                if let Some(ends) = ends {
                    // The two components lit in the view (the assembly's own origin is no component).
                    self.asm.sel = ends.into_iter().filter(|o| *o != 0).collect();
                    self.asm.sel.dedup();
                }
                self.scene_dirty = true;
            }
            Subject::ComponentPattern(id) => {
                if let Some(p) = self
                    .assembly()
                    .and_then(|a| a.patterns.iter().find(|p| p.id == id))
                {
                    self.asm.sel = p.sources.clone();
                    self.scene_dirty = true;
                }
            }
            Subject::Annotation(id) => self.drw.sel_ann = Some(id),
            Subject::Sketch3d { .. }
            | Subject::PartItem { .. }
            | Subject::Body { .. }
            | Subject::Assembly => {}
        }
    }

    /// Runs remedy `r` of row `k`.
    fn design_doctor_remedy(&mut self, k: usize, r: Remedy) {
        let Some(issue) = self.design_doctor.issues.get(k).cloned() else {
            return;
        };
        self.design_doctor.message = None;
        match (&issue.subject, r) {
            (Subject::Sketch { index, id }, Remedy::Sketch(t)) => {
                if !self
                    .part()
                    .sketches
                    .get(*index)
                    .is_some_and(|s| &s.id == id)
                {
                    return self.design_doctor_analyze();
                }
                // Treat on the closed sketch, so the part regenerates with it.
                self.finish_sketch();
                let i = *index;
                let label = t.label();
                self.part_job(
                    "Design Doctor",
                    Some(&format!("Design Doctor: {label}")),
                    move |p| {
                        doctor::treat_sketch(p, i, &t)?;
                        p.regenerate().map_err(|e| e.to_string())?;
                        Ok(format!("{label}: done"))
                    },
                    |app, r| app.design_doctor_done(r),
                );
            }
            (Subject::Sketch { index, .. }, Remedy::EditSketch) => {
                let i = *index;
                self.edit_sketch(i);
            }
            (Subject::Sketch3d { id }, Remedy::EditSketch) => {
                if let Some(i) = self.part().sketches3d.iter().position(|s| &s.id == id) {
                    self.edit_sketch3d(i);
                }
            }
            (Subject::Feature { index, id }, r) => {
                if !self
                    .part()
                    .features
                    .get(*index)
                    .is_some_and(|f| f.id() == id)
                {
                    return self.design_doctor_analyze();
                }
                match r {
                    Remedy::EditFeature => self.edit_feature_dialog(*index),
                    Remedy::SuppressFeature => {
                        self.set_suppressed(*index, true);
                        self.design_doctor_analyze();
                    }
                    _ => {}
                }
            }
            (Subject::Relationship(id), r) => {
                let id = *id;
                match r {
                    Remedy::EditRelationship => self.edit_constraint(id),
                    Remedy::SuppressRelationship => {
                        let on = self
                            .assembly()
                            .and_then(|a| a.constraint(id))
                            .is_some_and(|c| c.suppressed);
                        if !on {
                            self.toggle_constraint_suppress(id);
                        }
                    }
                    Remedy::DeleteRelationship => self.delete_constraint(id),
                    _ => {}
                }
                self.design_doctor_analyze();
            }
            (Subject::Body { .. }, Remedy::RepairBodies) => self.repair_start(true),
            (Subject::ComponentPattern(id), Remedy::EditPattern) => {
                let id = *id;
                self.edit_pattern(id);
            }
            _ => {}
        }
    }

    /// Fix All Safe on the part, one Undo step.
    fn design_doctor_fix_all(&mut self) {
        self.finish_sketch();
        self.part_job(
            "Design Doctor",
            Some("Design Doctor: Fix All Safe"),
            |p| {
                let n = doctor::fix_all_safe(p);
                if n == 0 {
                    return Err("no safe repair could be made".into());
                }
                p.regenerate().map_err(|e| e.to_string())?;
                Ok(format!("Fix All Safe: {n} repair(s)"))
            },
            |app, r| app.design_doctor_done(r),
        );
    }

    /// After a treatment on the part: the message, the list found again.
    fn design_doctor_done(&mut self, r: Result<String, String>) {
        self.scene_dirty = true;
        let r = r.map_err(|e| super::background::with_cmd("Design Doctor", e));
        self.design_doctor.message = Some(r);
        self.design_doctor_analyze();
    }

    /// The window (each frame).
    pub(super) fn design_doctor_window(&mut self, ctx: &egui::Context) {
        if !self.design_doctor.open {
            return;
        }
        // A part changed elsewhere (Undo, an edit) is analyzed again; assemblies and drawings
        // are cheap to list every frame.
        let now = (self.history.generation(), self.part_id);
        if self.is_assembly() || self.is_drawing() || self.design_doctor.seen != Some(now) {
            self.design_doctor_analyze();
        }
        let mut open = true;
        let mut pick: Option<usize> = None;
        let mut remedy: Option<(usize, Remedy)> = None;
        let (mut analyze, mut fix_all, mut interference) = (false, false, false);
        let part = !self.is_assembly() && !self.is_drawing();
        let title = format!("Design Doctor [{}]", self.document_title());
        let win = egui::Window::new(title)
            .id(egui::Id::new("design_doctor_window"))
            .open(&mut open)
            .resizable(true)
            .default_width(460.0)
            .default_height(420.0);
        let issues = self.design_doctor.issues.clone();
        let selected = self.design_doctor.selected;
        let message = self.design_doctor.message.clone();
        let safe = issues.iter().filter(|i| i.safe).count();
        let errors = issues
            .iter()
            .filter(|i| i.severity == Severity::Error)
            .count();
        let busy = self.bg.is_some();
        self.layout
            .place("design_doctor", ctx.content_rect(), true, win)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui
                        .button("Analyze")
                        .on_hover_text("Find the document's problems again (Sketch Doctor runs on every sketch)")
                        .clicked()
                    {
                        analyze = true;
                    }
                    if part
                        && ui
                            .add_enabled(
                                safe > 0 && !busy,
                                egui::Button::new(format!("Fix All Safe ({safe})")),
                            )
                            .on_hover_text("Apply every unambiguous sketch repair (gaps, ends short of a curve, duplicates, tiny curves, missing coincident and repeated constraints) as one Undo step")
                            .on_disabled_hover_text("No problem has a safe repair")
                            .clicked()
                    {
                        fix_all = true;
                    }
                    if self.is_assembly()
                        && ui
                            .button("Analyze Interference...")
                            .on_hover_text("Interference between components: its own command and result window")
                            .clicked()
                    {
                        interference = true;
                    }
                });
                ui.label(if issues.is_empty() {
                    RichText::new("No problems found").color(super::theme::tokens().ok)
                } else {
                    RichText::new(format!(
                        "{} problem(s): {errors} error(s), {} warning(s)",
                        issues.len(),
                        issues.len() - errors
                    ))
                });
                ui.separator();
                // The list, grouped by area; the details get the bottom.
                egui::Panel::bottom("design_doctor_details")
                    .resizable(true)
                    .default_size(150.0)
                    .show(ui, |ui| {
                        let Some(issue) = selected.and_then(|k| issues.get(k)) else {
                            ui.weak("Select a problem to see its cause and treatments.");
                            return;
                        };
                        let k = selected.unwrap_or(0);
                        ui.horizontal(|ui| {
                            self.doctor_row_icon(ui, issue);
                            ui.label(
                                RichText::new(format!("{} - {}", issue.severity.label(), issue.text()))
                                    .color(severity_color(issue.severity))
                                    .strong(),
                            );
                        });
                        ui.add(egui::Label::new(issue.cause.as_str()).wrap());
                        ui.horizontal_wrapped(|ui| {
                            if ui
                                .button("Select")
                                .on_hover_text("Light it in the browser and the view")
                                .clicked()
                            {
                                pick = Some(k);
                            }
                            for (j, r) in issue.remedies.iter().enumerate() {
                                let mut text = r.label().to_owned();
                                if j == 0 && issue.safe {
                                    text.push_str(" (safe)");
                                }
                                let b = ui.add_enabled(
                                    !(busy && r.changes()),
                                    egui::Button::new(text),
                                );
                                if b.clicked() {
                                    remedy = Some((k, r.clone()));
                                }
                            }
                        });
                        if let Some(m) = &message {
                            let t = super::theme::tokens();
                            match m {
                                Ok(s) => ui.colored_label(t.ok, s),
                                Err(s) => ui.colored_label(t.error, s),
                            };
                        }
                    });
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut area = None;
                        for (k, issue) in issues.iter().enumerate() {
                            if area != Some(issue.area) {
                                area = Some(issue.area);
                                ui.label(RichText::new(issue.area.title()).strong());
                            }
                            ui.horizontal(|ui| {
                                ui.add_space(8.0);
                                self.doctor_row_icon(ui, issue);
                                let mut text = RichText::new(issue.text())
                                    .color(severity_color(issue.severity));
                                if issue.safe {
                                    text = RichText::new(format!("{}  (safe)", issue.text()))
                                        .color(severity_color(issue.severity));
                                }
                                let r = ui
                                    .add(egui::Button::selectable(selected == Some(k), text))
                                    .on_hover_text(issue.cause.as_str());
                                if r.clicked() {
                                    pick = Some(k);
                                }
                                if r.double_clicked()
                                    && let Some(first) = issue
                                        .remedies
                                        .iter()
                                        .find(|r| !r.changes())
                                        .cloned()
                                {
                                    remedy = Some((k, first));
                                }
                            });
                        }
                    });
            });
        if !open {
            self.design_doctor.open = false;
        }
        if let Some(k) = pick {
            self.design_doctor_select(k);
        }
        if let Some((k, r)) = remedy {
            self.design_doctor_remedy(k, r);
        }
        if analyze {
            self.design_doctor.message = None;
            self.design_doctor_analyze();
        }
        if fix_all {
            self.design_doctor_fix_all();
        }
        if interference && let Some(c) = super::commands::by_id("inspect.interference") {
            self.start_command(c);
        }
    }
}
