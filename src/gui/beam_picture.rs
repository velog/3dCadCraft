//! The Beam and Column Calculator's picture (spec 6.2-design-calculators
//! §3.12, the owner's generator rules of 2026-12-10): the beam from the side
//! to scale with its supports and loads, their positions as dimensions
//! clicked to type in place, and a graph along the beam under it.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::sync::{Mutex, OnceLock};

use super::beam_window::{CURVES, Item, calculate, curve, is_beam};
use super::cam_picture::{HEIGHT, error_text, fmt};
use super::part_planned::PartDialog;
use super::valuefield::ExprValue;
use crate::design::beam_column::{Load, SupportKind};

/// What an in-place box edits.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Length,
    Support(usize),
    Load(usize),
    LoadEnd(usize),
}

#[derive(Clone, Debug)]
struct DimBox {
    target: Target,
    at: Pos2,
    value: f64,
    fresh: u8,
}

fn dim_box() -> &'static Mutex<Option<DimBox>> {
    static D: OnceLock<Mutex<Option<DimBox>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// The graph's height under the beam.
const GRAPH: f32 = 170.0;

/// Draws the calculator's picture (nothing for another command).
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    if !is_beam(d) {
        return;
    }
    let width = ui.available_width().max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let tok = super::theme::tokens();
    let ink = ui.visuals().text_color();
    let faint = ink.gamma_multiply(0.5);
    let red = Color32::from_rgb(220, 80, 70);
    let l = d.num(0, "Beam Length").unwrap_or(0.0);
    let section = super::beam_window::section_of(d);
    let (s, l) = match section {
        Ok(s) if l > 0.0 => (s, l),
        Ok(_) => {
            error_text(
                &painter,
                rect,
                "The beam's length must be positive",
                tok.error,
            );
            return;
        }
        Err(e) => {
            error_text(
                &painter,
                rect,
                &format!("The section cannot be laid out: {e}"),
                tok.error,
            );
            return;
        }
    };
    let n = crate::design::beam_column::SectionNumbers::of(&s, d.check(0, "Flip Section"));
    // The bar to scale: x along the picture, its height at the same scale
    // (at least a few pixels).
    let margin = 36.0;
    let x0 = rect.left() + margin;
    let x1 = rect.right() - margin;
    let k = f64::from(x1 - x0) / l;
    let sx = |x: f64| x0 + (x * k) as f32;
    let mid = rect.top() + HEIGHT * 0.42;
    let half = ((n.height * k) as f32 / 2.0).clamp(2.5, 40.0);
    let bar = Rect::from_min_max(Pos2::new(x0, mid - half), Pos2::new(x1, mid + half));
    painter.rect_filled(bar, 0.0, ink.gamma_multiply(0.18));
    painter.rect_stroke(bar, 0.0, Stroke::new(1.2, ink), egui::StrokeKind::Middle);
    // Lit: the list's row under the cursor, else the picture's dimension
    // hovered last frame.
    let hover_id = egui::Id::new("beam_picture_hover");
    let lit = d
        .beam
        .lit
        .or_else(|| ui.data(|m| m.get_temp::<Option<Item>>(hover_id)).flatten());
    let mut hovered: Option<Item> = None;
    let colour = |it: Item, base: Color32| if lit == Some(it) { tok.accent } else { base };
    let mut dims: Vec<(Target, String, Pos2, f64)> = Vec::new();
    // Supports under the bar.
    for (i, sp) in d.beam.supports.iter().enumerate() {
        let c = colour(Item::Support(i), ink);
        let x = sx(sp.x.clamp(0.0, l));
        let top = Pos2::new(x, mid + half);
        let st = Stroke::new(1.4, c);
        match sp.kind {
            SupportKind::Restraint => {
                let w =
                    Rect::from_center_size(Pos2::new(x, mid), Vec2::new(6.0, 2.0 * half + 24.0));
                painter.rect_filled(w, 0.0, c.gamma_multiply(0.35));
                painter.rect_stroke(w, 0.0, st, egui::StrokeKind::Middle);
            }
            SupportKind::Fixed | SupportKind::Free => {
                let h = 14.0;
                let pts = vec![top, top + Vec2::new(-9.0, h), top + Vec2::new(9.0, h)];
                painter.add(egui::Shape::convex_polygon(pts, c.gamma_multiply(0.25), st));
                let base = top.y
                    + h
                    + if sp.kind == SupportKind::Free {
                        8.0
                    } else {
                        2.0
                    };
                if sp.kind == SupportKind::Free {
                    for dx in [-5.0, 5.0] {
                        painter.circle_stroke(Pos2::new(x + dx, top.y + h + 3.5), 3.0, st);
                    }
                }
                painter.line_segment([Pos2::new(x - 13.0, base), Pos2::new(x + 13.0, base)], st);
                for j in 0..5 {
                    let a = x - 12.0 + j as f32 * 6.0;
                    painter.line_segment(
                        [Pos2::new(a, base), Pos2::new(a - 4.0, base + 5.0)],
                        Stroke::new(1.0, c),
                    );
                }
            }
        }
        dims.push((
            Target::Support(i),
            fmt(sp.x),
            Pos2::new(x, mid + half + 38.0 + (i % 2) as f32 * 14.0),
            sp.x,
        ));
    }
    // Loads over the bar.
    let arrow = |p: &egui::Painter, from: Pos2, to: Pos2, c: Color32| {
        p.line_segment([from, to], Stroke::new(1.6, c));
        let d = (to - from).normalized();
        let n = Vec2::new(-d.y, d.x);
        let tip = vec![to, to - d * 8.0 + n * 4.0, to - d * 8.0 - n * 4.0];
        p.add(egui::Shape::convex_polygon(tip, c, Stroke::NONE));
    };
    let top = mid - half;
    for (i, ld) in d.beam.loads.iter().enumerate() {
        let c = colour(Item::Load(i), red);
        let row = (i % 3) as f32;
        match *ld {
            Load::Force { x, angle, .. } => {
                let px = sx(x);
                let v = angle.to_radians().sin() as f32;
                if v.abs() < 0.2 {
                    // Across the picture: the sign of a vector seen end on.
                    let ctr = Pos2::new(px, top - 22.0);
                    painter.circle_stroke(ctr, 6.0, Stroke::new(1.6, c));
                    if angle.to_radians().cos() > 0.0 {
                        painter.circle_filled(ctr, 2.0, c);
                    } else {
                        let e = 4.0;
                        painter.line_segment(
                            [ctr + Vec2::new(-e, -e), ctr + Vec2::new(e, e)],
                            Stroke::new(1.4, c),
                        );
                        painter.line_segment(
                            [ctr + Vec2::new(-e, e), ctr + Vec2::new(e, -e)],
                            Stroke::new(1.4, c),
                        );
                    }
                } else if v < 0.0 {
                    arrow(&painter, Pos2::new(px, top - 46.0), Pos2::new(px, top), c);
                } else {
                    arrow(
                        &painter,
                        Pos2::new(px, mid + half + 2.0),
                        Pos2::new(px, top - 40.0),
                        c,
                    );
                }
                dims.push((
                    Target::Load(i),
                    fmt(x),
                    Pos2::new(px, rect.top() + 12.0 + row * 14.0),
                    x,
                ));
            }
            Load::Axial { x, force } => {
                let px = sx(x);
                let dir = if force >= 0.0 { 1.0 } else { -1.0 };
                arrow(
                    &painter,
                    Pos2::new(px - dir * 30.0, mid),
                    Pos2::new(px + dir * 4.0, mid),
                    c,
                );
                dims.push((
                    Target::Load(i),
                    fmt(x),
                    Pos2::new(px, rect.top() + 12.0 + row * 14.0),
                    x,
                ));
            }
            Load::Continuous {
                x0: a,
                x1: b,
                angle,
                ..
            } => {
                let (pa, pb) = (sx(a), sx(b));
                let down = angle.to_radians().sin() <= 0.0;
                let y = top - 30.0;
                painter.line_segment([Pos2::new(pa, y), Pos2::new(pb, y)], Stroke::new(1.2, c));
                let count = (((pb - pa) / 22.0).round() as usize).max(1);
                for j in 0..=count {
                    let px = pa + (pb - pa) * j as f32 / count as f32;
                    if down {
                        arrow(&painter, Pos2::new(px, y), Pos2::new(px, top), c);
                    } else {
                        arrow(&painter, Pos2::new(px, top), Pos2::new(px, y), c);
                    }
                }
                dims.push((
                    Target::Load(i),
                    fmt(a),
                    Pos2::new(pa, rect.top() + 12.0 + row * 14.0),
                    a,
                ));
                dims.push((
                    Target::LoadEnd(i),
                    fmt(b),
                    Pos2::new(pb, rect.top() + 12.0 + row * 14.0),
                    b,
                ));
            }
            Load::Moment { x, moment, .. } | Load::Torque { x, torque: moment } => {
                let px = sx(x);
                let ctr = Pos2::new(px, mid);
                let r = half + 12.0;
                let torque = matches!(ld, Load::Torque { .. });
                if torque {
                    // A double arrow along the axis.
                    let dir = if moment >= 0.0 { 1.0 } else { -1.0 };
                    arrow(
                        &painter,
                        ctr - Vec2::new(dir * 26.0, 0.0),
                        ctr + Vec2::new(dir * 6.0, 0.0),
                        c,
                    );
                    arrow(
                        &painter,
                        ctr - Vec2::new(dir * 26.0, 0.0),
                        ctr - Vec2::new(dir * 2.0, 0.0),
                        c,
                    );
                } else {
                    let ccw = moment >= 0.0;
                    let pts: Vec<Pos2> = (0..=16)
                        .map(|j| {
                            let t = std::f32::consts::PI * (0.15 + 0.7 * j as f32 / 16.0);
                            ctr + Vec2::new(t.cos() * r, -t.sin() * r)
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts.clone(), Stroke::new(1.6, c)));
                    let (end, prev) = if ccw {
                        (pts[16], pts[15])
                    } else {
                        (pts[0], pts[1])
                    };
                    arrow(&painter, prev, end, c);
                }
                dims.push((
                    Target::Load(i),
                    fmt(x),
                    Pos2::new(px, rect.top() + 12.0 + row * 14.0),
                    x,
                ));
            }
        }
    }
    // The length.
    let ly = rect.bottom() - 18.0;
    painter.line_segment(
        [Pos2::new(x0, ly), Pos2::new(x1, ly)],
        Stroke::new(1.0, faint),
    );
    for x in [x0, x1] {
        painter.line_segment(
            [Pos2::new(x, ly - 5.0), Pos2::new(x, ly + 5.0)],
            Stroke::new(1.0, faint),
        );
    }
    dims.push((
        Target::Length,
        format!("L = {}", fmt(l)),
        Pos2::new((x0 + x1) / 2.0, ly - 8.0),
        l,
    ));
    // Each dimension clickable.
    for (target, text, at, value) in dims {
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), ink);
        let r = Rect::from_center_size(at, galley.size()).expand(2.0);
        let resp = ui.interact(
            r,
            ui.id().with(("beam_dim", format!("{target:?}"))),
            Sense::click(),
        );
        painter.rect_filled(r, 2.0, ui.visuals().extreme_bg_color);
        if resp.hovered() {
            painter.rect_stroke(
                r,
                2.0,
                Stroke::new(1.0, tok.accent),
                egui::StrokeKind::Outside,
            );
            hovered = match target {
                Target::Support(i) => Some(Item::Support(i)),
                Target::Load(i) | Target::LoadEnd(i) => Some(Item::Load(i)),
                Target::Length => None,
            };
        }
        painter.galley(r.min + Vec2::splat(2.0), galley, ink);
        if resp.clicked()
            && let Ok(mut b) = dim_box().lock()
        {
            *b = Some(DimBox {
                target,
                at: r.left_bottom(),
                value,
                fresh: 2,
            });
        }
        resp.on_hover_text(super::i18n::tr("Click to type the value"));
    }
    ui.data_mut(|m| m.insert_temp(hover_id, hovered));
    ui.label(
        egui::RichText::new(super::i18n::tr(
            "Drawn to scale; click a dimension to change it",
        ))
        .weak()
        .small(),
    );
    edit_box(d, ui.ctx());
    graph(d, ui);
}

/// The in-place box of the dimension being edited; Enter writes it, Esc or
/// a click elsewhere leaves it.
fn edit_box(d: &mut PartDialog, ctx: &egui::Context) {
    let Some(mut e) = dim_box().lock().ok().and_then(|b| b.clone()) else {
        return;
    };
    let fresh = e.fresh;
    if fresh > 0 {
        ctx.request_repaint();
    }
    let mut v = e.value;
    let before = v;
    let mut done = false;
    let area = egui::Area::new(egui::Id::new("beam_dim_edit"))
        .order(egui::Order::Foreground)
        .fixed_pos(e.at)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let id = ui.next_auto_id();
                let n = fmt(v).chars().count() + 3;
                let r = ui.add(ExprValue::new(&mut v).suffix(" mm"));
                if e.fresh == 1 {
                    let te = id.with("te");
                    let mut st = egui::TextEdit::load_state(ui.ctx(), te).unwrap_or_default();
                    st.cursor.set_char_range(Some(egui::text::CCursorRange::two(
                        egui::text::CCursor::new(0),
                        egui::text::CCursor::new(n),
                    )));
                    st.store(ui.ctx(), te);
                    ui.memory_mut(|m| m.request_focus(te));
                }
                e.fresh = e.fresh.saturating_sub(1);
                if r.changed() {
                    done = true;
                }
            });
        });
    if done && (v - before).abs() > 0.0 && v.is_finite() {
        let b = &mut d.beam;
        match e.target {
            Target::Length => d.set_num(0, "Beam Length", v),
            Target::Support(i) => {
                if let Some(s) = b.supports.get_mut(i) {
                    s.x = v;
                }
            }
            Target::Load(i) => {
                if let Some(l) = b.loads.get_mut(i) {
                    *l.x_mut() = v;
                }
            }
            Target::LoadEnd(i) => {
                if let Some(Load::Continuous { x1, .. }) = b.loads.get_mut(i) {
                    *x1 = v;
                }
            }
        }
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let away = fresh == 0
        && ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|q| !area.response.rect.contains(q));
    if let Ok(mut b) = dim_box().lock() {
        *b = (!(done || esc || away)).then_some(e);
    }
}

/// The graph along the beam of the quantity chosen above it.
fn graph(d: &PartDialog, ui: &mut egui::Ui) {
    let Ok(c) = calculate(d, &d.beam) else {
        return;
    };
    let Some((_, r)) = &c.beam else {
        return;
    };
    let id = egui::Id::new("beam_graph_curve");
    let mut k: usize = ui.data(|m| m.get_temp(id)).unwrap_or(1);
    ui.horizontal(|ui| {
        ui.label(super::i18n::tr("Graph"));
        egui::ComboBox::from_id_salt("beam_graph_combo")
            .selected_text(super::i18n::tr(CURVES[k.min(CURVES.len() - 1)].0))
            .show_ui(ui, |ui| {
                for (j, c) in CURVES.iter().enumerate() {
                    ui.selectable_value(&mut k, j, super::i18n::tr(c.0));
                }
            });
    });
    k = k.min(CURVES.len() - 1);
    ui.data_mut(|m| m.insert_temp(id, k));
    let (_, unit, scale) = CURVES[k];
    let width = ui.available_width().max(260.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, GRAPH), Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let ink = ui.visuals().text_color();
    let faint = ink.gamma_multiply(0.4);
    let accent = super::theme::tokens().accent;
    let l = r.stations.last().map_or(1.0, |s| s.x).max(1e-9);
    let ys: Vec<f64> = r.stations.iter().map(|s| curve(s, k) * scale).collect();
    let (lo, hi) = ys
        .iter()
        .fold((0.0f64, 0.0f64), |(a, b), &y| (a.min(y), b.max(y)));
    let span = (hi - lo).max(1e-12);
    // The left margin holds the axis numbers: measured, not guessed (36 px
    // cut "100.65" off).
    let label_w = [hi, lo]
        .iter()
        .map(|v| {
            p.layout_no_wrap(fmt_sig(*v), egui::FontId::proportional(11.0), faint)
                .size()
                .x
        })
        .fold(0.0f32, f32::max);
    let mut inner = rect.shrink2(Vec2::new(12.0, 16.0));
    inner.min.x = rect.left() + label_w + 10.0;
    let px = |x: f64| inner.left() + (x / l) as f32 * inner.width();
    let py = |y: f64| inner.bottom() - ((y - lo) / span) as f32 * inner.height();
    p.line_segment(
        [
            Pos2::new(inner.left(), py(0.0)),
            Pos2::new(inner.right(), py(0.0)),
        ],
        Stroke::new(1.0, faint),
    );
    let pts: Vec<Pos2> = r
        .stations
        .iter()
        .zip(&ys)
        .map(|(s, &y)| Pos2::new(px(s.x), py(y)))
        .collect();
    p.add(egui::Shape::line(pts, Stroke::new(1.8, accent)));
    let font = egui::FontId::proportional(11.0);
    let at_max = ys
        .iter()
        .zip(&r.stations)
        .max_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
    if let Some((&y, s)) = at_max {
        let q = Pos2::new(px(s.x), py(y));
        p.circle_filled(q, 3.0, accent);
        p.text(
            q + Vec2::new(4.0, if y >= 0.0 { -4.0 } else { 4.0 }),
            if y >= 0.0 {
                egui::Align2::LEFT_BOTTOM
            } else {
                egui::Align2::LEFT_TOP
            },
            format!("{} {unit} at {} mm", fmt_sig(y), fmt(s.x)),
            font.clone(),
            ink,
        );
    }
    p.text(
        Pos2::new(inner.left() - 4.0, py(hi)),
        egui::Align2::RIGHT_CENTER,
        fmt_sig(hi),
        font.clone(),
        faint,
    );
    p.text(
        Pos2::new(inner.left() - 4.0, py(lo)),
        egui::Align2::RIGHT_CENTER,
        fmt_sig(lo),
        font.clone(),
        faint,
    );
    p.text(
        Pos2::new(inner.right(), rect.bottom() - 2.0),
        egui::Align2::RIGHT_BOTTOM,
        format!("x, mm · {unit}"),
        font,
        faint,
    );
    // The value under the cursor.
    if let Some(h) = resp.hover_pos() {
        let x = f64::from((h.x - inner.left()) / inner.width()).clamp(0.0, 1.0) * l;
        if let Some((s, &y)) = r
            .stations
            .iter()
            .zip(&ys)
            .min_by(|a, b| (a.0.x - x).abs().total_cmp(&(b.0.x - x).abs()))
        {
            let q = Pos2::new(px(s.x), py(y));
            p.line_segment(
                [Pos2::new(q.x, inner.top()), Pos2::new(q.x, inner.bottom())],
                Stroke::new(1.0, faint),
            );
            p.circle_stroke(q, 4.0, Stroke::new(1.2, ink));
            resp.on_hover_text(format!("x = {} mm: {} {unit}", fmt(s.x), fmt_sig(y)));
        }
    }
}

/// A value with about four significant digits.
fn fmt_sig(v: f64) -> String {
    let a = v.abs();
    // Below what any branch shows: a solver's -1e-12 read "-0.0000".
    if a < 5e-5 {
        "0".into()
    } else if a >= 1000.0 {
        format!("{v:.0}")
    } else if a >= 1.0 {
        format!("{v:.2}")
    } else {
        format!("{v:.4}")
    }
}
