//! The Design Accelerator folder of the assembly browser: one node per
//! generator run (spec 6.2-design-calculators §4e), with Edit, Visibility and
//! Delete. The record itself is GUI-free (`assembly::generated`); here it is
//! written after a generator's OK and shown.

use eframe::egui;

use super::CadCraftApp;
use super::part_planned::{PartDialog, Planned};
use crate::assembly::generated::{self, GeneratedSet};
use crate::assembly::tree::Linked;
use crate::document::{DocumentData, Project};

/// One row under a run's node: what it is and the occurrence it selects.
struct Row {
    text: String,
    occ: Option<u32>,
}

impl CadCraftApp {
    /// The ids of the active assembly's occurrences.
    pub(super) fn assembly_occurrence_ids(&self) -> Vec<u32> {
        self.assembly()
            .map(|a| a.occurrences.iter().map(|o| o.id).collect())
            .unwrap_or_default()
    }

    /// After a generator's OK (same Undo step): what it made, against
    /// `before` (the project and linked files at OK), becomes a run's node;
    /// Edit's OK adds to the run it edited. A run edited from its node (no
    /// component of its own) is made again, the old one removed.
    pub(super) fn generated_after_ok(&mut self, d: &PartDialog, before: &(Project, Linked)) {
        if !self.is_assembly() {
            return;
        }
        let Some(command) = super::calc_records::kind_of(d) else {
            return;
        };
        let asm_id = self.part_id;
        let (old, linked) = before;
        let edited: Vec<u32> = d
            .element_edit
            .iter()
            .map(|e| e.0)
            .chain(d.shaft.editing.map(|(_, o)| o))
            .collect();
        if !edited.is_empty() {
            let run = self.assembly().and_then(|a| {
                edited
                    .iter()
                    .find_map(|&o| generated::of_occurrence(a, o).map(|s| s.id))
            });
            if let Some(id) = run {
                generated::extend(&mut self.project, old, linked, asm_id, id);
                let picks = run_picks_of(d);
                if let Some(DocumentData::Assembly(a)) =
                    self.project.document_mut(asm_id).map(|x| &mut x.data)
                    && let Some(s) = a.generated.iter_mut().find(|s| s.id == id)
                {
                    s.picks = picks;
                }
            }
            return;
        }
        let mut existing = super::gear_window::existing_occurrences(d);
        existing.extend(super::belt_window::existing_occurrences(d));
        let mut set = generated::record(old, &self.project, linked, asm_id, command, &existing);
        if set.occurrences.is_empty() {
            set.element = Some(crate::design::Element {
                command: command.to_owned(),
                values: d.values(),
                ..Default::default()
            });
        }
        // Every pick is kept, so Edit shows what the run stood on even where
        // no relationship tells it (an Existing gear or pulley, a Feature).
        set.picks = run_picks_of(d);
        let title = d.kind.title();
        let Some(id) = generated::add(&mut self.project, asm_id, set, title) else {
            return;
        };
        let Some(old_run) = d.replace_run else {
            return;
        };
        let name = self
            .assembly()
            .and_then(|a| a.generated.iter().find(|s| s.id == old_run))
            .map(|s| s.name.clone());
        let lk = (*self.linked()).clone();
        let mut trial = self.project.clone();
        match generated::delete(&mut trial, &lk, asm_id, old_run) {
            Ok(_) => {
                if let Some(DocumentData::Assembly(a)) =
                    trial.document_mut(asm_id).map(|x| &mut x.data)
                    && let Some(s) = a.generated.iter_mut().find(|s| s.id == id)
                    && let Some(n) = name
                {
                    s.name = n;
                }
                self.project = trial;
                self.asm.libs.forget_linked();
                self.note_linked_bases();
                self.scene_dirty = true;
            }
            Err(e) => {
                self.file_status = Some(Err(format!(
                    "{title}: made again, but the old set stays: {e}"
                )));
            }
        }
    }

    /// Delete of a run's node: everything it made, one Undo step; nothing
    /// changes on failure.
    pub(super) fn generated_delete(&mut self, id: u32) {
        if self.reps_refuse_structure() {
            return;
        }
        let name = self
            .assembly()
            .and_then(|a| a.generated.iter().find(|s| s.id == id))
            .map_or_else(String::new, |s| s.name.clone());
        let lk = (*self.linked()).clone();
        let mut trial = self.project.clone();
        match generated::delete(&mut trial, &lk, self.part_id, id) {
            Ok(_) => {
                self.history.break_coalescing();
                self.checkpoint("Delete");
                self.project = trial;
                self.history.break_coalescing();
                self.asm.libs.forget_linked();
                self.note_linked_bases();
                self.asm.sel.clear();
                self.asm.sub.clear();
                self.asm.hover = None;
                self.asm_solve(None);
                self.scene_dirty = true;
                self.file_status = Some(Ok(format!("{name} deleted with what it made")));
            }
            Err(e) => self.file_status = Some(Err(format!("Delete {name}: {e}"))),
        }
    }

    /// Edit of a run's node (Inventor: Edit using Design Accelerator): the
    /// generator on its component's stored input; a run without a component
    /// of its own opens on the run's input and picks, and its OK makes it
    /// again.
    pub(super) fn generated_edit(&mut self, id: u32) {
        let Some(set) = self
            .assembly()
            .and_then(|a| a.generated.iter().find(|s| s.id == id).cloned())
        else {
            return;
        };
        if let Some(&o) = set
            .occurrences
            .iter()
            .find(|&&o| self.element_menu_label(o).is_some())
        {
            self.element_edit(o);
            return;
        }
        if let Some(&o) = set
            .occurrences
            .iter()
            .find(|&&o| self.shaft_of(o).is_some())
        {
            self.shaft_edit(o);
            return;
        }
        let Some(e) = &set.element else {
            self.file_status = Some(Err(format!("Edit {}: nothing to edit", set.name)));
            return;
        };
        let Some(kind) = super::gear_key::editable(&e.command) else {
            self.file_status = Some(Err(format!(
                "Edit {}: this generator has no Edit yet",
                set.name
            )));
            return;
        };
        let mut d = PartDialog::new(kind);
        d.set_values(&e.values);
        self.fill_run_picks(&mut d, &set.picks);
        d.replace_run = Some(id);
        d.active = None;
        if kind == super::asm_planned::AsmPlanned::SpurGear {
            super::gear_window::picks_seen(&mut d);
        }
        self.part_planned = Some(d);
        self.file_status = Some(Ok(format!(
            "Edit {}: change the inputs, OK makes it again",
            set.name
        )));
    }

    /// Each run's seats: the coordinate systems it made in the assembly's
    /// tools part to seat its elements on (`GeneratedCut`s of the tools
    /// part), less those a belt drive lists under its belt. Cheap: read off
    /// the records, no walk of the parts.
    pub(super) fn run_seats(&mut self) -> Vec<(u32, Vec<String>)> {
        let drives = self.drive_seat_map();
        let Some(a) = self.assembly() else {
            return Vec::new();
        };
        let Some(tools) = a
            .features
            .as_ref()
            .and_then(|f| a.find(f.occurrence))
            .map(|o| o.component)
        else {
            return Vec::new();
        };
        a.generated
            .iter()
            .filter_map(|s| {
                let ids: Vec<String> = s
                    .cuts
                    .iter()
                    .filter(|c| c.component == tools)
                    .flat_map(|c| c.features.iter().cloned())
                    .filter(|id| !drives.iter().any(|(_, v)| v.contains(id)))
                    .collect();
                (!ids.is_empty()).then_some((s.id, ids))
            })
            .collect()
    }

    /// The rows under a run's node.
    fn generated_rows(&self, s: &GeneratedSet) -> Vec<Row> {
        let Some(a) = self.assembly() else {
            return Vec::new();
        };
        let mut rows = Vec::new();
        for &o in &s.occurrences {
            if let Some(x) = a.find(o) {
                rows.push(Row {
                    text: x.name.clone(),
                    occ: Some(o),
                });
            }
        }
        for &o in &s.existing {
            if let Some(x) = a.find(o) {
                rows.push(Row {
                    text: format!("{} (existing)", x.name),
                    occ: Some(o),
                });
            }
        }
        let linked = self.linked();
        let tools = a.features.as_ref().map(|f| f.occurrence);
        for c in &s.cuts {
            // The seats' coordinate systems in the tools part are not shown.
            if tools
                .and_then(|t| a.find(t))
                .is_some_and(|t| t.component == c.component)
            {
                continue;
            }
            let part = generated::part_copy(&self.project, &linked, c.component);
            let part_name = match c.component.library {
                None => self
                    .project
                    .document(c.component.document)
                    .map_or_else(|| "part".to_owned(), |d| d.name.clone()),
                Some(lib) => linked
                    .get(lib)
                    .and_then(|p| p.document(c.component.document))
                    .map_or_else(|| "linked part".to_owned(), |d| d.name.clone()),
            };
            for f in &c.features {
                let Some(feat) = part
                    .as_ref()
                    .and_then(|p| p.features.iter().find(|x| x.id() == f))
                else {
                    continue;
                };
                if matches!(feat, crate::part::Feature::Work(_)) {
                    continue;
                }
                rows.push(Row {
                    text: format!("{part_name}: {} (cut)", feat.name()),
                    occ: None,
                });
            }
        }
        if s.is_virtual() {
            rows.push(Row {
                text: "(calculation only: no model, no BOM row)".into(),
                occ: None,
            });
        }
        rows
    }

    /// Under a run's node: the folder of the coordinate systems its
    /// elements stand on (Inventor keeps them out of the assembly's own
    /// work features; a belt's are under its belt).
    fn run_seats_folder(&mut self, ui: &mut egui::Ui, run: u32, ids: &[String]) {
        egui::CollapsingHeader::new(super::i18n::tr("Seats"))
            .id_salt(("run_seats", run))
            .default_open(false)
            .show(ui, |ui| {
                self.asm_work_rows(ui, &|id| ids.iter().any(|x| x == id));
            })
            .header_response
            .on_hover_text(super::i18n::tr(
                "The coordinate systems the generated components stand on",
            ));
    }

    /// The browser's Design Accelerator folder: a node per generator run.
    pub(super) fn generated_tree(&mut self, ui: &mut egui::Ui) {
        let Some(a) = self.assembly() else {
            return;
        };
        if a.generated.is_empty() {
            return;
        }
        let sets = a.generated.clone();
        let rows: Vec<Vec<Row>> = sets.iter().map(|s| self.generated_rows(s)).collect();
        let seats = self.run_seats();
        let visible = |app: &Self, occ: u32| {
            app.assembly()
                .and_then(|a| a.find(occ))
                .is_some_and(|o| o.visible)
        };
        let (mut edit, mut delete, mut select, mut hide) = (None, None, None, None);
        egui::CollapsingHeader::new("Design Accelerator")
            .id_salt("asm_generated")
            .default_open(true)
            .show(ui, |ui| {
                for (s, rows) in sets.iter().zip(&rows) {
                    let all: Vec<u32> = s.occurrences.iter().chain(&s.existing).copied().collect();
                    let made = s.occurrences.clone();
                    let on = made.iter().any(|&o| visible(self, o));
                    let picked = !all.is_empty() && all.iter().all(|o| self.asm.sel.contains(o));
                    let icon = super::calc_records::planned_of(&s.command)
                        .map(|k| Planned::Asm(k).icon())
                        .unwrap_or(super::icons::Icon::Shaft);
                    let menu = |ui: &mut egui::Ui,
                                edit: &mut Option<u32>,
                                delete: &mut Option<u32>,
                                hide: &mut Option<Vec<u32>>| {
                        if ui.button("Edit...").clicked() {
                            *edit = Some(s.id);
                            ui.close();
                        }
                        let mut v = on;
                        if !made.is_empty() && ui.checkbox(&mut v, "Visibility").clicked() {
                            *hide = Some(made.clone());
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            *delete = Some(s.id);
                            ui.close();
                        }
                    };
                    super::asm_browser::fold(ui, ("asm_generated", s.id), false, |ui| {
                        if !made.is_empty() && super::asm_browser::visibility_button(ui, on) {
                            hide = Some(made.clone());
                        }
                        super::panels::tree_icon(ui, icon);
                        let r = ui.selectable_label(picked, &s.name);
                        if r.clicked() {
                            select = Some(all.clone());
                        }
                        if r.double_clicked() {
                            edit = Some(s.id);
                        }
                        r.context_menu(|ui| menu(ui, &mut edit, &mut delete, &mut hide));
                    })
                    .body(|ui| {
                        if let Some((_, ids)) = seats.iter().find(|(r, _)| *r == s.id) {
                            ui.horizontal(|ui| {
                                ui.add_space(18.0);
                                ui.vertical(|ui| {
                                    self.run_seats_folder(ui, s.id, ids);
                                });
                            });
                        }
                        for row in rows {
                            ui.horizontal(|ui| {
                                ui.add_space(18.0);
                                let sel = row.occ.is_some_and(|o| self.asm.sel.contains(&o));
                                let r = ui.selectable_label(sel, &row.text);
                                if r.clicked()
                                    && let Some(o) = row.occ
                                {
                                    select = Some(vec![o]);
                                }
                                r.context_menu(|ui| menu(ui, &mut edit, &mut delete, &mut hide));
                            });
                        }
                    });
                }
            });
        if let Some(ids) = hide {
            self.toggle_visible(&ids);
        }
        if let Some(s) = select {
            self.asm.sel = s;
            self.asm.sub.clear();
            self.scene_dirty = true;
        }
        if let Some(id) = edit {
            self.generated_edit(id);
        }
        if let Some(id) = delete {
            self.generated_delete(id);
        }
    }

    /// Edit: the selectors still empty take the picks run `occ` belongs to
    /// kept (`GeneratedSet::picks`): what no relationship tells — an Existing
    /// gear's or pulley's part, a Feature's cylinder — shows again instead of
    /// being asked for. Picks the panel already holds stay.
    pub(super) fn run_picks_for(&self, d: &mut PartDialog, occ: u32) {
        let Some(picks) = self
            .assembly()
            .and_then(|a| generated::of_occurrence(a, occ))
            .map(|s| s.picks.clone())
        else {
            return;
        };
        self.fill_run_picks(d, &picks);
    }

    /// Fills `d`'s empty selectors from `picks` (`run_picks_of`'s keys: a
    /// selector's key, or `<row selector>:<row>` for a pulley list's row).
    fn fill_run_picks(&self, d: &mut PartDialog, picks: &[(String, crate::assembly::GeomRef)]) {
        let keys = super::part_planned::selector_defs(d.kind);
        let a = self.assembly();
        let alive =
            |g: &crate::assembly::GeomRef| a.is_some_and(|a| a.find(g.occurrence()).is_some());
        for (k, g) in picks {
            if !alive(g) {
                continue;
            }
            if let Some((sel, row)) = k.split_once(':')
                && let Ok(i) = row.parse::<usize>()
                && let Some(key) = super::belt_window::ROW_SELECTORS
                    .iter()
                    .copied()
                    .find(|x| *x == sel)
            {
                d.belt.ensure();
                let label = self.geom_label(g);
                let slot = d.belt.picks_of(key);
                if let Some(s) = slot.get_mut(i)
                    && s.is_none()
                {
                    *s = Some((label, g.clone()));
                    if key == super::belt_window::SHAFT && i < d.belt.proposed.len() {
                        // Its place is read again, its sizes stay as stored.
                        d.belt.proposed[i] = format!("{g:?}|");
                    }
                    d.belt.shown = None;
                }
                continue;
            }
            let Some(key) = keys.iter().map(|s| s.0).find(|x| x == k) else {
                continue;
            };
            if d.refs.get(key).is_some_and(|v| !v.is_empty()) {
                continue;
            }
            let label = self.geom_label(g);
            d.add_ref(key, label, g.clone());
        }
    }
}

/// Every pick of panel `d` by selector key, and a pulley list's per-row
/// picks as `<row selector>:<row>` (what a run keeps for Edit).
fn run_picks_of(d: &PartDialog) -> Vec<(String, crate::assembly::GeomRef)> {
    let mut keys: Vec<&&'static str> = d.refs.keys().collect();
    keys.sort();
    let mut out: Vec<(String, crate::assembly::GeomRef)> = keys
        .into_iter()
        .flat_map(|k| d.refs[*k].iter().map(move |g| ((*k).to_owned(), g.clone())))
        .collect();
    if super::belt_window::which_of(d).is_some() {
        // The row selectors show only the current row's pick: the rows' own
        // lists hold them all.
        out.retain(|(k, _)| !super::belt_window::ROW_SELECTORS.contains(&k.as_str()));
        for (key, list) in [
            (super::belt_window::SHAFT, &d.belt.shafts),
            (super::belt_window::ARM, &d.belt.arms),
            (super::belt_window::SLIDE, &d.belt.slides),
        ] {
            for (i, p) in list.iter().enumerate() {
                if let Some((_, g)) = p {
                    out.push((format!("{key}:{i}"), g.clone()));
                }
            }
        }
    }
    out
}
