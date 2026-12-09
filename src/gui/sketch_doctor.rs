//! **Sketch Doctor** in the open sketch (spec 1.9a): the panel in Properties (tests, Diagnose
//! Sketch, the problems with an icon and a text, the selected one's explanation and treatments,
//! Fix All Safe), the selected problem lit in the view and zoomed to, and the open-end markers
//! and "no closed profile" note while sketching.
//!
//! The finding and repairing is `sketch::doctor`; here every treatment is one Undo step, refused
//! treatments leave the sketch as it was (the checkpoint is cancelled) and the problems are found
//! again after each change (their ids change).

use eframe::egui::{self, Pos2, Rect, RichText, Stroke};

use super::CadCraftApp;
use super::icons::Icon;
use super::valuefield::ExprValue;
use crate::kernel::Point3;
use crate::sketch::{DoctorOptions, EntityId, Point2, Problem, ProblemKind, Sketch, Treatment};

/// The open Sketch Doctor panel.
pub(super) struct DoctorUi {
    /// The tests and distances (without the reference curves: those are added per run).
    pub options: DoctorOptions,
    /// What the last diagnosis found.
    pub problems: Vec<Problem>,
    /// The problem shown (index into `problems`).
    pub selected: Option<usize>,
    /// The last treatment's outcome.
    pub message: Option<Result<String, String>>,
    /// The tests are being chosen (Diagnose Sketch's choices are open).
    pub choosing: bool,
    /// The sketch the problems were found in (its JSON): another state (Undo, an edit by
    /// hand) is diagnosed again.
    pub seen: String,
}

impl DoctorUi {
    fn new() -> Self {
        DoctorUi {
            options: DoctorOptions::default(),
            problems: Vec::new(),
            selected: None,
            message: None,
            choosing: false,
            seen: String::new(),
        }
    }
}

/// What the open-end markers and the status note need, cached until the sketch changes.
#[derive(Clone, Default)]
pub(super) struct OpenInfo {
    /// Open ends of the profile curves.
    pub ends: Vec<Point2>,
    /// Profile curves but no closed region.
    pub no_profile: bool,
}

/// The explanation of a problem and what its first treatment does.
fn explain(kind: ProblemKind) -> &'static str {
    match kind {
        ProblemKind::Gap => {
            "Two ends almost meet, so the outline is not closed and gives no profile. Close Gap ties them with a Coincident constraint."
        }
        ProblemKind::EndNearCurve => {
            "An end stops just short of another curve (or a hair past it). Put End on Curve ties it to that curve; Extend runs the curve on to it."
        }
        ProblemKind::OpenLoop => {
            "A chain of curves whose two ends are open bounds no area. Close Loop with a Line joins its ends, or draw the missing curves."
        }
        ProblemKind::Dangling => {
            "A curve sticks out of a closed region into an open end. It does not stop the profile but is left over: Trim removes it."
        }
        ProblemKind::Overshoot => {
            "A curve runs past the corner it should end in. Trim cuts off the part beyond the crossing."
        }
        ProblemKind::OpenEnd => {
            "A curve connected to nothing, outside every closed loop. Delete it, or connect it with sketch commands."
        }
        ProblemKind::Duplicate => {
            "The same curve is drawn twice. Two edges between the same points can hide gaps and confuse profiles: the copy with fewer constraints is deleted."
        }
        ProblemKind::Overlap => {
            "Two curves lie partly on each other. Delete the shorter one, or trim them so they only meet at their ends."
        }
        ProblemKind::Tiny => {
            "A curve shorter than the limit (often an import artefact). It is deleted and its ends are joined."
        }
        ProblemKind::SelfIntersection => {
            "A closed loop crosses itself (or a spline crosses itself). Features cannot use such a loop as one profile: repair it with the sketch commands (Trim, move the points)."
        }
        ProblemKind::LooseCoincidence => {
            "Two points lie on one another but are not tied, so moving one would open the sketch. Close Gap adds the Coincident constraint."
        }
        ProblemKind::Redundant => {
            "Some constraints repeat what others already say. Delete one of the listed constraints (each is highlighted)."
        }
        ProblemKind::Conflict => {
            "The constraints cannot all hold, so the sketch does not solve. Delete one of the listed constraints."
        }
    }
}

/// A small picture of a problem kind for its row (16 x 16, drawn in `color`).
pub(super) fn paint_kind(
    painter: &egui::Painter,
    r: Rect,
    kind: ProblemKind,
    color: egui::Color32,
) {
    let s = Stroke::new(1.4, color);
    let at = |x: f32, y: f32| {
        Pos2::new(
            r.left() + x * r.width() / 16.0,
            r.top() + y * r.height() / 16.0,
        )
    };
    let line = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::line(
            pts.iter().map(|&(x, y)| at(x, y)).collect(),
            s,
        ));
    };
    let dot = |x: f32, y: f32| {
        painter.circle_filled(at(x, y), 1.6, color);
    };
    match kind {
        ProblemKind::Gap => {
            line(&[(2.0, 12.0), (7.0, 12.0)]);
            line(&[(9.0, 12.0), (14.0, 12.0)]);
            dot(7.0, 12.0);
            dot(9.0, 12.0);
            line(&[(8.0, 3.0), (8.0, 9.0)]);
        }
        ProblemKind::EndNearCurve => {
            line(&[(2.0, 13.0), (14.0, 13.0)]);
            line(&[(8.0, 2.0), (8.0, 10.5)]);
            dot(8.0, 10.5);
        }
        ProblemKind::OpenLoop => {
            line(&[
                (4.0, 13.0),
                (2.0, 8.0),
                (5.0, 3.0),
                (11.0, 3.0),
                (14.0, 8.0),
                (12.0, 13.0),
            ]);
            dot(4.0, 13.0);
            dot(12.0, 13.0);
        }
        ProblemKind::Dangling | ProblemKind::Overshoot => {
            line(&[
                (2.0, 4.0),
                (10.0, 4.0),
                (10.0, 14.0),
                (2.0, 14.0),
                (2.0, 4.0),
            ]);
            line(&[(10.0, 9.0), (15.0, 9.0)]);
            dot(15.0, 9.0);
        }
        ProblemKind::OpenEnd => {
            line(&[(3.0, 12.0), (13.0, 4.0)]);
            dot(3.0, 12.0);
            dot(13.0, 4.0);
        }
        ProblemKind::Duplicate | ProblemKind::Overlap => {
            line(&[(2.0, 6.5), (14.0, 6.5)]);
            line(&[
                (4.0, 9.5),
                if kind == ProblemKind::Overlap {
                    (10.0, 9.5)
                } else {
                    (14.0, 9.5)
                },
            ]);
        }
        ProblemKind::Tiny => {
            line(&[(2.0, 8.0), (7.0, 8.0)]);
            line(&[(9.0, 8.0), (14.0, 8.0)]);
            line(&[(7.0, 8.0), (9.0, 8.0)]);
            painter.circle_stroke(at(8.0, 8.0), 3.0, s);
        }
        ProblemKind::SelfIntersection => {
            line(&[
                (2.0, 3.0),
                (14.0, 13.0),
                (14.0, 3.0),
                (2.0, 13.0),
                (2.0, 3.0),
            ]);
        }
        ProblemKind::LooseCoincidence => {
            line(&[(2.0, 13.0), (8.0, 8.0)]);
            line(&[(8.0, 8.0), (14.0, 13.0)]);
            painter.circle_stroke(at(8.0, 8.0), 2.5, s);
            line(&[(6.0, 3.0), (10.0, 3.0)]);
        }
        ProblemKind::Redundant | ProblemKind::Conflict => {
            line(&[(3.0, 5.0), (13.0, 5.0)]);
            line(&[(3.0, 8.0), (13.0, 8.0)]);
            line(&[(3.0, 11.0), (13.0, 11.0)]);
            if kind == ProblemKind::Conflict {
                line(&[(4.0, 14.0), (12.0, 2.0)]);
            }
        }
    }
}

/// The treatment's hover text.
fn treatment_tip(t: &Treatment) -> &'static str {
    match t {
        Treatment::Join(..) => {
            "A Coincident constraint between the two ends: the solver moves them together"
        }
        Treatment::Connect(..) => "A new line from one end to the other",
        Treatment::OnCurve { .. } => "The end is constrained onto the other curve",
        Treatment::Extend { .. } => "The curve's end runs on to the next curve it meets",
        Treatment::Trim(..) => {
            "Cut away the dangling pieces up to the crossing (whole curves when nothing crosses them)"
        }
        Treatment::Delete(..) => "Delete the curve (its points go when no other curve uses them)",
        Treatment::Collapse(..) => "Delete the tiny curve and tie its two ends together",
        Treatment::Remove(..) => "Delete this constraint",
    }
}

impl CadCraftApp {
    /// The command: in the open sketch, or the sketch selected in the browser (opened first).
    pub(super) fn sketch_doctor_start(&mut self) {
        if self.editing.is_none() {
            match self.selection {
                super::Selection::Sketch(i) if i < self.part().sketches.len() => {
                    self.edit_sketch(i)
                }
                _ => {
                    self.file_status = Some(Err(
                        "Sketch Doctor: open a sketch first (or right-click one in the browser)"
                            .into(),
                    ));
                    return;
                }
            }
        }
        if self.editing.is_none() {
            return;
        }
        self.tools.escape();
        self.doctor = Some(DoctorUi::new());
        self.doctor_diagnose();
    }

    /// The browser's Sketch Doctor on sketch `i`: open it, then the panel.
    pub(super) fn sketch_doctor_on(&mut self, i: usize) {
        if self.editing != Some(i) {
            self.edit_sketch(i);
        }
        self.sketch_doctor_start();
    }

    /// The options with this sketch's reference curves left out.
    fn doctor_options(&self) -> Option<DoctorOptions> {
        let d = self.doctor.as_ref()?;
        let ps = self.part().sketches.get(self.editing?)?;
        let mut o = d.options.clone();
        o.ignore = ps
            .sketch
            .entities()
            .map(|(e, _)| e)
            .filter(|e| ps.is_reference(*e))
            .collect();
        Some(o)
    }

    /// Runs the chosen tests on the open sketch.
    pub(super) fn doctor_diagnose(&mut self) {
        let (Some(o), Some(i)) = (self.doctor_options(), self.editing) else {
            return;
        };
        let sk = &self.part().sketches[i].sketch;
        let problems = sk.diagnose(&o);
        let seen = serde_json::to_string(sk).unwrap_or_default();
        if let Some(d) = self.doctor.as_mut() {
            d.selected = (!problems.is_empty()).then_some(0);
            d.problems = problems;
            d.seen = seen;
        }
    }

    /// Applies one treatment as one Undo step (rule 5: refused = unchanged).
    fn doctor_treat(&mut self, t: &Treatment) {
        let Some(i) = self.editing else {
            return;
        };
        self.checkpoint("Sketch Doctor");
        let r = self.part_mut().sketches[i].sketch.treat(t);
        let msg = match r {
            Ok(()) => {
                self.solve();
                self.scene_dirty = true;
                Ok(format!("{}: done", t.label()))
            }
            Err(e) => {
                self.history.cancel();
                Err(format!("Sketch Doctor: {e}"))
            }
        };
        self.doctor_diagnose();
        if let Some(d) = self.doctor.as_mut() {
            d.message = Some(msg);
        }
    }

    /// Fix All Safe: every unambiguous treatment, as one Undo step.
    fn doctor_fix_all(&mut self) {
        let (Some(o), Some(i)) = (self.doctor_options(), self.editing) else {
            return;
        };
        self.checkpoint("Sketch Doctor: Fix All Safe");
        let n = self.part_mut().sketches[i].sketch.fix_all_safe(&o);
        let msg = if n == 0 {
            self.history.cancel();
            Err("Sketch Doctor: no safe repair could be made".to_owned())
        } else {
            self.solve();
            self.scene_dirty = true;
            Ok(format!("Fix All Safe: {n} repair(s)"))
        };
        self.doctor_diagnose();
        if let Some(d) = self.doctor.as_mut() {
            d.message = Some(msg);
        }
    }

    /// Frames the problem in the view: its curves, or a small box round a local one.
    fn doctor_zoom(&mut self, k: usize) {
        let (Some(i), Some(d)) = (self.editing, self.doctor.as_ref()) else {
            return;
        };
        let Some(p) = d.problems.get(k) else {
            return;
        };
        let sk = &self.part().sketches[i].sketch;
        let local = matches!(
            p.kind,
            ProblemKind::Gap
                | ProblemKind::EndNearCurve
                | ProblemKind::Tiny
                | ProblemKind::LooseCoincidence
                | ProblemKind::SelfIntersection
        );
        let mut pts: Vec<Point2> = Vec::new();
        if local {
            // The gap a few dozen pixels wide on the screen.
            let r = (p.size.unwrap_or(0.0).max(0.0) * 20.0).clamp(0.2, 50.0);
            pts.push(p.at + crate::sketch::Vector2::new(r, r));
            pts.push(p.at - crate::sketch::Vector2::new(r, r));
        } else {
            for e in &p.entities {
                pts.extend(super::overlay::polyline(sk, *e));
            }
            pts.push(p.at);
        }
        let world: Vec<Point3> = pts.iter().map(|q| sk.plane.point_at(q.x, q.y)).collect();
        let Some(first) = world.first() else {
            return;
        };
        let (mut lo, mut hi) = (*first, *first);
        for w in &world {
            lo = lo.inf(w);
            hi = hi.sup(w);
        }
        let before = self.camera.clone();
        self.camera.fit(lo, hi);
        self.view_cube.animate(before, &mut self.camera);
    }

    /// The panel in Properties.
    pub(super) fn sketch_doctor_panel(&mut self, ui: &mut egui::Ui) {
        self.panel_header(ui, Icon::SketchDoctor, "Sketch Doctor");
        // The sketch changed under the panel (Undo, a drag): find the problems again.
        let now = self
            .editing
            .and_then(|i| self.part().sketches.get(i))
            .map(|ps| serde_json::to_string(&ps.sketch).unwrap_or_default());
        if let (Some(now), Some(d)) = (now, self.doctor.as_ref())
            && now != d.seen
        {
            self.doctor_diagnose();
            if let Some(d) = self.doctor.as_mut() {
                d.message = None;
            }
        }
        let tokens = super::theme::tokens();
        let mut run = false;
        let mut treat: Option<Treatment> = None;
        let mut fix_all = false;
        let mut zoom: Option<usize> = None;
        let mut close = false;
        let Some(d) = self.doctor.as_mut() else {
            return;
        };
        // Diagnose Sketch: the tests and their distances.
        ui.horizontal(|ui| {
            if ui
                .button(super::i18n::tr("Diagnose Sketch"))
                .on_hover_text("Run the chosen tests again on the sketch as it is now")
                .clicked()
            {
                run = true;
            }
            ui.toggle_value(&mut d.choosing, "Tests...")
                .on_hover_text("Choose which tests Diagnose Sketch runs");
        });
        if d.choosing {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                let o = &mut d.options;
                ui.checkbox(&mut o.open, "Open loops, gaps, dangling curves")
                    .on_hover_text("Ends that meet nothing, ends a little apart, chains that do not close, curves sticking out");
                ui.checkbox(&mut o.overlap, "Overlapping curves")
                    .on_hover_text("The same curve twice, curves partly on each other");
                ui.checkbox(&mut o.coincident, "Missing coincident constraints")
                    .on_hover_text("Points on one another that are not tied");
                ui.checkbox(&mut o.self_intersect, "Self-intersecting loops")
                    .on_hover_text("Closed loops whose curves cross, splines crossing themselves");
                ui.checkbox(&mut o.tiny_curves, "Tiny curves")
                    .on_hover_text("Curves shorter than the limit below");
                ui.checkbox(&mut o.constraints, "Redundant and conflicting constraints")
                    .on_hover_text("Solves the sketch once per constraint (up to 300)");
                egui::Grid::new("doctor_tol").num_columns(2).show(ui, |ui| {
                    super::panels::plabel(ui, "Gap");
                    ui.add(ExprValue::new(&mut o.gap).range(0.0..=1000.0).suffix(" mm"))
                        .on_hover_text("Ends closer than this are a gap to close; farther ones an open loop");
                    ui.end_row();
                    super::panels::plabel(ui, "Tiny");
                    ui.add(ExprValue::new(&mut o.tiny).range(0.0..=1000.0).suffix(" mm"))
                        .on_hover_text("Curves shorter than this are tiny");
                    ui.end_row();
                });
            });
        }
        ui.add_space(4.0);
        let errors = d.problems.iter().filter(|p| p.kind.is_error()).count();
        if d.problems.is_empty() {
            ui.label(RichText::new(super::i18n::tr("No problems found")).color(tokens.ok));
        } else {
            ui.label(format!(
                "{} problem(s): {errors} error(s), {} warning(s)",
                d.problems.len(),
                d.problems.len() - errors
            ));
        }
        egui::ScrollArea::vertical()
            .id_salt("doctor_list")
            .max_height(220.0)
            .show(ui, |ui| {
                for (k, p) in d.problems.iter().enumerate() {
                    let color = if p.kind.is_error() {
                        tokens.error
                    } else {
                        tokens.warning
                    };
                    ui.horizontal(|ui| {
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
                        paint_kind(ui.painter(), r, p.kind, color);
                        let label = if p.safe {
                            format!("{}  (safe)", p.text())
                        } else {
                            p.text()
                        };
                        let resp = ui
                            .selectable_label(d.selected == Some(k), label)
                            .on_hover_text(format!(
                                "{}\n{}",
                                p.text(),
                                super::i18n::tr(explain(p.kind))
                            ));
                        if resp.clicked() {
                            d.selected = Some(k);
                            zoom = Some(k);
                        }
                    });
                }
            });
        // Examine and Treat: the selected problem.
        if let Some(p) = d.selected.and_then(|k| d.problems.get(k)) {
            ui.separator();
            ui.label(RichText::new(p.kind.title()).strong());
            ui.add(egui::Label::new(super::i18n::tr(explain(p.kind))).wrap());
            ui.horizontal_wrapped(|ui| {
                for t in &p.treatments {
                    if ui
                        .button(t.label())
                        .on_hover_text(treatment_tip(t))
                        .clicked()
                    {
                        treat = Some(t.clone());
                    }
                }
                if p.treatments.is_empty() {
                    ui.label(
                        RichText::new(super::i18n::tr(
                            "Edit Sketch: repair it with the sketch commands",
                        ))
                        .weak(),
                    );
                }
                if ui
                    .small_button("Zoom")
                    .on_hover_text("Frame the problem in the view")
                    .clicked()
                {
                    zoom = d.selected;
                }
            });
        }
        let safe = d.problems.iter().filter(|p| p.safe).count();
        ui.add_space(4.0);
        if ui
            .add_enabled(safe > 0, egui::Button::new(format!("Fix All Safe ({safe})")))
            .on_hover_text("Apply the recommended repair of every problem marked safe (gaps, duplicates, tiny curves, missing coincident constraints), as one Undo step")
            .clicked()
        {
            fix_all = true;
        }
        match &d.message {
            Some(Ok(m)) => {
                ui.label(RichText::new(m).color(tokens.ok));
            }
            Some(Err(m)) => {
                ui.add(egui::Label::new(RichText::new(m).color(tokens.error)).wrap());
            }
            None => {}
        }
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        let r = super::theme::panel_footer(ui, |ui| {
            ui.button("Close").clicked() || super::keys::panel_ok_key(ui, true)
        });
        if r.inner || esc {
            close = true;
        }
        if run {
            self.doctor_diagnose();
            if let Some(d) = self.doctor.as_mut() {
                d.message = None;
            }
        }
        if let Some(t) = treat {
            self.doctor_treat(&t);
        }
        if fix_all {
            self.doctor_fix_all();
        }
        if let Some(k) = zoom {
            self.doctor_zoom(k);
        }
        if close {
            self.doctor = None;
        }
    }

    /// The open-end markers and the no-profile flag of `ps`, cached until it changes.
    pub(super) fn open_info(&self, ps: &crate::part::PartSketch) -> OpenInfo {
        let key = serde_json::to_string(&ps.sketch).unwrap_or_default();
        let mut cache = self.open_info_cache.borrow_mut();
        if let Some((k, info)) = &*cache
            && *k == key
        {
            return info.clone();
        }
        let ignore: Vec<EntityId> = ps
            .sketch
            .entities()
            .map(|(e, _)| e)
            .filter(|e| ps.is_reference(*e))
            .collect();
        let info = OpenInfo {
            ends: ps.sketch.open_ends(&ignore),
            no_profile: self.sketch_lacks_profile(&ps.sketch, &ignore),
        };
        *cache = Some((key, info.clone()));
        info
    }

    /// Curves of its own (not construction, not projected) and no closed region.
    fn sketch_lacks_profile(&self, sk: &Sketch, ignore: &[EntityId]) -> bool {
        let own = sk.entities().any(|(e, _)| {
            sk.style(e) != crate::sketch::Style::Construction && !ignore.contains(&e)
        });
        own && self.sketch_regions(sk).is_empty()
    }

    /// The selected problem lit, and the open-end markers (spec 1.9a §3.18).
    pub(super) fn sketch_doctor_overlay(&self, painter: &egui::Painter, rect: Rect) {
        let Some(i) = self.editing else {
            return;
        };
        let Some(ps) = self.part().sketches.get(i) else {
            return;
        };
        let canvas = super::theme::canvas();
        let project = |q: Point2| {
            let w = ps.sketch.plane.point_at(q.x, q.y);
            self.camera.project(&w, rect)
        };
        if self.show_open_ends {
            for q in self.open_info(ps).ends {
                if let Some(s) = project(q) {
                    // A small open square: an end that meets nothing.
                    let r = Rect::from_center_size(s, egui::vec2(7.0, 7.0));
                    painter.rect_stroke(
                        r,
                        0.0,
                        Stroke::new(1.6, canvas.sketch_failed),
                        egui::StrokeKind::Middle,
                    );
                }
            }
        }
        let Some(d) = self.doctor.as_ref() else {
            return;
        };
        let Some(p) = d.selected.and_then(|k| d.problems.get(k)) else {
            return;
        };
        let hot = canvas.highlight;
        for e in &p.entities {
            let pts: Vec<Pos2> = super::overlay::polyline(&ps.sketch, *e)
                .into_iter()
                .filter_map(project)
                .collect();
            if pts.len() >= 2 {
                painter.add(egui::Shape::line(pts, Stroke::new(4.0, hot)));
            }
        }
        for c in &p.constraints {
            if let Some(s) = ps.sketch.dimension_anchor(*c).and_then(project) {
                painter.circle_stroke(s, 6.0, Stroke::new(2.0, hot));
            }
        }
        for q in &p.points {
            if let Some(s) = ps.sketch.point(*q).and_then(|x| project(x.position)) {
                painter.circle_filled(s, 4.0, hot);
            }
        }
        if let Some(s) = project(p.at) {
            // A ring round the place, so a gap of microns is still seen.
            painter.circle_stroke(s, 14.0, Stroke::new(2.0, hot));
        }
    }

    /// The status bar's note while sketching: no closed profile, and how many ends are open.
    pub(super) fn no_profile_note(&self) -> Option<String> {
        let ps = self.part().sketches.get(self.editing?)?;
        let info = self.open_info(ps);
        info.no_profile.then(|| {
            if info.ends.is_empty() {
                "No closed profile".to_owned()
            } else {
                format!("No closed profile ({} open ends)", info.ends.len())
            }
        })
    }

    /// For a profile command's error: why the sketch gives no profile (open ends, gaps).
    pub(super) fn why_no_profile(&self, i: usize) -> Option<String> {
        let ps = self.part().sketches.get(i)?;
        let info = self.open_info(ps);
        if !info.no_profile {
            return None;
        }
        Some(if info.ends.is_empty() {
            format!("{} has no closed profile", ps.name)
        } else {
            format!(
                "{} has no closed profile: {} open ends",
                ps.name,
                info.ends.len()
            )
        })
    }
}
