//! The spring generators' picture (spec 6.2-design-calculators §3.5, the
//! owner's generator rules of 2026-12-10): the spring drawn to scale as OK
//! builds it (its wire's centre line seen from the side, a torsion spring's
//! arms also along the axis, a Belleville set's section), the sizes that
//! define it clickable to type them in place (the expression field of every
//! number, rule 13). A size that follows from the others is shown greyed and
//! cannot be clicked.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::f64::consts::TAU;
use std::sync::{Mutex, OnceLock};

use super::part_planned::PartDialog;
use super::spring_window::{Build, Which, build_of, which_of};
use super::valuefield::ExprValue;

/// A dimension being edited in place.
#[derive(Clone, Debug)]
struct DimBox {
    label: &'static str,
    at: Pos2,
    unit: &'static str,
    value: f64,
    fresh: u8,
}

fn dim_box() -> &'static Mutex<Option<DimBox>> {
    static D: OnceLock<Mutex<Option<DimBox>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// The picture's height in the window.
const HEIGHT: f32 = 230.0;

/// A dimension: the panel row it edits, its text, where it stands, the unit
/// and the value.
struct Dim {
    label: &'static str,
    text: String,
    at: Pos2,
    unit: &'static str,
    value: f64,
}

/// Draws the picture of a spring panel (nothing for another command) and
/// the dimension being edited.
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let (Some(which), Some(build)) = (which_of(d), build_of(d)) else {
        return;
    };
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let tok = super::theme::tokens();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let ink = ui.visuals().text_color();
    let metal = Color32::from_rgb(230, 170, 60);
    let mut dims: Vec<Dim> = Vec::new();
    let drawn = match &build {
        Build::Belleville(set, s, flip) => {
            belleville(&painter, rect, set, *s, *flip, ink, metal, &mut dims)
        }
        _ => coiled(&painter, rect, which, &build, d, ink, metal, &mut dims),
    };
    if let Err(e) = drawn {
        painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("The spring cannot be drawn: {e}"),
            egui::FontId::proportional(13.0),
            tok.error,
        );
    }
    for dim in dims {
        let editable = !dim.label.is_empty() && super::gear_key::row_later(d, dim.label).is_none();
        let galley = painter.layout_no_wrap(
            dim.text,
            egui::FontId::proportional(12.0),
            if editable {
                ink
            } else {
                ink.gamma_multiply(0.55)
            },
        );
        let r = Rect::from_center_size(dim.at, galley.size()).expand(2.0);
        let id = ui.id().with(("spring_dim", dim.label));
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
        if editable
            && resp.clicked()
            && let Ok(mut b) = dim_box().lock()
        {
            *b = Some(DimBox {
                label: dim.label,
                at: r.left_bottom(),
                unit: dim.unit,
                value: dim.value,
                fresh: 2,
            });
        }
        if editable {
            resp.on_hover_text(super::i18n::tr("Click to type the value"));
        } else {
            resp.on_hover_text(super::i18n::tr(
                "Follows from the other values (shown greyed)",
            ));
        }
    }
    ui.label(
        RichText::new(super::i18n::tr(
            "Drawn to scale; click a dimension to change it",
        ))
        .weak()
        .small(),
    );
    edit_box(d, ui.ctx());
}

/// The wire's centre line of a coiled spring as OK builds it.
fn centre_line(build: &Build) -> Result<(Vec<[f64; 3]>, f64), String> {
    Ok(match build {
        Build::Compression(m) => {
            m.validate()?;
            let p = m.pitch()?;
            let r = m.mean_diameter / 2.0;
            let total = m.total_coils();
            let steps = ((total * 48.0).ceil() as usize).max(8);
            let pts = (0..=steps)
                .map(|k| {
                    let t = total * TAU * k as f64 / steps as f64;
                    [r * t.cos(), r * t.sin(), m.centre_z(t, p)]
                })
                .collect();
            (pts, m.wire)
        }
        Build::Extension(s, x) => {
            s.validate()?;
            (s.centre_line(*x), s.wire)
        }
        Build::Torsion(s, phi) => {
            s.validate()?;
            (s.centre_line(*phi), s.wire)
        }
        Build::Belleville(..) => return Err("not a coiled spring".into()),
    })
}

/// A coiled spring: the side view (axis across), a torsion spring's view
/// along the axis beside it, and its dimensions.
#[allow(clippy::too_many_arguments)]
fn coiled(
    painter: &egui::Painter,
    rect: Rect,
    which: Which,
    build: &Build,
    d: &PartDialog,
    ink: Color32,
    metal: Color32,
    dims: &mut Vec<Dim>,
) -> Result<(), String> {
    let (pts, wire) = centre_line(build)?;
    let side = if which == Which::Torsion {
        Rect::from_min_size(rect.min, Vec2::new(rect.width() * 0.58, rect.height()))
    } else {
        rect
    };
    // The side view: z across, x up.
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for q in &pts {
        for (k, v) in [q[2], q[0]].into_iter().enumerate() {
            lo[k] = lo[k].min(v - wire / 2.0);
            hi[k] = hi[k].max(v + wire / 2.0);
        }
    }
    // Room on the sides, above for the header (d, n) and the hooks' lengths
    // under it, below for the length: a short, wide spring's hook dimensions
    // ran into the header.
    let (margin, top_room, bottom_room) = (34.0, 50.0f32, 48.0f32);
    let sx = (f64::from(side.width()) - 2.0 * margin) / (hi[0] - lo[0]).max(1e-6);
    let sy = f64::from(side.height() - top_room - bottom_room) / (hi[1] - lo[1]).max(1e-6);
    let s = sx.min(sy).max(1e-6);
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let cy = side.top() + top_room + (side.height() - top_room - bottom_room) / 2.0;
    let to = |z: f64, x: f64| -> Pos2 {
        Pos2::new(
            side.center().x + ((z - mid[0]) * s) as f32,
            cy - ((x - mid[1]) * s) as f32,
        )
    };
    let line: Vec<Pos2> = pts.iter().map(|q| to(q[2], q[0])).collect();
    painter.add(egui::Shape::line(
        line,
        Stroke::new(((wire * s) as f32).max(1.2), metal),
    ));
    // The axis.
    painter.line_segment(
        [to(lo[0] - 2.0, 0.0), to(hi[0] + 2.0, 0.0)],
        Stroke::new(0.8, ink.gamma_multiply(0.4)),
    );
    let font = |v: f64| super::spring_window::fmt_num(v);
    let (outer, mean, inner) = super::spring_window::diameters_of(which, d, build);
    let (drow, dval, sym) = super::spring_window::diameter_dim(which, d, (outer, mean, inner));
    // The outer diameter's dimension, upright at the left.
    let xl = side.left() + 14.0;
    let (a, b) = (to(lo[0], dval / 2.0), to(lo[0], -dval / 2.0));
    dim_line(painter, Pos2::new(xl, a.y), Pos2::new(xl, b.y), ink);
    dims.push(Dim {
        label: drow,
        text: format!("{sym}{}", font(dval)),
        at: Pos2::new(xl + 4.0, (a.y + b.y) / 2.0 - 12.0).max(side.min + Vec2::new(24.0, 8.0)),
        unit: " mm",
        value: dval,
    });
    dims.push(Dim {
        label: "Wire Diameter",
        text: format!("d = {}", font(wire)),
        at: Pos2::new(side.left() + 46.0, side.top() + 12.0),
        unit: " mm",
        value: wire,
    });
    let active = n0(d, "Active Coils");
    dims.push(Dim {
        label: "Active Coils",
        text: format!("n = {}", font(active)),
        at: Pos2::new(side.left() + 110.0, side.top() + 12.0),
        unit: "",
        value: active,
    });
    // The length along the axis, under the spring.
    let bottom = to(0.0, lo[1]).y + 10.0;
    let length = |z0: f64, z1: f64, label: &'static str, sym: &str, dims: &mut Vec<Dim>| {
        let (p0, p1) = (
            Pos2::new(to(z0, 0.0).x, bottom),
            Pos2::new(to(z1, 0.0).x, bottom),
        );
        dim_line(painter, p0, p1, ink);
        dims.push(Dim {
            label,
            text: format!("{sym}{}", font(z1 - z0)),
            at: Pos2::new((p0.x + p1.x) / 2.0, bottom + 10.0),
            unit: " mm",
            value: z1 - z0,
        });
    };
    match (which, build) {
        (Which::Compression, Build::Compression(m)) => {
            length(0.0, m.free_length, "Free Length", "L0 = ", dims);
        }
        (Which::Extension, Build::Extension(sp, x)) => {
            // Inside of hook to inside of hook, and each hook's length.
            let l = sp.free_length() + x;
            let (h0, h1) = (sp.hooks[0].added(), sp.hooks[1].added());
            let text = if *x > 1e-9 { "L = " } else { "L0 = " };
            let row = if *x > 1e-9 {
                "Model Length"
            } else {
                "Loose Spring Length"
            };
            length(0.0, l, row, text, dims);
            let top = to(0.0, hi[1]).y - 8.0;
            for (z0, z1, label) in [
                (0.0, h0, "Hook Length Start"),
                (l - h1, l, "Hook Length End"),
            ] {
                if z1 - z0 < 1e-9 {
                    continue;
                }
                let (p0, p1) = (Pos2::new(to(z0, 0.0).x, top), Pos2::new(to(z1, 0.0).x, top));
                dim_line(painter, p0, p1, ink);
                dims.push(Dim {
                    label,
                    text: font(z1 - z0),
                    at: Pos2::new((p0.x + p1.x) / 2.0, top - 9.0),
                    unit: " mm",
                    value: z1 - z0,
                });
            }
        }
        (Which::Torsion, Build::Torsion(sp, phi)) => {
            let l = sp.body_length_at(*phi);
            length(0.0, l, "Loose Spring Length", "L0 = ", dims);
            // The view along the axis: coils and arms, the angle between.
            let end = Rect::from_min_max(Pos2::new(side.right(), rect.top()), rect.max);
            let ext = pts
                .iter()
                .map(|q| q[0].abs().max(q[1].abs()))
                .fold(0.0, f64::max)
                + wire;
            let se = (f64::from(end.width().min(end.height())) / 2.0 - 26.0) / ext.max(1e-6);
            let c = end.center() - Vec2::new(0.0, 6.0);
            let te = |x: f64, y: f64| c + Vec2::new((x * se) as f32, -(y * se) as f32);
            let ring: Vec<Pos2> = pts.iter().map(|q| te(q[0], q[1])).collect();
            painter.add(egui::Shape::line(
                ring,
                Stroke::new(((wire * se) as f32).max(1.2), metal),
            ));
            painter.circle_filled(c, 2.0, ink);
            let angle = n0(d, "Angle Between Spring Arms");
            dims.push(Dim {
                label: "Angle Between Spring Arms",
                text: format!("α = {}°", font(angle)),
                at: Pos2::new(end.center().x, end.bottom() - 14.0),
                unit: "°",
                value: angle,
            });
            for (k, label) in [(0usize, "Arm Length Start"), (1, "Arm Length End")] {
                let v = sp.arms[k].length;
                dims.push(Dim {
                    label,
                    text: format!("{} {}", if k == 0 { "La1 =" } else { "La2 =" }, font(v)),
                    // One above the other in the view's top right corner,
                    // clear of its edge whatever the window's width.
                    at: Pos2::new(end.right() - 42.0, end.top() + 12.0 + 18.0 * k as f32),
                    unit: " mm",
                    value: v,
                });
            }
        }
        _ => {}
    }
    Ok(())
}

/// A Belleville set's section through the axis (both halves), its sizes.
#[allow(clippy::too_many_arguments)]
fn belleville(
    painter: &egui::Painter,
    rect: Rect,
    set: &crate::design::disc_spring::DiscSet,
    s: f64,
    flip: bool,
    ink: Color32,
    metal: Color32,
    dims: &mut Vec<Dim>,
) -> Result<(), String> {
    set.validate(s)?;
    let disc = set.disc;
    let h = disc.cone_height() - s;
    let total = set.height(s);
    let gh = total / set.in_series() as f64;
    // Room above for the diameters, below for the heights.
    let (top_room, bottom_room, side) = (62.0f32, 34.0f32, 40.0f32);
    let sx = f64::from(rect.width() - 2.0 * side) / disc.outer.max(1e-6);
    let sy = f64::from(rect.height() - top_room - bottom_room) / total.max(1e-6);
    let sc = sx.min(sy).max(1e-6);
    let base = Pos2::new(
        rect.center().x,
        rect.top()
            + top_room
            + (rect.height() - top_room - bottom_room) / 2.0
            + (total * sc / 2.0) as f32,
    );
    let to = |r: f64, z: f64| base + Vec2::new((r * sc) as f32, -(z * sc) as f32);
    let sec = disc.section(h);
    for g in 0..set.in_series() {
        let turned = (g % 2 == 1) != flip;
        for j in 0..set.in_parallel() {
            let off = j as f64 * disc.thickness;
            for side in [1.0, -1.0] {
                let poly: Vec<Pos2> = sec
                    .iter()
                    .map(|q| {
                        let z = if turned {
                            g as f64 * gh + gh - (off + q[1])
                        } else {
                            g as f64 * gh + off + q[1]
                        };
                        to(side * q[0], z)
                    })
                    .collect();
                painter.add(egui::Shape::convex_polygon(
                    poly,
                    metal.gamma_multiply(0.85),
                    Stroke::new(1.0, metal),
                ));
            }
        }
    }
    // The axis.
    painter.line_segment(
        [to(0.0, -total * 0.15), to(0.0, total * 1.15)],
        Stroke::new(0.8, ink.gamma_multiply(0.4)),
    );
    let f = super::spring_window::fmt_num;
    for (k, (r, label, sym)) in [
        (disc.outer / 2.0, "Outside Diameter", "De = "),
        (disc.inner / 2.0, "Inside Diameter", "Di = "),
    ]
    .into_iter()
    .enumerate()
    {
        // The text above its line, never on it.
        let y = rect.top() + 14.0 + 26.0 * k as f32;
        let (p0, p1) = (
            Pos2::new(to(-r, 0.0).x, y + 12.0),
            Pos2::new(to(r, 0.0).x, y + 12.0),
        );
        dim_line(painter, p0, p1, ink);
        dims.push(Dim {
            label,
            text: format!("{sym}{}", f(2.0 * r)),
            at: Pos2::new(rect.center().x + 60.0 * (k as f32 * 2.0 - 1.0), y),
            unit: " mm",
            value: 2.0 * r,
        });
    }
    let x = to(disc.outer / 2.0, 0.0).x + 12.0;
    dim_line(
        painter,
        Pos2::new(x, to(0.0, 0.0).y),
        Pos2::new(x, to(0.0, total).y),
        ink,
    );
    let y = rect.bottom() - 14.0;
    for (k, (label, sym, v)) in [
        ("Thickness", "t = ", disc.thickness),
        ("Free Height", "H0 = ", disc.free_height),
        ("", "L = ", total),
    ]
    .into_iter()
    .enumerate()
    {
        dims.push(Dim {
            label,
            text: format!("{sym}{}", f(v)),
            at: Pos2::new(rect.left() + 50.0 + 90.0 * k as f32, y),
            unit: " mm",
            value: v,
        });
    }
    Ok(())
}

fn n0(d: &PartDialog, label: &str) -> f64 {
    d.num(0, label).unwrap_or(0.0)
}

/// A dimension line with arrows between two points.
fn dim_line(painter: &egui::Painter, a: Pos2, b: Pos2, ink: Color32) {
    let st = Stroke::new(1.0, ink.gamma_multiply(0.7));
    painter.line_segment([a, b], st);
    if (b - a).length() < 1.0 {
        return;
    }
    let dir = (b - a).normalized();
    let n = Vec2::new(-dir.y, dir.x);
    for (p, d) in [(a, dir), (b, -dir)] {
        painter.line_segment([p, p + d * 7.0 + n * 3.0], st);
        painter.line_segment([p, p + d * 7.0 - n * 3.0], st);
    }
}

/// The in-place box of the dimension being edited: an expression field;
/// Enter writes the panel's field, Esc or a click elsewhere leaves it.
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
    let area = egui::Area::new(egui::Id::new("spring_dim_edit"))
        .order(egui::Order::Foreground)
        .fixed_pos(e.at)
        .show(ctx, |ui| {
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                let id = ui.next_auto_id();
                let n = super::spring_window::fmt_num(v).chars().count() + e.unit.len();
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
        d.set_num(0, e.label, v);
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
