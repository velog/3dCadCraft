//! The Spur Gears generator's picture (spec 6.2-design-calculators §3.7, the
//! generators' common rows): both gears — or the pinion and its rack — drawn to
//! scale as OK builds them (tooth outlines, pitch and root circles, the rack's
//! reference line), with the dimensions that define them. A click on a
//! dimension opens its value in place (the expression field of every number,
//! rule 13); Enter writes it into the panel's field, so the picture, the
//! panel, the results and the 3D preview follow. A value the Design Guide
//! computes is shown, not editable (its field is greyed too).

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use super::gear_key::{guide_computes, is_spur};
use super::gear_window::{calc_pair, is_rack, rack_off, rack_shape};
use super::part_planned::PartDialog;
use super::valuefield::ExprValue;
use crate::design::gear::tooth_side;
use crate::design::gear_model::rack_in_pinion;
use std::f64::consts::PI;

/// A dimension being edited in place: the panel field's label, where the box
/// stands, its unit and a countdown to focus it once drawn.
#[derive(Clone, Debug)]
pub struct DimBox {
    tab: usize,
    label: &'static str,
    at: Pos2,
    unit: &'static str,
    fresh: u8,
}

/// The picture's height in the window.
const HEIGHT: f32 = 230.0;

/// Draws the picture and the dimension being edited.
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    if !is_spur(d) {
        return;
    }
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let tok = super::theme::tokens();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let Ok((pair, g)) = calc_pair(d) else {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "The gears cannot be laid out: see the Messages",
            egui::FontId::proportional(13.0),
            tok.error,
        );
        return;
    };
    let rack = is_rack(d);
    let shape = rack.then(|| rack_shape(d, &super::gear_key::pair_of(d)));
    let (ra1, ra2) = (g.tip[0] / 2.0, g.tip[1] / 2.0);
    let a = g.center_distance;
    // What must fit: gear 1 at the origin, gear 2 at (a, 0); or the pinion
    // above its rack.
    let (lo, hi) = match &shape {
        Some(s) => {
            let half = (s.length() / 2.0).max(ra1);
            let depth = pair.module * pair.shift[0] + g.pitch[0] / 2.0 - s.back();
            ((-half, -depth), (half, ra1))
        }
        None => ((-ra1, -ra1.max(ra2)), (a + ra2, ra1.max(ra2))),
    };
    let margin = 34.0;
    // A rack's labels stand beside its ends.
    let margin_x = if rack { 64.0 } else { margin };
    let sx = (f64::from(rect.width()) - 2.0 * margin_x) / (hi.0 - lo.0);
    let sy = (f64::from(rect.height()) - 2.0 * margin) / (hi.1 - lo.1);
    let s = sx.min(sy).max(1e-6);
    let mid = ((lo.0 + hi.0) / 2.0, (lo.1 + hi.1) / 2.0);
    let to = |x: f64, y: f64| -> Pos2 {
        Pos2::new(
            rect.center().x + ((x - mid.0) * s) as f32,
            rect.center().y - ((y - mid.1) * s) as f32,
        )
    };
    let ink = ui.visuals().text_color();
    let thin = Stroke::new(1.0, ink.gamma_multiply(0.45));
    let gear_col = [
        Color32::from_rgb(90, 160, 255),
        Color32::from_rgb(100, 200, 120),
    ];
    // The gears' teeth and circles.
    let mut centres = vec![(0usize, (0.0, 0.0), 0.0)];
    if !rack {
        centres.push((1, (a, 0.0), PI + PI / f64::from(pair.teeth[1])));
    }
    for &(i, (cx, cy), turn) in &centres {
        let c = to(cx, cy);
        let r = |x: f64| (x * s) as f32;
        painter.circle_stroke(c, r(g.pitch[i] / 2.0), thin);
        painter.circle_stroke(
            c,
            r(g.root[i] / 2.0),
            Stroke::new(0.6, ink.gamma_multiply(0.3)),
        );
        if let Ok((side, _, _)) = tooth_side(&pair, &g, i, 24) {
            let z = pair.teeth[i] as usize;
            let mut pts = Vec::with_capacity(z * side.len() * 2 + 1);
            for t in 0..z {
                let ct = turn + 2.0 * PI * t as f64 / z as f64;
                for &(rr, psi) in &side {
                    pts.push(to(cx + rr * (ct - psi).cos(), cy + rr * (ct - psi).sin()));
                }
                for &(rr, psi) in side.iter().rev() {
                    pts.push(to(cx + rr * (ct + psi).cos(), cy + rr * (ct + psi).sin()));
                }
            }
            if let Some(&p0) = pts.first() {
                pts.push(p0);
            }
            painter.add(egui::Shape::line(pts, Stroke::new(1.2, gear_col[i])));
        }
        painter.circle_filled(c, 2.0, ink);
    }
    // The rack under the pinion.
    if let Some(sh) = &shape {
        let at = rack_in_pinion(&pair, sh, 0.0);
        let o = at.translation.vector;
        let (m, al) = (pair.module, pair.pressure_angle);
        let (p, ha, hf) = (
            sh.pitch(),
            sh.addendum * m,
            (sh.addendum + sh.clearance) * m,
        );
        let x0 = -sh.length() / 2.0;
        let mut pts = vec![to(o.x + x0, o.y + sh.back()), to(o.x + x0, o.y - hf)];
        for j in 0..sh.teeth {
            let xc = x0 + p * f64::from(j);
            let xn = xc + p;
            for (x, y) in [
                (xc + p / 4.0 - hf * al.tan(), -hf),
                (xc + p / 4.0 + ha * al.tan(), ha),
                (xn - p / 4.0 - ha * al.tan(), ha),
                (xn - p / 4.0 + hf * al.tan(), -hf),
            ] {
                pts.push(to(o.x + x, o.y + y));
            }
        }
        pts.push(to(o.x - x0, o.y - hf));
        pts.push(to(o.x - x0, o.y + sh.back()));
        pts.push(pts[0]);
        painter.add(egui::Shape::line(pts, Stroke::new(1.2, gear_col[1])));
        // Its reference line.
        painter.line_segment(
            [to(o.x + x0 - 2.0, o.y), to(o.x - x0 + 2.0, o.y)],
            Stroke::new(0.8, ink.gamma_multiply(0.5)),
        );
    }
    // The dimensions: click one to edit it.
    let mut dims: Vec<(&'static str, String, Pos2, &'static str)> = Vec::new();
    let top = rect.top() + 12.0;
    dims.push((
        "Module",
        format!("m = {}", fmt(pair.module)),
        Pos2::new(rect.left() + 40.0, top),
        " mm",
    ));
    // Inside the gear when it is large enough on screen, else in the corner.
    let (z1_at, b1_at) = if ra1 * s > 30.0 {
        (
            to(0.0, 0.0) + Vec2::new(0.0, -14.0),
            to(0.0, 0.0) + Vec2::new(0.0, 14.0),
        )
    } else {
        (
            Pos2::new(rect.left() + 40.0, top + 18.0),
            Pos2::new(rect.left() + 40.0, top + 36.0),
        )
    };
    dims.push((
        "Number of Teeth 1",
        format!("z1 = {}", pair.teeth[0]),
        z1_at,
        "",
    ));
    dims.push((
        "Facewidth 1",
        format!("b1 = {}", fmt(pair.face[0])),
        b1_at,
        " mm",
    ));
    if let Some(sh) = &shape {
        let at = rack_in_pinion(&pair, sh, 0.0).translation.vector;
        let y = at.y + sh.back();
        dims.push((
            "Rack Length",
            format!("L = {}", fmt(sh.length())),
            to(at.x, y) + Vec2::new(0.0, 12.0),
            " mm",
        ));
        dims.push((
            "Rack Height",
            format!("H = {}", fmt(sh.height)),
            to(at.x + sh.length() / 2.0, at.y) + Vec2::new(32.0, 0.0),
            " mm",
        ));
        // The face width does not show in this view: in the corner.
        dims.push((
            "Facewidth 2",
            format!("b2 = {}", fmt(sh.face)),
            Pos2::new(rect.right() - 50.0, top),
            " mm",
        ));
        // Axis to reference line: a vertical dimension beside the pinion.
        let x = -ra1 - 3.0 / s;
        let (p0, p1) = (to(x, 0.0), to(x, at.y));
        dim_line(&painter, p0, p1, ink);
        dims.push((
            "Center Distance",
            format!("a = {}", fmt(-at.y)),
            Pos2::new(p0.x - 34.0, (p0.y + p1.y) / 2.0),
            " mm",
        ));
    } else {
        dims.push((
            "Number of Teeth 2",
            format!("z2 = {}", pair.teeth[1]),
            to(a, 0.0) + Vec2::new(0.0, -14.0),
            "",
        ));
        dims.push((
            "Facewidth 2",
            format!("b2 = {}", fmt(pair.face[1])),
            to(a, 0.0) + Vec2::new(0.0, 14.0),
            " mm",
        ));
        let y = -ra1.max(ra2) - 2.0 / s;
        let (p0, p1) = (to(0.0, y), to(a, y));
        dim_line(&painter, p0, p1, ink);
        dims.push((
            "Center Distance",
            format!("a = {}", fmt(a)),
            Pos2::new((p0.x + p1.x) / 2.0, p0.y + 10.0),
            " mm",
        ));
        dims.push((
            "",
            format!("Ø{} / Ø{}", fmt(g.tip[0]), fmt(g.tip[1])),
            Pos2::new(rect.right() - 70.0, top),
            "",
        ));
    }
    let dims = dims
        .into_iter()
        .map(|(label, text, at, unit)| Dim {
            tab: 0,
            label,
            text,
            at,
            unit,
            editable: !label.is_empty()
                && !guide_computes(d, 0, label)
                && rack_off(d, label).is_none(),
            why: "Computed by the Design Guide (or by the pinion for a rack)",
        })
        .collect();
    draw_dims(d, ui, &painter, dims);
    ui.label(
        RichText::new(super::i18n::tr(
            "Drawn to scale; click a dimension to change it",
        ))
        .weak()
        .small(),
    );
    edit_box(d, ui.ctx());
}

/// A dimension of a generator's picture: the panel field (tab, label) it
/// edits, its text, where it stands, its unit, and whether a click edits it
/// (else `why` on hover).
pub(super) struct Dim {
    pub tab: usize,
    pub label: &'static str,
    pub text: String,
    pub at: Pos2,
    pub unit: &'static str,
    pub editable: bool,
    pub why: &'static str,
}

/// Draws `dims` (a click on an editable one opens its value in place) and
/// the box of the one being edited.
pub(super) fn draw_dims(
    d: &mut PartDialog,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    dims: Vec<Dim>,
) {
    let tok = super::theme::tokens();
    let ink = ui.visuals().text_color();
    for Dim {
        tab,
        label,
        text,
        at,
        unit,
        editable,
        why,
    } in dims
    {
        let editable = editable && !label.is_empty();
        let galley = painter.layout_no_wrap(
            text,
            egui::FontId::proportional(12.0),
            if editable {
                ink
            } else {
                ink.gamma_multiply(0.55)
            },
        );
        let r = Rect::from_center_size(at, galley.size()).expand(2.0);
        let id = ui.id().with(("gear_dim", tab, label));
        let resp = ui.interact(
            r,
            id,
            if editable {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        if resp.hovered() && editable {
            painter.rect_stroke(
                r,
                2.0,
                Stroke::new(1.0, tok.accent),
                egui::StrokeKind::Outside,
            );
        }
        painter.galley(r.min + Vec2::splat(2.0), galley, ink);
        if editable && resp.clicked() {
            d.gear.dim = Some(DimBox {
                tab,
                label,
                at: r.left_bottom(),
                unit,
                fresh: 2,
            });
        }
        if editable {
            resp.on_hover_text(super::i18n::tr("Click to type the value"));
        } else if !label.is_empty() && !why.is_empty() {
            resp.on_hover_text(why);
        }
    }
}

/// The picture's frame: a rectangle `height` high across the pane, filled;
/// its painter.
pub(super) fn frame(ui: &mut egui::Ui, height: f32) -> (Rect, egui::Painter) {
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    (rect, painter)
}

/// The note under a picture and the in-place box.
pub(super) fn finish(d: &mut PartDialog, ui: &mut egui::Ui) {
    ui.label(
        RichText::new(super::i18n::tr(
            "Drawn to scale; click a dimension to change it",
        ))
        .weak()
        .small(),
    );
    edit_box(d, ui.ctx());
}

/// A dimension line with arrows between two points.
pub(super) fn dim_line(painter: &egui::Painter, a: Pos2, b: Pos2, ink: Color32) {
    let st = Stroke::new(1.0, ink.gamma_multiply(0.7));
    painter.line_segment([a, b], st);
    let dir = (b - a).normalized();
    let n = Vec2::new(-dir.y, dir.x);
    for (p, d) in [(a, dir), (b, -dir)] {
        painter.line_segment([p, p + d * 7.0 + n * 3.0], st);
        painter.line_segment([p, p + d * 7.0 - n * 3.0], st);
    }
}

/// A number without trailing zeros (at most 3 decimals).
pub(super) fn fmt(v: f64) -> String {
    let t = format!("{v:.3}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    t.to_owned()
}

/// The in-place box of the dimension being edited: an expression field;
/// Enter writes the panel's field, Esc or a click elsewhere leaves it.
fn edit_box(d: &mut PartDialog, ctx: &egui::Context) {
    let Some(mut e) = d.gear.dim.clone() else {
        return;
    };
    let fresh = e.fresh;
    if fresh > 0 {
        ctx.request_repaint();
    }
    let mut v = d.num(e.tab, e.label).unwrap_or(0.0);
    let before = v;
    let mut done = false;
    let area = egui::Area::new(egui::Id::new("gear_dim_edit"))
        .order(egui::Order::Foreground)
        .fixed_pos(e.at)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let id = ui.next_auto_id();
                let n = fmt(v).chars().count() + e.unit.len();
                let r = ui.add(ExprValue::new(&mut v).suffix(e.unit));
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
        d.set_num(e.tab, e.label, v);
    }
    let esc = ctx.input(|i| i.key_pressed(egui::Key::Escape));
    let away = fresh == 0
        && ctx.input(|i| i.pointer.any_pressed())
        && ctx
            .pointer_interact_pos()
            .is_some_and(|q| !area.response.rect.contains(q));
    d.gear.dim = (!(done || esc || away)).then_some(e);
}
