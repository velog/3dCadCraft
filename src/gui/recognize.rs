//! **Recognize Features** (`docs/spec/7.7b-feature-recognition.md`): the window listing the holes
//! found on the part's imported bodies (icon + text per row, a check box to accept), the faces of
//! the row under the pointer lit in the view, OK builds the proposal on a copy of the part
//! (`part_job`) — one Undo step, nothing changes when it fails.

use eframe::egui;

use super::CadCraftApp;
use super::i18n::tr;
use super::icons::{self, Icon};
use super::select::SelItem;
use crate::part::recognize::{self, Found, Item, Layout};
use crate::part::standards::Standards;

const CMD: &str = "Recognize Features";

/// The window's state (not saved).
#[derive(Default)]
pub(super) struct RecognizeUi {
    /// The window is open.
    pub open: bool,
    /// What the last search found.
    found: Option<Found>,
    /// Accepted items (hole groups, blends, shapes: `Found::items`).
    accept: Vec<bool>,
    /// Rounds and chamfers are searched (stage 2).
    blends: bool,
    /// Pockets, slots, steps and bosses are searched (stage 3).
    shapes: bool,
    /// The base is made again as an Extrude / Revolve (stage 4).
    base: bool,
    /// One hole + a pattern where the centres make one (else a Hole with several centres).
    patterns: bool,
    /// The group whose faces are lit.
    lit: Option<usize>,
    /// The last result line.
    note: Option<String>,
    /// OK is building.
    busy: bool,
}

impl CadCraftApp {
    /// Opens the window and searches the active part.
    pub(super) fn recognize_start(&mut self) {
        if recognize::import_ids(self.part()).is_empty() {
            self.file_status = Some(Err(tr(
                "Recognize Features: the part has no imported body (3D Model › Import)",
            )
            .into_owned()));
            return;
        }
        let r = &mut self.recognize;
        r.open = true;
        r.patterns = true;
        r.blends = true;
        r.shapes = true;
        r.base = true;
        r.note = None;
        self.recognize_find();
    }

    fn recognize_find(&mut self) {
        let found = recognize::find(self.part(), Standards::global());
        let r = &mut self.recognize;
        r.accept = vec![true; found.items()];
        r.lit = None;
        r.found = Some(found);
    }

    /// Faces of group `g` (or of a left-alone shape `l`) as the selection, so the view lights them.
    fn recognize_light(&mut self, faces: Vec<String>) {
        let items: Vec<SelItem> = faces.into_iter().map(SelItem::Face).collect();
        if self.sel != items {
            self.sel = items;
        }
    }

    /// The window (drawn every frame while open).
    pub(super) fn recognize_window(&mut self, ctx: &egui::Context) {
        if !self.recognize.open {
            return;
        }
        if self.is_assembly() || self.is_drawing() {
            self.recognize.open = false;
            return;
        }
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let mut again = false;
        let mut light: Option<Vec<String>> = None;
        let c = ctx.content_rect().center();
        let win = egui::Window::new(CMD)
            .id(egui::Id::new("recognize_window"))
            .open(&mut open)
            .resizable(true)
            .pivot(egui::Align2::LEFT_TOP)
            .default_pos(c - egui::vec2(230.0, 200.0))
            .default_width(460.0);
        let pal = icons::Palette::enabled();
        let off = icons::Palette::disabled();
        let r = &mut self.recognize;
        self.layout
            .place("recognize", ctx.content_rect(), true, win)
            .show(ctx, |ui| {
                ui.label(egui::RichText::new(tr("Feature types")).strong());
                ui.horizontal_wrapped(|ui| {
                    let mut on = true;
                    ui.add_enabled(false, egui::Checkbox::new(&mut on, "Holes"))
                        .on_disabled_hover_text(tr("Holes are always searched (spec 7.7b stage 1)"));
                    ui.checkbox(&mut r.blends, "Fillets and chamfers")
                        .on_hover_text(tr("Rounds of one radius and chamfers between planar faces (spec 7.7b stage 2)"));
                    ui.checkbox(&mut r.shapes, "Pockets and bosses")
                        .on_hover_text(tr("Pockets, slots, steps and bosses with straight walls (spec 7.7b stage 3)"));
                    ui.checkbox(&mut r.base, "Base (Extrude / Revolve)")
                        .on_hover_text(tr("What is left as a sketch + Extrude or Revolve about an origin axis, instead of the import (spec 7.7b stage 4)"));
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Equal holes"));
                    ui.radio_value(&mut r.patterns, true, "Hole + Pattern")
                        .on_hover_text(tr("One hole and a Rectangular / Circular Pattern or a Mirror where the centres make one"));
                    ui.radio_value(&mut r.patterns, false, "One Hole, several centres");
                });
                ui.separator();
                let Some(found) = &r.found else {
                    return;
                };
                if found.items() == 0 && found.left.is_empty() {
                    ui.label(tr("Nothing to recognise was found on the imported bodies."));
                }
                egui::ScrollArea::vertical()
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for g in 0..found.items() {
                            if !shown(found, g, r.blends, r.shapes, r.base) {
                                continue;
                            }
                            let blend = match found.item(g) {
                                Some(Item::Blend(b)) => found.blends.get(b),
                                _ => None,
                            };
                            let shape = match found.item(g) {
                                Some(Item::Shape(k)) => found.shapes.get(k),
                                _ => None,
                            };
                            let base = found.item(g) == Some(Item::Base);
                            let icon = match (found.groups.get(g).map(|x| &x.layout), blend, r.patterns) {
                                _ if base && found.base.as_ref().is_some_and(|b| b.kind == recognize::BaseKind::Revolve) => Icon::Revolve,
                                _ if base => Icon::Extrude,
                                _ if shape.is_some_and(|s| s.kind == recognize::ShapeKind::Boss) => Icon::Extrude,
                                _ if shape.is_some() => Icon::ExtrudeCut,
                                (_, Some(b), _) => match b.shape {
                                    recognize::BlendShape::Fillet { .. } => Icon::FilletEdge,
                                    recognize::BlendShape::Chamfer { .. } => Icon::ChamferEdge,
                                },
                                (Some(Layout::Grid { .. }), _, true) => Icon::PatternRect,
                                (Some(Layout::Circle { .. }), _, true) => Icon::PatternCirc,
                                (Some(Layout::Mirror { .. }), _, true) => Icon::Mirror,
                                _ => Icon::Hole,
                            };
                            ui.horizontal(|ui| {
                                if let Some(a) = r.accept.get_mut(g) {
                                    ui.checkbox(a, "");
                                }
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                icons::paint(ui.painter(), rect, icon, &pal);
                                let resp = ui.add(
                                    egui::Label::new(found.item_label(g)).sense(egui::Sense::click()),
                                );
                                if resp.hovered() || resp.clicked() {
                                    light = Some(found.item_faces(g));
                                    r.lit = Some(g);
                                }
                            });
                        }
                        for l in &found.left {
                            ui.horizontal(|ui| {
                                let mut no = false;
                                ui.add_enabled(false, egui::Checkbox::new(&mut no, ""));
                                let (rect, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                icons::paint(ui.painter(), rect, Icon::Hole, &off);
                                let resp = ui.add(
                                    egui::Label::new(
                                        egui::RichText::new(format!(
                                            "{}: {}",
                                            tr("Left alone"),
                                            tr(&l.reason)
                                        ))
                                            .weak(),
                                    )
                                    .sense(egui::Sense::click()),
                                );
                                if resp.hovered() || resp.clicked() {
                                    light = Some(l.faces.iter().map(|f| f.face.clone()).collect());
                                }
                            });
                        }
                    });
                if let Some(n) = &r.note {
                    ui.separator();
                    ui.label(n);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.button(tr("Find Again")).clicked() {
                        again = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                        let any = r
                            .accept
                            .iter()
                            .enumerate()
                            .any(|(i, &a)| a && shown(found, i, r.blends, r.shapes, r.base));
                        if ui
                            .add_enabled(any && !r.busy, egui::Button::new("OK"))
                            .clicked()
                        {
                            ok = true;
                        }
                    });
                });
            });
        if let Some(faces) = light {
            self.recognize_light(faces);
        }
        if again {
            self.recognize_find();
        }
        if !open || cancel {
            self.recognize = RecognizeUi::default();
            self.sel.clear();
            return;
        }
        if ok {
            self.recognize_ok();
        }
    }

    fn recognize_ok(&mut self) {
        let r = &mut self.recognize;
        let Some(found) = r.found.clone() else {
            return;
        };
        let (blends, shapes, base) = (r.blends, r.shapes, r.base);
        let accepted: Vec<usize> = r
            .accept
            .iter()
            .enumerate()
            .filter_map(|(i, &a)| (a && shown(&found, i, blends, shapes, base)).then_some(i))
            .collect();
        let patterns = r.patterns;
        r.busy = true;
        self.part_job(
            CMD,
            Some(CMD),
            move |part| {
                let prop = recognize::propose(part, &found, &accepted, patterns)?;
                let mut line = format!("{} feature(s) added", prop.added.len());
                if !prop.dropped.is_empty() {
                    line += &format!(
                        "; {} item(s) left out: {}",
                        prop.dropped.len(),
                        prop.dropped[0].1
                    );
                }
                *part = prop.part;
                Ok(line)
            },
            move |app, built| {
                app.recognize.busy = false;
                match built {
                    Ok(line) => {
                        app.scene_dirty = true;
                        app.sel.clear();
                        app.file_status = Some(Ok(format!("{CMD}: {line}")));
                        app.recognize = RecognizeUi::default();
                    }
                    Err(e) => {
                        app.recognize.note = Some(format!("{CMD}: {e}"));
                        app.file_status = Some(Err(super::background::with_cmd(CMD, e)));
                    }
                }
            },
        );
    }
}

/// Whether item `i` is shown (its kind's check box is on).
fn shown(found: &Found, i: usize, blends: bool, shapes: bool, base: bool) -> bool {
    match found.item(i) {
        Some(Item::Blend(_)) => blends,
        Some(Item::Shape(_)) => shapes,
        Some(Item::Base) => base,
        Some(Item::Group(_)) => true,
        None => false,
    }
}
