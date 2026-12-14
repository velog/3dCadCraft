//! The Design page of V-Belts, Synchronous Belts and Roller Chains (spec
//! 6.2-design-calculators §3.8, Inventor's Design tab in our layout): the
//! belt or chain chosen from the library (a category filter, a section
//! picture of each standard drawn from the table's numbers, sold standards
//! shown disabled with the reason), and the pulley list — one row per
//! pulley with its icon and description (rule 23), Add pulley / Add idler,
//! up / down, Flip wrap side, Delete, and the current row's properties
//! under the list (type, side, size, bore, placement and its values, the
//! shaft it stands on).

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::belt_window::{self as bw, Which};
use super::command_ui::RowEvents;
use super::part_planned::{PartDialog, Row};
use super::valuefield::ExprValue;
use crate::command::flow::Flow;
use crate::design::belt;
use crate::design::belt_layout::{self as layout, Kind, Place, Source};
use crate::design::belt_library::{self as lib, Entry};
use crate::design::belt_model::DriveKind;
use crate::design::chain;

/// A pulley row being dragged to another place in the list (its index).
struct RowDrag(usize);

/// The section picture's size in the list and on the Belt row.
const ICON: Vec2 = Vec2::new(36.0, 22.0);

/// Draws the section of library entry `e` in `rect`: a V-belt's trapezoid
/// (its top width and height), a synchronous belt's band with three teeth
/// (trapezoidal or round, at its pitch), a chain's two rollers between their
/// plates. Sizes without data get their category's usual proportions, grey.
pub(super) fn paint_section(p: &egui::Painter, rect: Rect, e: &Entry, ink: Color32) {
    let ink = if e.key.is_some() {
        ink
    } else {
        ink.gamma_multiply(0.4)
    };
    let fill = if e.key.is_some() {
        Color32::from_rgb(70, 110, 160)
    } else {
        Color32::from_gray(110)
    };
    let st = Stroke::new(1.0, ink);
    let c = rect.center();
    match e.drive {
        lib::Drive::VBelt => {
            let (top, h) = match e.key.and_then(belt::v_section) {
                Some(s) => (s.top, s.height),
                None if e.category == lib::NARROW => (10.0, 8.0),
                None => (13.0, 8.0),
            };
            // 40° belt flanks (the section's own angle).
            let bot = (top - 2.0 * h * 20f64.to_radians().tan()).max(top * 0.2);
            let k = (f64::from(rect.height() - 4.0) / h).min(f64::from(rect.width() - 4.0) / top);
            let (tw, bw_, hh) = ((top * k) as f32, (bot * k) as f32, (h * k) as f32);
            let pts = vec![
                Pos2::new(c.x - tw / 2.0, c.y - hh / 2.0),
                Pos2::new(c.x + tw / 2.0, c.y - hh / 2.0),
                Pos2::new(c.x + bw_ / 2.0, c.y + hh / 2.0),
                Pos2::new(c.x - bw_ / 2.0, c.y + hh / 2.0),
            ];
            p.add(egui::Shape::convex_polygon(pts, fill, st));
        }
        lib::Drive::Sync => {
            let prof = e.key.and_then(belt::sync_profile);
            let round = prof.map_or(e.category == lib::CURVILINEAR || e.standard == "AT", |s| {
                s.round
            });
            let double = e.category == lib::DOUBLE;
            let w = rect.width() - 4.0;
            let band = rect.height() * 0.28;
            let y0 = c.y - band / 2.0;
            p.rect(
                Rect::from_min_size(Pos2::new(rect.left() + 2.0, y0), Vec2::new(w, band)),
                1.0,
                fill,
                st,
                egui::StrokeKind::Middle,
            );
            let pitch = w / 3.0;
            let th = rect.height() * 0.3;
            for k in 0..3 {
                let x = rect.left() + 2.0 + pitch * (k as f32 + 0.5);
                for side in [1.0f32, -1.0] {
                    if side < 0.0 && !double {
                        continue;
                    }
                    let base = if side > 0.0 { y0 + band } else { y0 };
                    if round {
                        p.circle(Pos2::new(x, base), th * 0.75, fill, st);
                    } else {
                        let tip = base + side * th;
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                Pos2::new(x - pitch * 0.3, base),
                                Pos2::new(x + pitch * 0.3, base),
                                Pos2::new(x + pitch * 0.15, tip),
                                Pos2::new(x - pitch * 0.15, tip),
                            ],
                            fill,
                            st,
                        ));
                    }
                }
            }
        }
        lib::Drive::Chain => {
            let (pitch, roller, plate) = match e.key.and_then(chain::chain) {
                Some(s) => (s.pitch, s.roller, s.plate),
                None => (12.7, 8.0, 12.0),
            };
            let k = (f64::from(rect.width() - 6.0) / (pitch + plate))
                .min(f64::from(rect.height() - 4.0) / plate);
            let (pp, rr, hh) = ((pitch * k) as f32, (roller * k) as f32, (plate * k) as f32);
            let plate_r = Rect::from_center_size(c, Vec2::new(pp + hh, hh));
            p.rect(
                plate_r,
                hh / 2.0,
                fill.gamma_multiply(0.5),
                st,
                egui::StrokeKind::Middle,
            );
            for x in [c.x - pp / 2.0, c.x + pp / 2.0] {
                p.circle(Pos2::new(x, c.y), rr / 2.0, fill, st);
            }
        }
    }
}

/// Draws row `i`'s pulley as a small icon: a grooved pulley's rim notches,
/// a toothed pulley's or sprocket's teeth, a flat idler's plain rim; on the
/// belt's back a belt arc above it, inside the loop below it.
fn paint_member(p: &egui::Painter, rect: Rect, which: Which, r: &layout::Row, ink: Color32) {
    let c = rect.center();
    let rad = rect.height().min(rect.width()) * 0.32;
    let col = if r.kind == Kind::Flat {
        ink.gamma_multiply(0.7)
    } else {
        Color32::from_rgb(90, 160, 255)
    };
    p.circle_stroke(c, rad, Stroke::new(1.4, col));
    p.circle_filled(c, 1.6, col);
    if r.kind == Kind::Pulley {
        let teeth = match which {
            Which::VBelt => 0,
            Which::Sync => 10,
            Which::Chain => 8,
        };
        if teeth == 0 {
            // A groove: a V in the rim's top.
            p.line_segment(
                [
                    c + Vec2::new(-2.5, -rad - 1.5),
                    c + Vec2::new(0.0, -rad + 2.5),
                ],
                Stroke::new(1.0, col),
            );
            p.line_segment(
                [
                    c + Vec2::new(2.5, -rad - 1.5),
                    c + Vec2::new(0.0, -rad + 2.5),
                ],
                Stroke::new(1.0, col),
            );
        }
        for k in 0..teeth {
            let a = k as f32 / teeth as f32 * std::f32::consts::TAU;
            let d = Vec2::new(a.cos(), a.sin());
            p.line_segment([c + d * rad, c + d * (rad + 2.5)], Stroke::new(1.0, col));
        }
    }
    let belt = Color32::from_rgb(230, 170, 60);
    let y = if r.outside { -1.0 } else { 1.0 };
    let pts: Vec<Pos2> = (0..=8)
        .map(|k| {
            let a = std::f32::consts::PI * (0.15 + 0.7 * k as f32 / 8.0);
            c + Vec2::new(-a.cos() * (rad + 3.5), y * a.sin() * (rad + 3.5))
        })
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.6, belt)));
}

/// A short description of row `i` with its size taken (`size`).
fn describe(which: Which, i: usize, r: &layout::Row, size: f64) -> String {
    let what = match (which, r.kind) {
        (_, Kind::Flat) => "flat",
        (Which::VBelt, _) => "grooved",
        (Which::Sync, _) => "toothed",
        (Which::Chain, _) => "sprocket",
    };
    let size = match (which, r.kind) {
        (Which::VBelt, _) | (_, Kind::Flat) => format!("Ø{}", fmt(size)),
        _ => format!("z = {}", size.round()),
    };
    let side = if r.outside { ", on the back" } else { "" };
    let role = if i == 0 { " (driver)" } else { "" };
    let place = match r.source {
        Source::Component => r.place.name(),
        Source::Existing => "Existing",
        Source::Virtual => "Virtual",
    };
    format!(
        "{}{role}: {what} {size}{side} · {place}",
        bw::member_name(which, r.kind == Kind::Flat, i),
    )
}

fn fmt(v: f64) -> String {
    let t = format!("{v:.1}");
    t.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl PartDialog {
    /// The Design page of a belt or chain panel: the rows before the
    /// pulley list as usual (the belt row as the library chooser), the
    /// list, then the rest.
    pub(super) fn belt_design_page(
        &mut self,
        ui: &mut egui::Ui,
        ti: usize,
        rows: &'static [Row],
        flow: &Flow,
        ev: &mut RowEvents,
    ) {
        let Some(which) = bw::which_of(self) else {
            return;
        };
        self.belt.ensure();
        let lw = super::panels::label_width(ui.ctx());
        let split = rows
            .iter()
            .position(|r| matches!(*r, Row::Head("Pulleys" | "Sprockets")))
            .unwrap_or(rows.len());
        let (belt_label, _) = bw::belt_row(which);
        egui::Grid::new(("belt_design_top", which as u8))
            .num_columns(2)
            .min_col_width(lw)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                for (ri, r) in rows.iter().enumerate().take(split) {
                    match *r {
                        Row::Combo(l, ..) if l == belt_label => self.library_row(ui, which),
                        _ => self.row(ui, (ti, ri), r, flow, ev),
                    }
                }
            });
        if self.belt.library_open {
            self.library_list(ui, which);
        }
        ui.separator();
        self.pulley_list(ui, which);
        ui.add_space(4.0);
        egui::Grid::new(("belt_design_member", which as u8))
            .num_columns(2)
            .min_col_width(lw)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                self.member_details(ui, which, rows, ti, flow, ev);
            });
        ui.separator();
        egui::Grid::new(("belt_design_more", which as u8))
            .num_columns(2)
            .min_col_width(lw)
            .spacing([8.0, 6.0])
            .show(ui, |ui| {
                for (ri, r) in rows.iter().enumerate().skip(split + 1) {
                    if matches!(*r, Row::Sel(k, ..) if bw::ROW_SELECTORS.contains(&k)) {
                        continue;
                    }
                    self.row(ui, (ti, ri), r, flow, ev);
                }
            });
    }

    /// The library entry the panel's belt is (its chosen standard while that
    /// still holds the belt, else the first standard with it).
    pub(super) fn belt_entry(&self, which: Which) -> Option<(usize, &'static Entry)> {
        let key = bw::belt_key(which, self);
        let d = bw::lib_drive(which);
        let i = self
            .belt
            .standard
            .filter(|&i| {
                lib::LIBRARY
                    .get(i)
                    .is_some_and(|e| e.drive == d && e.key == Some(key))
            })
            .or_else(|| lib::first_with(d, key))?;
        Some((i, &lib::LIBRARY[i]))
    }

    /// The Belt (Chain) row: the chosen standard's picture and name; a click
    /// opens the library.
    fn library_row(&mut self, ui: &mut egui::Ui, which: Which) {
        let (label, _) = bw::belt_row(which);
        super::explain::plabel_help(ui, label, Some(bw::generator(which)));
        let ink = ui.visuals().text_color();
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(ICON, Sense::hover());
            if let Some((_, e)) = self.belt_entry(which) {
                paint_section(ui.painter(), r, e, ink);
                ui.label(RichText::new(e.label()).strong())
                    .on_hover_text(super::i18n::tr(e.category));
            }
            let b = ui
                .selectable_label(self.belt.library_open, super::i18n::tr("Library..."))
                .on_hover_text(super::i18n::tr(
                    "Choose the belt from the library (every standard with its section, filtered by category)",
                ));
            if b.clicked() {
                self.belt.library_open = !self.belt.library_open;
            }
        });
        ui.end_row();
    }

    /// The library list: the category filter, then every size of every
    /// standard with its section; sizes without data are disabled with the
    /// reason.
    fn library_list(&mut self, ui: &mut egui::Ui, which: Which) {
        let d = bw::lib_drive(which);
        let cats = lib::categories(d);
        let ink = ui.visuals().text_color();
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(super::i18n::tr("Category"));
                let shown = if self.belt.category == 0 {
                    super::i18n::tr("All").into_owned()
                } else {
                    cats.get(self.belt.category - 1)
                        .map_or_else(String::new, |c| super::i18n::tr(c).into_owned())
                };
                egui::ComboBox::from_id_salt(("belt_library_category", which as u8))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.belt.category, 0, super::i18n::tr("All"));
                        for (k, c) in cats.iter().enumerate() {
                            ui.selectable_value(&mut self.belt.category, k + 1, super::i18n::tr(c));
                        }
                    });
            });
            let chosen = self.belt_entry(which).map(|x| x.0);
            let mut pick = None;
            egui::ScrollArea::vertical()
                .id_salt(("belt_library", which as u8))
                .max_height(220.0)
                .show(ui, |ui| {
                    let cat = self
                        .belt
                        .category
                        .checked_sub(1)
                        .and_then(|k| cats.get(k))
                        .copied();
                    let mut last = "";
                    for (i, e) in lib::entries(d) {
                        if cat.is_some_and(|c| c != e.category) {
                            continue;
                        }
                        if e.standard != last {
                            last = e.standard;
                            ui.label(
                                RichText::new(format!(
                                    "{} · {}",
                                    e.standard,
                                    super::i18n::tr(e.category)
                                ))
                                .small()
                                .weak(),
                            );
                        }
                        let r = ui
                            .horizontal(|ui| {
                                let (rect, _) = ui.allocate_exact_size(ICON, Sense::hover());
                                paint_section(ui.painter(), rect, e, ink);
                                let text = format!("{}  {}", e.name, dims(e));
                                ui.add_enabled(
                                    e.key.is_some(),
                                    egui::Button::selectable(chosen == Some(i), text),
                                )
                            })
                            .inner;
                        if r.clicked() {
                            pick = Some(i);
                        }
                        if let Some(why) = e.reason() {
                            r.on_disabled_hover_text(super::i18n::tr(why));
                        }
                    }
                });
            if let Some(i) = pick {
                self.choose_entry(which, i);
            }
        });
    }

    /// Takes library entry `i` as the belt (chain).
    pub(super) fn choose_entry(&mut self, which: Which, i: usize) {
        let Some(key) = lib::LIBRARY.get(i).and_then(|e| e.key) else {
            return;
        };
        let (label, list) = bw::belt_row(which);
        if let Some(k) = list.iter().position(|x| *x == key) {
            self.set_index(0, label, k);
            self.belt.standard = Some(i);
            self.belt.library_open = false;
        }
    }

    /// The pulley list: a row per pulley (icon, description, its buttons),
    /// then Add pulley / Add idler.
    fn pulley_list(&mut self, ui: &mut egui::Ui, which: Which) {
        let kind = bw::drive_kind(which, self).ok().map(|k| k.0);
        let sizes = kind
            .map(|k| layout::sizes(&k, &self.belt.rows))
            .unwrap_or_default();
        let head = if which == Which::Chain {
            "Sprockets"
        } else {
            "Pulleys"
        };
        ui.label(RichText::new(super::i18n::tr(head)).strong());
        ui.add(
            egui::Label::new(
                RichText::new(super::i18n::tr(
                    "in travel order; the first drives, the last sliding one meets the length",
                ))
                .weak()
                .small(),
            )
            .wrap(),
        );
        let ink = ui.visuals().text_color();
        let n = self.belt.rows.len();
        // A row the belt cannot run round is red, with the reason (the
        // path's fault names the rows in the list's order).
        let fault = kind.and_then(|k| layout::fault(k, &self.belt.rows));
        let red = super::theme::tokens().error;
        let mut act: Option<(usize, u8)> = None;
        let mut dropped: Option<(usize, usize)> = None;
        for i in 0..n {
            let r = self.belt.rows[i];
            let sel = i == self.belt.current;
            let bad = fault.as_ref().filter(|f| f.members.contains(&i));
            let line = ui.horizontal(|ui| {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                paint_member(ui.painter(), rect, which, &r, if bad.is_some() { red } else { ink });
                let text = describe(which, i, &r, sizes.get(i).copied().unwrap_or(r.size));
                let tip = match bad {
                    Some(f) => format!("{text}\n{}", super::i18n::tr(&f.to_string())),
                    None => format!(
                        "{text}\n{}",
                        super::i18n::tr("Drag the row to change the travel order")
                    ),
                };
                // The row's buttons from the right edge, the description in
                // what is left (cut with an ellipsis, whole on hover).
                // The panel may be wider than what shows: keep to the visible
                // part.
                let right = ui.clip_rect().right().min(ui.max_rect().right()) - 4.0;
                let room = (right - ui.cursor().left()).max(160.0);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(Vec2::new(room, 22.0), layout, |ui| {
                    let del = ui.add_enabled(
                        n > 2,
                        super::theme::GlyphButton(super::theme::Glyph::Close),
                    );
                    if del.clicked() {
                        act = Some((i, 4));
                    }
                    del.on_disabled_hover_text(super::i18n::tr(
                        "A drive needs at least two pulleys",
                    ));
                    if ui
                        .small_button(super::i18n::tr("Flip"))
                        .on_hover_text(super::i18n::tr(
                            "Flips the wrap side; the belt runs round this pulley from the other side (inside the loop or on its back)",
                        ))
                        .clicked()
                    {
                        act = Some((i, 3));
                    }
                    if super::theme::glyph(ui, super::theme::Glyph::Down).clicked() {
                        act = Some((i, 2));
                    }
                    if super::theme::glyph(ui, super::theme::Glyph::Up).clicked() {
                        act = Some((i, 1));
                    }
                    let w = ui.available_width().max(60.0);
                    let label = if bad.is_some() {
                        egui::RichText::new(&text).color(red)
                    } else {
                        egui::RichText::new(&text)
                    };
                    let l = ui
                        .add_sized(
                            [w, 20.0],
                            egui::Button::selectable(sel, label).truncate(),
                        )
                        .interact(Sense::click_and_drag())
                        .on_hover_text(&tip);
                    // Drag a row to another place in the list (Inventor).
                    if l.drag_started() {
                        l.dnd_set_drag_payload(RowDrag(i));
                    }
                    if l.clicked() {
                        act = Some((i, 0));
                    }
                });
            });
            // Dropped on this row: before it in its upper half, after it in
            // its lower half; a line shows where while it is held.
            let rr = line.response.rect;
            let below = |ui: &egui::Ui| {
                ui.input(|x| x.pointer.interact_pos())
                    .is_some_and(|p| p.y > rr.center().y)
            };
            if let Some(d) = line.response.dnd_hover_payload::<RowDrag>()
                && d.0 != i
            {
                let y = if below(ui) { rr.bottom() } else { rr.top() };
                ui.painter().hline(
                    rr.x_range(),
                    y,
                    Stroke::new(2.0, super::theme::tokens().accent),
                );
            }
            if let Some(d) = line.response.dnd_release_payload::<RowDrag>() {
                let to = i + usize::from(below(ui));
                // Removing the row first shifts the places after it.
                let to = if d.0 < to { to - 1 } else { to };
                dropped = Some((d.0, to.min(n - 1)));
            }
        }
        if let Some(f) = &fault {
            ui.add(
                egui::Label::new(
                    RichText::new(format!(
                        "{} {}",
                        super::i18n::tr("Warning:"),
                        super::i18n::tr(&f.to_string())
                    ))
                    .color(red)
                    .small(),
                )
                .wrap(),
            );
        }
        if let Some((from, to)) = dropped
            && from != to
        {
            self.belt.move_row(from, to);
            return;
        }
        ui.horizontal(|ui| {
            if ui
                .button(format!("+ {}", super::i18n::tr(if which == Which::Chain { "Add Sprocket" } else { "Add Pulley" })))
                .on_hover_text(super::i18n::tr(
                    "Adds a pulley below the drive, in the list where the belt runs round it (move it after)",
                ))
                .clicked()
            {
                act = Some((n, 5));
            }
            if ui
                .button(format!("+ {}", super::i18n::tr("Add Idler")))
                .on_hover_text(super::i18n::tr(
                    "Adds a flat idler on the back of the longest span (a tensioner when it slides or turns)",
                ))
                .clicked()
            {
                act = Some((n, 6));
            }
        });
        let Some((i, what)) = act else {
            return;
        };
        let before = self.belt.rows.clone();
        let kind = kind.unwrap_or(DriveKind::VBelt {
            section: &belt::V_SECTIONS[0],
            belts: 1,
        });
        match what {
            0 => {
                self.belt.current = i;
                self.active = Some(bw::SHAFT);
            }
            1 => self.belt.shift(i, true),
            2 => self.belt.shift(i, false),
            3 => {
                layout::flip(kind, &mut self.belt.rows, i);
                self.belt.current = i;
            }
            4 => self.belt.remove(i),
            5 => {
                let (k, r) = layout::new_pulley(kind, &self.belt.rows);
                self.belt.insert(k, r);
            }
            _ => {
                let (k, r) = layout::new_idler(kind, &self.belt.rows);
                self.belt.insert(k, r);
            }
        }
        // Places the list computed are shown to a hundredth of a millimetre.
        if self.belt.rows != before {
            let round = |v: f64| (v * 100.0).round() / 100.0;
            for r in &mut self.belt.rows {
                r.at = [round(r.at[0]), round(r.at[1])];
                r.pivot = [round(r.pivot[0]), round(r.pivot[1])];
            }
        }
    }

    /// The current row's properties.
    fn member_details(
        &mut self,
        ui: &mut egui::Ui,
        which: Which,
        rows: &'static [Row],
        ti: usize,
        flow: &Flow,
        ev: &mut RowEvents,
    ) {
        let g = Some(bw::generator(which));
        let i = self
            .belt
            .current
            .min(self.belt.rows.len().saturating_sub(1));
        let Some(mut r) = self.belt.rows.get(i).copied() else {
            return;
        };
        let kind = bw::drive_kind(which, self).ok().map(|k| k.0);
        let taken = kind
            .map(|k| layout::sizes(&k, &self.belt.rows)[i])
            .unwrap_or(r.size);
        ui.label(RichText::new(bw::member_name(which, r.kind == Kind::Flat, i)).strong());
        ui.end_row();
        // Inventor's pulley source: a new part, a part already in the
        // assembly, or calculation only.
        super::explain::plabel_help(ui, "Source", g);
        let mut si = r.source.index();
        egui::ComboBox::from_id_salt(("belt_member_source", i))
            .selected_text(super::i18n::tr(r.source.name()))
            .show_ui(ui, |ui| {
                for x in Source::ALL {
                    ui.selectable_value(&mut si, x.index(), super::i18n::tr(x.name()));
                }
            });
        ui.end_row();
        let source = Source::ALL[si];
        if source != r.source {
            if source == Source::Existing {
                // It stands where it is: on geometry, and the next click
                // picks it.
                r.place = Place::Geometry;
                self.active = Some(bw::SHAFT);
            }
            r.source = source;
        }
        super::explain::plabel_help(ui, "Pulley Type", g);
        let types = [
            match which {
                Which::VBelt => "Grooved",
                Which::Sync => "Toothed",
                Which::Chain => "Sprocket",
            },
            "Flat (idler)",
        ];
        let mut t = usize::from(r.kind == Kind::Flat);
        egui::ComboBox::from_id_salt(("belt_member_type", i))
            .selected_text(super::i18n::tr(types[t]))
            .show_ui(ui, |ui| {
                for (k, x) in types.iter().enumerate() {
                    ui.selectable_value(&mut t, k, super::i18n::tr(x));
                }
            });
        ui.end_row();
        r.kind = if t == 1 { Kind::Flat } else { Kind::Pulley };
        super::explain::plabel_help(ui, "Wrap Side", g);
        let mut flip = false;
        ui.horizontal(|ui| {
            ui.label(super::i18n::tr(if r.outside {
                "On the belt's back (outside the loop)"
            } else {
                "Inside the loop"
            }));
            flip = ui.button(super::i18n::tr("Flip")).clicked();
        });
        ui.end_row();
        let (size_label, unit) = match (which, r.kind) {
            (_, Kind::Flat) => ("Diameter", " mm"),
            (Which::VBelt, _) => ("Datum Diameter", " mm"),
            _ => ("Number of Teeth", ""),
        };
        super::explain::plabel_help(ui, size_label, g);
        ui.horizontal(|ui| {
            let mut v = taken;
            if ui
                .add(ExprValue::new(&mut v).suffix(unit).cursor(size_label))
                .changed()
                && v > 0.0
            {
                r.size = if unit.is_empty() { v.round() } else { v };
            }
            if r.size > 0.0 {
                if ui
                    .small_button(super::i18n::tr("Auto"))
                    .on_hover_text(super::i18n::tr(
                        "Back to the automatic size (the smallest good one, twice it for a driven pulley)",
                    ))
                    .clicked()
                {
                    r.size = 0.0;
                }
            } else {
                ui.label(RichText::new(super::i18n::tr("automatic")).weak().small());
            }
        });
        ui.end_row();
        // A bore only for a part this drive makes (an Existing or Virtual
        // row has none: the row is left out, not greyed).
        if r.source.makes_part() {
            super::explain::plabel_help(ui, "Bore", g);
            ui.add(ExprValue::new(&mut r.bore).suffix(" mm").cursor("Bore"));
            ui.end_row();
        }
        let mut pk = r.place.index();
        let existing = r.source == Source::Existing;
        // An existing pulley stands where it is, on its own axis: no
        // Placement choice, no X / Y, only the pick of its geometry.
        if !existing {
            super::explain::plabel_help(ui, "Placement", g);
            egui::ComboBox::from_id_salt(("belt_member_place", i))
                .selected_text(super::i18n::tr(r.place.name()))
                .show_ui(ui, |ui| {
                    for p in Place::ALL {
                        ui.selectable_value(&mut pk, p.index(), super::i18n::tr(p.name()));
                    }
                });
            ui.end_row();
        }
        let place = Place::ALL[pk];
        if place == Place::Rotation
            && r.place != Place::Rotation
            && let Some(k) = kind
        {
            // A new arm: its centre beside the pulley along the span it
            // presses, so the arm pushes it into the belt.
            let d = layout::drive(k, &self.belt.rows);
            let p = layout::arm_pivot(&d, &self.belt.rows, i);
            r.pivot = p.map(|v| (v * 100.0).round() / 100.0);
        }
        if place == Place::Geometry && r.place != Place::Geometry {
            // On geometry: the Shaft selector takes the next click.
            self.active = Some(bw::SHAFT);
        }
        r.place = place;
        let shaft = self.belt.shafts.get(i).cloned().flatten();
        if place == Place::Geometry {
            if let Some(row) = rows
                .iter()
                .enumerate()
                .find(|(_, x)| matches!(**x, Row::Sel(bw::SHAFT, ..)))
            {
                self.row(ui, (ti, row.0), row.1, flow, ev);
            }
            if shaft.is_none() {
                super::panels::plabel(ui, "");
                let (text, warn) = if existing {
                    (
                        "Pick the existing pulley's cylindrical face or circular edge",
                        true,
                    )
                } else {
                    ("Until a shaft is picked the pulley stands at X / Y", false)
                };
                let t = RichText::new(super::i18n::tr(text)).italics();
                ui.add(
                    egui::Label::new(if warn {
                        t.color(super::theme::tokens().warning)
                    } else {
                        t.weak()
                    })
                    .wrap(),
                );
                ui.end_row();
            }
        }
        let start = if place.moves() { "Start X" } else { "X" };
        let start_y = if place.moves() { "Start Y" } else { "Y" };
        let typed_xy = !(place == Place::Geometry && shaft.is_some());
        if !existing {
            super::explain::plabel_help(ui, start, g);
            ui.add_enabled(
                typed_xy,
                ExprValue::new(&mut r.at[0]).suffix(" mm").cursor(start),
            );
            ui.end_row();
            super::explain::plabel_help(ui, start_y, g);
            ui.add_enabled(
                typed_xy,
                ExprValue::new(&mut r.at[1]).suffix(" mm").cursor(start_y),
            );
            ui.end_row();
        }
        // The row's own selector for its arm centre / sliding direction:
        // optional, a pick fills the numbers under it.
        let sel_key = match place {
            Place::Rotation => Some(bw::ARM),
            Place::ControlledSliding => Some(bw::SLIDE),
            _ => None,
        };
        if let Some(key) = sel_key
            && let Some(row) = rows
                .iter()
                .enumerate()
                .find(|(_, x)| matches!(**x, Row::Sel(k, ..) if k == key))
        {
            self.row(ui, (ti, row.0), row.1, flow, ev);
        }
        if place == Place::ControlledSliding {
            super::explain::plabel_help(ui, "Slide Direction", g);
            ui.add(
                ExprValue::new(&mut r.angle)
                    .suffix("°")
                    .cursor("Slide Direction"),
            );
            ui.end_row();
        }
        if place == Place::Rotation {
            super::explain::plabel_help(ui, "Arm Center X", g);
            ui.add(
                ExprValue::new(&mut r.pivot[0])
                    .suffix(" mm")
                    .cursor("Arm Center X"),
            );
            ui.end_row();
            super::explain::plabel_help(ui, "Arm Center Y", g);
            ui.add(
                ExprValue::new(&mut r.pivot[1])
                    .suffix(" mm")
                    .cursor("Arm Center Y"),
            );
            ui.end_row();
            super::panels::plabel(ui, "");
            let arm = (r.at[0] - r.pivot[0]).hypot(r.at[1] - r.pivot[1]);
            ui.label(
                RichText::new(format!("{} {} mm", super::i18n::tr("Arm length"), fmt(arm))).weak(),
            );
            ui.end_row();
        }
        if r != self.belt.rows[i] {
            self.belt.rows[i] = r;
        }
        if flip && let Some(k) = kind {
            layout::flip(k, &mut self.belt.rows, i);
            let round = |v: f64| (v * 100.0).round() / 100.0;
            let r = &mut self.belt.rows[i];
            r.at = [round(r.at[0]), round(r.at[1])];
            r.pivot = [round(r.pivot[0]), round(r.pivot[1])];
        }
    }
}

/// The library entry's key sizes as text.
fn dims(e: &Entry) -> String {
    match e.drive {
        lib::Drive::VBelt => e
            .key
            .and_then(belt::v_section)
            .map_or_else(String::new, |s| {
                format!("{} × {} mm", fmt(s.top), fmt(s.height))
            }),
        lib::Drive::Sync => e
            .key
            .and_then(belt::sync_profile)
            .map_or_else(String::new, |s| format!("p = {} mm", fmt(s.pitch))),
        lib::Drive::Chain => e.key.and_then(chain::chain).map_or_else(String::new, |s| {
            format!("p = {} mm, Ø{} roller", fmt(s.pitch), fmt(s.roller))
        }),
    }
}
