//! Assemble › Recognize Relationships (spec 7.7c): the window over
//! `assembly::recognize` — options, the proposals as a list (icon + text,
//! check boxes; the hovered row's geometry lit in the view, rule 23), OK adds
//! the ticked ones through `asm_try` as one Undo step.

use eframe::egui;
use egui::{Color32, Rect};

use super::CadCraftApp;
use super::icons::{Icon, Palette};
use crate::assembly::recognize::{self, Options, Recognition};
use crate::assembly::{ConstraintKind, GeomRef};
use crate::document::{DocRef, DocumentId};

/// The open window.
pub(super) struct RecWin {
    /// The assembly it was found in.
    doc: DocumentId,
    opts: Options,
    found: Recognition,
    take: Vec<bool>,
    /// The row under the pointer.
    pub(super) hover: Option<usize>,
    /// How long the search took (ms).
    ms: u128,
    /// The components selected when it opened.
    selected: Vec<u32>,
    /// Only those and their contacts.
    only: bool,
}

/// A proposal's icon: Insert of circles, Mate of axes, Mate of planes, Flush, Tangent.
fn kind_icon(kind: ConstraintKind, axes: bool) -> Icon {
    match kind {
        ConstraintKind::Insert => Icon::Concentric,
        ConstraintKind::Mate if axes => Icon::Collinear,
        ConstraintKind::Flush => Icon::Parallel,
        ConstraintKind::Tangent => Icon::Tangent,
        k if k.is_joint() => Icon::Rotate,
        _ => Icon::Coincident,
    }
}

impl CadCraftApp {
    /// Assemble › Recognize Relationships: searches the active assembly and opens the window.
    pub(super) fn open_recognize(&mut self) {
        let opts = self
            .asm_recognize
            .as_ref()
            .map(|w| w.opts)
            .unwrap_or_default();
        let selected = self.asm.sel.clone();
        let only = !selected.is_empty();
        self.asm_recognize = self.asm_recognize_with(opts, selected, only);
    }

    fn asm_recognize_with(
        &mut self,
        opts: Options,
        selected: Vec<u32>,
        only: bool,
    ) -> Option<RecWin> {
        let asm = self.assembly()?.clone();
        let linked = self.linked();
        let t = std::time::Instant::now();
        let among: &[u32] = if only { &selected } else { &[] };
        let found = recognize::recognize_among(
            &self.project,
            &linked,
            DocRef::local(self.part_id),
            &asm,
            &opts,
            among,
        );
        let ms = t.elapsed().as_millis();
        log::info!(
            "Recognize Relationships: {} proposals in {} pairs ({ms} ms)",
            found.proposals.len(),
            found.pairs
        );
        Some(RecWin {
            doc: self.part_id,
            opts,
            take: vec![true; found.proposals.len()],
            found,
            hover: None,
            ms,
            selected,
            only,
        })
    }

    /// The window (each frame while open).
    pub(super) fn asm_recognize_window(&mut self, ctx: &egui::Context) {
        let Some(mut w) = self.asm_recognize.take() else {
            return;
        };
        if w.doc != self.part_id {
            return;
        }
        let mut open = true;
        let (mut find, mut ok, mut cancel) = (false, false, false);
        let names: Vec<String> = self
            .assembly()
            .map(|a| {
                a.occurrences
                    .iter()
                    .map(|o| format!("{}\u{1}{}", o.id, o.name))
                    .collect()
            })
            .unwrap_or_default();
        let name_of = |id: u32| {
            names
                .iter()
                .find_map(|s| {
                    let (i, n) = s.split_once('\u{1}')?;
                    (i.parse::<u32>().ok()? == id).then(|| n.to_owned())
                })
                .unwrap_or_default()
        };
        let win = egui::Window::new("Recognize Relationships")
            .id(egui::Id::new("asm_recognize_window"))
            .open(&mut open)
            .resizable(true)
            .default_width(460.0);
        w.hover = None;
        self.layout
            .place("asm_recognize", ctx.content_rect(), true, win)
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Tolerance");
                    ui.add(
                        super::valuefield::ExprValue::new(&mut w.opts.tolerance)
                            .range(0.0001..=1.0)
                            .suffix(" mm"),
                    );
                    ui.checkbox(&mut w.opts.insert, "Insert");
                    ui.checkbox(&mut w.opts.axes, "Mate of axes");
                    ui.checkbox(&mut w.opts.planes, "Mate of planes");
                    ui.checkbox(&mut w.opts.flush, "Flush");
                    ui.checkbox(&mut w.opts.tangent, "Tangent");
                    if ui
                        .checkbox(&mut w.opts.joints, "Propose joints instead")
                        .on_hover_text(
                            "Insert becomes a Rotational joint, a Mate of axes a Cylindrical one, a Mate of planes a Planar one",
                        )
                        .changed()
                    {
                        find = true;
                    }
                    ui.checkbox(
                        &mut w.opts.ground,
                        "Ground the first component when none is",
                    )
                    .on_hover_text("Inventor grounds the first component placed");
                    if !w.selected.is_empty()
                    && ui
                        .checkbox(
                            &mut w.only,
                            format!("Only the selected components ({})", w.selected.len()),
                        )
                        .on_hover_text("The components selected before the command, and their contacts with the rest")
                        .changed()
                {
                    find = true;
                }
                find |= ui.button("Find").clicked();
                });
                ui.separator();
                let f = &w.found;
                ui.label(format!(
                    "{} relationships between {} pairs of touching components ({} ms)",
                    f.proposals.len(),
                    f.pairs,
                    w.ms
                ));
                if let Some(g) = f.ground {
                    ui.label(format!("{} will be grounded", name_of(g)));
                }
                for e in &f.warnings {
                    ui.colored_label(super::theme::tokens().warning, format!("Warning: {e}"));
                }
                ui.horizontal(|ui| {
                    if ui.button("All").clicked() {
                        w.take.iter_mut().for_each(|t| *t = true);
                    }
                    if ui.button("None").clicked() {
                        w.take.iter_mut().for_each(|t| *t = false);
                    }
                });
                egui::ScrollArea::vertical()
                    .max_height(360.0)
                    .show(ui, |ui| {
                        for (k, p) in w.found.proposals.iter().enumerate() {
                            let axes = matches!(
                                (&p.constraint.a, &p.constraint.b),
                                (GeomRef::Face { .. }, GeomRef::Face { .. })
                            ) && p.text.contains(" in ");
                            let row = ui.horizontal(|ui| {
                                ui.checkbox(&mut w.take[k], "");
                                let (r, _) = ui.allocate_exact_size(
                                    egui::vec2(16.0, 16.0),
                                    egui::Sense::hover(),
                                );
                                super::icons::paint(
                                    ui.painter(),
                                    r,
                                    kind_icon(p.constraint.kind, axes),
                                    &Palette::enabled(),
                                );
                                ui.label(format!("{}  {}", p.constraint.kind.label(), p.text));
                            });
                            if ui.rect_contains_pointer(row.response.rect) {
                                w.hover = Some(k);
                            }
                        }
                    });
                if w.found.proposals.is_empty() {
                    ui.label("No components touch or share an axis within the tolerance.");
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let any = w.take.iter().any(|t| *t);
                    ok = ui.add_enabled(any, egui::Button::new("OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if find && let Some(n) = self.asm_recognize_with(w.opts, w.selected.clone(), w.only) {
            w = n;
        }
        if ok {
            let r = w.found.clone();
            let take = w.take.clone();
            match self.asm_try("Recognize Relationships", |a| {
                recognize::apply(a, &r, &take);
            }) {
                Ok(()) => {
                    let n = take.iter().filter(|t| **t).count();
                    self.file_status = Some(Ok(format!(
                        "Recognize Relationships: {n} relationships added"
                    )));
                    return;
                }
                Err(e) => {
                    self.file_status = Some(Err(format!("Recognize Relationships: {e}")));
                }
            }
        }
        if open && !cancel {
            self.asm_recognize = Some(w);
        }
    }

    /// Lights the hovered proposal's two references in the view (rule 23).
    pub(super) fn asm_recognize_view(&self, painter: &egui::Painter, rect: Rect) {
        let Some(w) = &self.asm_recognize else {
            return;
        };
        let Some(p) = w.hover.and_then(|k| w.found.proposals.get(k)) else {
            return;
        };
        self.draw_geom(
            painter,
            rect,
            &p.constraint.a,
            Color32::from_rgb(70, 140, 255),
        );
        self.draw_geom(
            painter,
            rect,
            &p.constraint.b,
            Color32::from_rgb(255, 170, 40),
        );
    }
}
