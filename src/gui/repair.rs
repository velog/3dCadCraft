//! **Repair Bodies** (`docs/spec/7.7d-repair-bodies.md`): the logic behind its planned panel.
//! The panel's tabs are Inventor's repair environment's commands; Find Errors lists each body's
//! state and its errors (icon + text per row, rule 23), a row under the pointer or clicked lights
//! its edges and faces in the view with a marker at its place; Heal Errors' Analyze counts the
//! gaps its tolerance closes; Stitch (and Heal's OK), Unstitch, Extend Faces and Boundary Patch
//! add their feature through the surface commands' OK (`surface_commit`: on a copy, one Undo
//! step, nothing changes on failure); Transfer Surface to a body adds two features in one job.

use eframe::egui::{self, RichText};

use super::CadCraftApp;
use super::icons::{self, Icon};
use super::part_planned::{PartDialog, PartPlanned, Planned};
use super::select::SelItem;
use crate::kernel::Real;
use crate::part::repair::{self, BodyReport, ErrorKind, Health};
use crate::part::{BodyOp, FaceRef};

/// The Note row the result list takes the place of.
pub(super) const RESULTS: &str = "The errors found are listed here";

/// At most this many rows per folder (the rest are counted).
const ROWS_PER_FOLDER: usize = 200;

/// Find Errors' result in the panel (not saved).
#[derive(Clone, Debug, Default)]
pub(super) struct RepairPanel {
    /// The last result.
    pub reports: Vec<BodyReport>,
    /// The view body's key when it was found: rows light only while it is the same.
    pub key: Option<String>,
    /// The finding clicked (report, finding).
    pub lit: Option<(usize, usize)>,
    /// The finding under the pointer this frame.
    pub hover: Option<(usize, usize)>,
    /// Each checked body's name in the browser, by body name.
    pub labels: std::collections::HashMap<String, String>,
}

/// Whether `d` is the Repair Bodies panel.
pub(super) fn is_repair(d: &PartDialog) -> bool {
    d.kind == Planned::Part(PartPlanned::RepairBodies)
}

/// The index of the tab named `name`.
fn tab(d: &PartDialog, name: &str) -> usize {
    d.kind.pages().iter().position(|p| p.0 == name).unwrap_or(0)
}

/// The name of the tab on show.
fn tab_name(d: &PartDialog) -> &'static str {
    d.kind.pages().get(d.tab()).map_or("", |p| p.0)
}

/// Why OK is off on the tab on show (`None`: it runs).
pub(super) fn ok_off(d: &PartDialog) -> Option<&'static str> {
    match tab_name(d) {
        "Bodies" | "Find Errors" | "Heal Errors" | "Stitch" | "Unstitch" | "Transfer Surface"
        | "Extend Faces" | "Boundary Patch" => None,
        "Reverse Normal" => Some(
            "Comes later: turning faces needs a feature of its own, a file format revision (spec 7.7d §3.5)",
        ),
        "Edit Regions" => {
            Some("Comes later: regions of a face need Split Face by its own loops (spec 7.7d §3.5)")
        }
        "Extract Loop" => Some(
            "Comes later: untrimming a loop into wires needs the kernel's untrim (spec 7.7d §3.5)",
        ),
        "Boundary Trim" => {
            Some("Comes later: a boundary of cutting edges needs Trim by edges (spec 7.7d §3.5)")
        }
        _ => Some("Interface only: this repair tool comes later (spec 7.7d §3.5)"),
    }
}

/// Whether OK on the tab on show builds a feature (else it closes the panel: Finish).
pub(super) fn builds(d: &PartDialog) -> bool {
    matches!(
        tab_name(d),
        "Heal Errors"
            | "Stitch"
            | "Unstitch"
            | "Transfer Surface"
            | "Extend Faces"
            | "Boundary Patch"
    )
}

/// The finding to light: the one under the pointer, else the one clicked.
fn shown(d: &PartDialog) -> Option<(usize, usize)> {
    d.repair.hover.or(d.repair.lit)
}

fn kind_icon(k: ErrorKind) -> Icon {
    match k {
        ErrorKind::Gap => Icon::Stitch,
        ErrorKind::Opening => Icon::Patch,
        ErrorKind::FaceOrientation => Icon::ReplaceFace,
        ErrorKind::IrregularSurface => Icon::TrimSurface,
        ErrorKind::NonManifold | ErrorKind::DuplicateVertices | ErrorKind::Topology => {
            Icon::FindErrors
        }
    }
}

fn health_color(h: Health) -> egui::Color32 {
    let t = super::theme::tokens();
    match h {
        Health::Healthy => t.ok,
        Health::PassesQuality | Health::NeedsChecking | Health::NotChecked => t.warning,
        Health::Errors => t.error,
    }
}

/// The result list (in the panel's grid, in place of the [`RESULTS`] note).
pub(super) fn results_ui(d: &mut PartDialog, ui: &mut egui::Ui) {
    super::panels::plabel(ui, "");
    let pal = icons::Palette::enabled();
    let mut hover = None;
    let mut click = None;
    ui.vertical(|ui| {
        if d.repair.reports.is_empty() {
            ui.label(
                RichText::new("Find Errors lists each body's state and its errors here")
                    .weak()
                    .italics(),
            );
            return;
        }
        for (ri, r) in d.repair.reports.iter().enumerate() {
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                let icon = if r.surface {
                    Icon::Stitch
                } else {
                    Icon::RepairBodies
                };
                icons::paint(ui.painter(), rect, icon, &pal);
                // The browser's name for the body; its persistent name on hover.
                let shown = d.repair.labels.get(&r.body).unwrap_or(&r.body);
                let kind = if r.surface {
                    "Surface body"
                } else {
                    "Solid body"
                };
                ui.add(egui::Label::new(RichText::new(shown.as_str()).strong()).wrap())
                    .on_hover_text(format!("{kind} {}", r.body));
            });
            ui.add(
                egui::Label::new(RichText::new(r.health.label()).color(health_color(r.health)))
                    .wrap(),
            );
            for kind in ErrorKind::ALL {
                let n = r.of(kind).count();
                if n == 0 {
                    continue;
                }
                ui.label(format!("    {} ({n})", kind.folder()));
                for (fi, f) in r
                    .findings
                    .iter()
                    .enumerate()
                    .filter(|(_, f)| f.kind == kind)
                    .take(ROWS_PER_FOLDER)
                {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        icons::paint(ui.painter(), rect, kind_icon(kind), &pal);
                        let on = d.repair.lit == Some((ri, fi));
                        let resp = ui
                            .add(egui::Button::selectable(on, f.text.as_str()).small().wrap())
                            .on_hover_text(format!("Repair: {}", kind.repair()));
                        if resp.hovered() {
                            hover = Some((ri, fi));
                        }
                        if resp.clicked() {
                            click = Some((ri, fi));
                        }
                    });
                }
                if n > ROWS_PER_FOLDER {
                    ui.label(
                        RichText::new(format!("      ... and {} more", n - ROWS_PER_FOLDER)).weak(),
                    );
                }
            }
        }
    });
    ui.end_row();
    d.repair.hover = hover;
    if let Some(c) = click {
        d.repair.lit = (d.repair.lit != Some(c)).then_some(c);
    }
}

impl CadCraftApp {
    /// Repair Bodies from a menu (rule 17): its panel with the selection as the bodies; `find`
    /// shows the Find Errors tab and runs it at once.
    pub(super) fn repair_start(&mut self, find: bool) {
        self.start_part_planned(PartPlanned::RepairBodies);
        if !find {
            return;
        }
        let Some(mut d) = self.part_planned.take() else {
            return;
        };
        if is_repair(&d) {
            d.set_tab(tab(&d, "Find Errors"));
            self.repair_button(&mut d, "Find Errors");
        }
        self.part_planned = Some(d);
    }

    /// The bodies the Bodies tab holds (names).
    fn repair_bodies_of(&self, d: &PartDialog, key: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (item, at) in d.items_of(key) {
            let name = match item {
                SelItem::Body(b) => Some(b.clone()),
                SelItem::Face(f) => self.body_of_face(f, *at),
                _ => None,
            };
            if let Some(n) = name
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }

    /// Find Errors on the Bodies tab's bodies (every body when none is picked).
    fn repair_find(&self, d: &mut PartDialog) {
        let mut names = self.repair_bodies_of(d, "bodies");
        if names.is_empty() {
            names = repair::candidates(self.part());
        }
        d.repair.labels = names
            .iter()
            .map(|n| (n.clone(), self.part().body_display_name(n)))
            .collect();
        d.repair.reports = repair::find_errors(&self.part().body, &names);
        repair::relabel(&mut d.repair.reports, |n| self.part().body_display_name(n));
        d.repair.key = Some(self.body_key());
        d.repair.lit = None;
        d.repair.hover = None;
    }

    /// Whether the last result still describes the body in the view.
    fn repair_fresh(&self, d: &PartDialog) -> bool {
        d.repair.key.as_deref() == Some(self.body_key().as_str())
    }

    /// A live button of the Repair Bodies panel.
    pub(super) fn repair_button(&mut self, d: &mut PartDialog, b: &str) {
        match b {
            "Select All" => {
                d.picks.remove("bodies");
                d.items.remove("bodies");
                for n in repair::candidates(self.part()) {
                    let item = SelItem::Body(n);
                    let label = self.item_label(&item);
                    d.picks.entry("bodies").or_default().push(label);
                    d.items.entry("bodies").or_default().push((item, None));
                }
                d.note = Some(format!(
                    "{} body(ies) to repair",
                    d.picks.get("bodies").map_or(0, Vec::len)
                ));
            }
            "Find Errors" => {
                self.repair_find(d);
                let r = &d.repair.reports;
                let errors: usize = r.iter().map(|x| x.findings.len()).sum();
                let bad = r.iter().filter(|x| x.health == Health::Errors).count();
                d.note = Some(if r.is_empty() {
                    "The part has no body to check".into()
                } else if errors == 0 {
                    format!("{} body(ies) checked: nothing found", r.len())
                } else {
                    format!(
                        "{} body(ies) checked: {errors} finding(s), {bad} body(ies) with errors",
                        r.len()
                    )
                });
                d.note_for = Some("Find Errors");
            }
            "Analyze Selected Bodies" => {
                if !self.repair_fresh(d) || d.repair.reports.is_empty() {
                    self.repair_find(d);
                }
                let tol = d
                    .num(tab(d, "Heal Errors"), "Allowable Change")
                    .unwrap_or(0.01);
                let (fixed, left) = repair::gaps_within(&d.repair.reports, tol);
                d.note = Some(match (fixed, left) {
                    (0, 0) => "No gap between surfaces to heal".into(),
                    (f, 0) => format!("{f} gap(s) close within {tol} mm"),
                    (f, l) => format!(
                        "{f} gap(s) close within {tol} mm; {l} stay wider (widest {:.4} mm)",
                        repair::widest_gap(&d.repair.reports).unwrap_or(0.0)
                    ),
                });
            }
            "Find Remaining Gaps and Free Edges" => {
                let mut names = self.repair_bodies_of(d, "stitch");
                if names.is_empty() {
                    names = self.repair_bodies_of(d, "bodies");
                }
                if names.is_empty() {
                    d.note = Some("Select the bodies first".into());
                    return;
                }
                let tol = d
                    .num(tab(d, "Stitch"), "Fill Gaps Smaller Than")
                    .unwrap_or(0.00025);
                let mut reports = repair::find_errors(&self.part().body, &names);
                repair::relabel(&mut reports, |n| self.part().body_display_name(n));
                d.repair.labels = names
                    .iter()
                    .map(|n| (n.clone(), self.part().body_display_name(n)))
                    .collect();
                let (within, wider) = repair::gaps_within(&reports, tol);
                let openings: usize = reports
                    .iter()
                    .map(|r| r.of(ErrorKind::Opening).count())
                    .sum();
                let mut t = match (within, wider) {
                    (0, 0) => "No gaps between the surfaces".to_owned(),
                    (w, 0) => format!("{w} free edge(s) join within {tol} mm"),
                    (w, l) => format!(
                        "{w} free edge(s) join; {l} stay apart, widest gap {:.4} mm (raise Fill Gaps Smaller Than above it)",
                        repair::widest_gap(&reports).unwrap_or(0.0)
                    ),
                };
                if openings > 0 {
                    t.push_str(&format!(
                        "; {openings} opening(s) with nothing near (Boundary Patch)"
                    ));
                }
                d.note = Some(t);
                d.repair.reports = reports;
                d.repair.key = Some(self.body_key());
                d.repair.lit = None;
            }
            _ => {}
        }
    }

    /// The picked faces as [`FaceRef`]s (the point clicked on each).
    fn repair_faces(&self, d: &PartDialog, key: &str) -> Result<Vec<FaceRef>, String> {
        let mut out: Vec<FaceRef> = Vec::new();
        for (item, at) in d.items_of(key) {
            let SelItem::Face(f) = item else { continue };
            let hint = at
                .or_else(|| self.item_point(item).map(|q| [q.x, q.y, q.z]))
                .ok_or_else(|| format!("no point on face {f}"))?;
            out.push(FaceRef {
                face: f.clone(),
                hint,
            });
        }
        Ok(out)
    }

    /// Boundary Patch's edges: the picked ones with the rest of their loop, else the opening
    /// lit in the Find Errors list (its loop of free edges).
    fn repair_patch_edges(&self, d: &PartDialog) -> Vec<crate::part::surface_op::SurfEdge> {
        let picks = d.items_of("patch");
        if !picks.is_empty() {
            let mut e = self.surf_edges_chained(picks);
            e.dedup();
            return e;
        }
        let Some((ri, fi)) = d.repair.lit else {
            return Vec::new();
        };
        if !self.repair_fresh(d) {
            return Vec::new();
        }
        let Some(f) = d.repair.reports.get(ri).and_then(|r| r.findings.get(fi)) else {
            return Vec::new();
        };
        if f.kind != ErrorKind::Opening {
            return Vec::new();
        }
        let picks: Vec<(SelItem, Option<[f64; 3]>)> =
            f.edges.iter().map(|&e| (SelItem::Edge(e), None)).collect();
        self.surf_edges(&picks)
    }

    /// OK on a tab that builds: Transfer Surface to a body is two features (the faces moved
    /// out, then stitched to the target) in one job; the others go through the surface
    /// commands' OK. Returns whether the panel closes now.
    pub(super) fn repair_ok(&mut self, d: &PartDialog) -> bool {
        if tab_name(d) != "Transfer Surface" {
            return self.surface_ok(d);
        }
        let title = "Repair Bodies";
        let faces = match self.repair_faces(d, "transfer") {
            Ok(f) => f,
            Err(e) => {
                self.file_status = Some(Err(format!("{title}: {e}")));
                return false;
            }
        };
        let target = self.repair_bodies_of(d, "target").into_iter().next();
        let keep = d.check(tab(d, "Transfer Surface"), "Maintain as surface");
        let tol = d
            .num(tab(d, "Stitch"), "Fill Gaps Smaller Than")
            .unwrap_or(0.00025);
        if faces.is_empty() {
            self.file_status = Some(Err(format!("{title}: select the faces to transfer")));
            return false;
        }
        self.part_job(
            "Transfer Surface",
            Some("Transfer Surface"),
            move |part| {
                repair::transfer(part, faces, target.as_deref(), keep, tol).map(|()| String::new())
            },
            move |app, r| match r {
                Ok(_) => {
                    app.file_status = None;
                    app.scene_dirty = true;
                    app.part_planned = None;
                }
                Err(e) => app.file_status = Some(Err(super::background::with_cmd(title, e))),
            },
        );
        false
    }

    /// The feature OK makes on a tab that builds one (Stitch, Heal Errors, Unstitch, Extend
    /// Faces, Boundary Patch).
    pub(super) fn repair_op(&self, d: &PartDialog) -> Result<BodyOp, String> {
        match tab_name(d) {
            "Unstitch" => {
                return Ok(BodyOp::CopyObject(repair::unstitch_op(
                    self.repair_faces(d, "unstitch")?,
                )?));
            }
            "Extend Faces" => {
                let edges = self.surf_edges(d.items_of("extend"));
                let dist = d.num(tab(d, "Extend Faces"), "Extension").unwrap_or(1.0);
                return Ok(BodyOp::Extend(repair::extend_op(edges, dist)?));
            }
            "Boundary Patch" => {
                let stitch = d.check(tab(d, "Boundary Patch"), "Stitch to the body");
                return Ok(BodyOp::Patch(repair::patch_op(
                    self.repair_patch_edges(d),
                    stitch,
                )?));
            }
            _ => {}
        }
        let (names, tol, keep) = if tab_name(d) == "Heal Errors" {
            (
                self.repair_bodies_of(d, "bodies"),
                d.num(tab(d, "Heal Errors"), "Allowable Change")
                    .unwrap_or(0.01),
                false,
            )
        } else {
            let t = tab(d, "Stitch");
            let mut names = self.repair_bodies_of(d, "stitch");
            if names.is_empty() {
                names = self.repair_bodies_of(d, "bodies");
            }
            (
                names,
                d.num(t, "Fill Gaps Smaller Than").unwrap_or(0.00025),
                d.check(t, "Maintain as Surface"),
            )
        };
        let tol: Real = tol;
        Ok(BodyOp::Stitch(repair::stitch_op(
            &self.part().body,
            &names,
            tol,
            keep,
        )?))
    }

    /// The items of the finding to light (its edges and faces), while the result is fresh.
    pub(super) fn repair_lit_items(&self, d: &PartDialog) -> Vec<SelItem> {
        let Some((ri, fi)) = shown(d) else {
            return Vec::new();
        };
        if !self.repair_fresh(d) {
            return Vec::new();
        }
        let Some(f) = d.repair.reports.get(ri).and_then(|r| r.findings.get(fi)) else {
            return Vec::new();
        };
        let mut out: Vec<SelItem> = f.edges.iter().map(|&e| SelItem::Edge(e)).collect();
        if f.edges.is_empty() {
            out.extend(f.faces.iter().cloned().map(SelItem::Face));
        }
        out
    }

    /// The error glyphs in the view: the lit finding's edges thick with a ring at its place;
    /// with Error Glyph Visibility a dot at every finding.
    pub(super) fn draw_repair_marks(&self, painter: &egui::Painter, rect: egui::Rect) {
        let Some(d) = self.part_planned.as_ref().filter(|d| is_repair(d)) else {
            return;
        };
        if !self.repair_fresh(d) {
            return;
        }
        let red = super::theme::canvas().sketch_failed;
        if d.check(tab(d, "Find Errors"), "Error Glyph Visibility") {
            for f in d.repair.reports.iter().flat_map(|r| &r.findings) {
                if let Some(p) = self.camera.project(&f.at, rect) {
                    painter.circle_filled(p, 3.5, red);
                }
            }
        }
        let lit = self.repair_lit_items(d);
        self.draw_planned_edges(painter, rect, &lit, None, red);
        if let Some(f) = shown(d).and_then(|(ri, fi)| d.repair.reports.get(ri)?.findings.get(fi))
            && let Some(p) = self.camera.project(&f.at, rect)
        {
            painter.circle_stroke(p, 9.0, egui::Stroke::new(2.5, red));
        }
    }
}
