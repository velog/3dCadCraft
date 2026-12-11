//! The cam generators' picture and live preview (spec
//! 6.2-design-calculators §3.9, the owner's generator rules of 2026-12-10):
//! the cam drawn to scale as OK builds it (a disc's profile with its base
//! circle, bore and the follower at the start; a linear cam's bar; a
//! cylindrical cam's groove on the developed cylinder) beside the
//! follower's displacement diagram, its sizes clickable to type them in
//! place (the expression field of every number, rule 13), and the parts
//! built on a worker and shown see-through in the assembly where OK puts
//! them. Both follow the panel's values as they change; a picked shaft
//! proposes the bore.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex, OnceLock};

use super::cam_window::{
    AnyCam, Which, build_parts, cam_of, follower_place, follower_shape, which_of,
};
use super::part_planned::PartDialog;
use super::valuefield::ExprValue;
use crate::design::cam::{Follower, Law};
use crate::kernel::Point3;
use crate::part::PartDocument;

/// A dimension being edited in place: the panel field's label, where the
/// box stands, its unit, the value shown and a countdown to focus it.
#[derive(Clone, Debug)]
struct DimBox {
    label: String,
    at: Pos2,
    unit: &'static str,
    value: f64,
    fresh: u8,
}

type Built = (AnyCam, Result<Vec<Arc<PartDocument>>, String>);

/// The preview job's state, shared with its worker thread.
#[derive(Default)]
struct Preview {
    running: Option<String>,
    done: Option<(String, Built)>,
    rev: u64,
    scene: String,
    shown: bool,
    framed: u64,
    /// The picks the bore was last proposed from.
    picks: String,
}

fn preview() -> &'static Mutex<Preview> {
    static P: OnceLock<Mutex<Preview>> = OnceLock::new();
    P.get_or_init(Default::default)
}

fn dim_box() -> &'static Mutex<Option<DimBox>> {
    static D: OnceLock<Mutex<Option<DimBox>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// The picture's height in the window.
pub(super) const HEIGHT: f32 = 250.0;

/// A number without trailing zeros (at most 2 decimals).
pub(super) fn fmt(v: f64) -> String {
    let t = format!("{v:.2}");
    t.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A clickable dimension: the row it edits, its text, where, unit, value.
pub(super) type Dim = (String, String, Pos2, &'static str, f64);

/// A mapping of a model box onto a part of the picture (y up).
pub(super) struct Map {
    rect: Rect,
    pub(super) s: f64,
    mid: [f64; 2],
}

impl Map {
    pub(super) fn new(rect: Rect, lo: [f64; 2], hi: [f64; 2], margin: f32) -> Map {
        let sx = f64::from(rect.width() - 2.0 * margin) / (hi[0] - lo[0]).max(1e-6);
        let sy = f64::from(rect.height() - 2.0 * margin) / (hi[1] - lo[1]).max(1e-6);
        Map {
            rect,
            s: sx.min(sy).max(1e-9),
            mid: [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0],
        }
    }
    pub(super) fn to(&self, x: f64, y: f64) -> Pos2 {
        Pos2::new(
            self.rect.center().x + ((x - self.mid[0]) * self.s) as f32,
            self.rect.center().y - ((y - self.mid[1]) * self.s) as f32,
        )
    }
}

fn bounds(pts: impl Iterator<Item = [f64; 2]>) -> ([f64; 2], [f64; 2]) {
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for p in pts {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

pub(super) fn circle(painter: &egui::Painter, m: &Map, c: [f64; 2], r: f64, st: Stroke) {
    painter.circle_stroke(m.to(c[0], c[1]), (r * m.s) as f32, st);
}

/// Draws the picture of panel `d` (nothing for another command) and the
/// dimension being edited.
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let Some(which) = which_of(d) else {
        return;
    };
    let width = ui.available_width().max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let tok = super::theme::tokens();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let cam = match cam_of(which, d) {
        Ok(c) => c,
        Err(e) => {
            error_text(
                &painter,
                rect,
                &format!("The cam cannot be laid out: {e}"),
                tok.error,
            );
            edit_box(d, ui.ctx());
            return;
        }
    };
    let ink = ui.visuals().text_color();
    let faint = ink.gamma_multiply(0.45);
    let blue = Color32::from_rgb(90, 160, 255);
    let amber = Color32::from_rgb(230, 170, 60);
    let split = rect.left() + rect.width() * if which == Which::Disc { 0.42 } else { 0.5 };
    let left = Rect::from_min_max(rect.min, Pos2::new(split, rect.bottom() - 14.0));
    let right = Rect::from_min_max(
        Pos2::new(split, rect.top()),
        Pos2::new(rect.right(), rect.bottom() - 14.0),
    );
    let mut dims: Vec<Dim> = Vec::new();
    let pts = cam.points(720);
    // ---- the cam to scale ----
    match &cam {
        AnyCam::Disc(c, _, bore) => {
            let f = c.follower;
            let reach = pts
                .iter()
                .map(|p| {
                    p.contact[0]
                        .hypot(p.contact[1])
                        .max(p.pitch[0].hypot(p.pitch[1]) + f.radius())
                })
                .fold(0.0, f64::max);
            let top = pts[0].pitch[1] + f.radius() + 12.0;
            let m = Map::new(left, [-reach, -reach], [reach, top.max(reach)], 18.0);
            let profile: Vec<Pos2> = pts
                .iter()
                .map(|p| m.to(p.contact[0], p.contact[1]))
                .collect();
            painter.add(egui::Shape::closed_line(profile, Stroke::new(1.6, blue)));
            circle(&painter, &m, [0.0, 0.0], c.base, Stroke::new(0.8, faint));
            if *bore > 0.0 {
                circle(&painter, &m, [0.0, 0.0], bore / 2.0, Stroke::new(1.0, blue));
            }
            painter.circle_filled(m.to(0.0, 0.0), 2.0, ink);
            // The follower at the start.
            let p = pts[0].pitch;
            match f {
                Follower::Roller { r } => circle(&painter, &m, p, r, Stroke::new(1.4, amber)),
                Follower::Flat => {
                    let w = d.num(0, "Face Width").unwrap_or(40.0) / 2.0;
                    painter.line_segment([m.to(-w, p[1]), m.to(w, p[1])], Stroke::new(1.8, amber));
                }
                Follower::Knife => {
                    painter.circle_filled(m.to(p[0], p[1]), 3.0, amber);
                }
            }
            painter.line_segment(
                [m.to(p[0], p[1] + f.radius()), m.to(p[0], top)],
                Stroke::new(1.4, amber),
            );
            dims.push((
                "Base Radius".into(),
                format!("rb = {}", fmt(c.base)),
                m.to(0.0, -c.base) + Vec2::new(0.0, 8.0),
                " mm",
                c.base,
            ));
            if *bore > 0.0 {
                dims.push((
                    "Bore".into(),
                    format!("Ø{}", fmt(*bore)),
                    m.to(0.0, 0.0) + Vec2::new(0.0, 10.0),
                    " mm",
                    *bore,
                ));
            }
            if let Follower::Roller { r } = f {
                dims.push((
                    "Roller Radius".into(),
                    format!("rr = {}", fmt(r)),
                    m.to(p[0] + r, p[1]) + Vec2::new(28.0, 0.0),
                    " mm",
                    r,
                ));
            }
        }
        AnyCam::Linear(c, _) => {
            let f = c.follower;
            let len = c.motion.total();
            let (lo, hi) = bounds(
                pts.iter()
                    .map(|p| p.contact)
                    .chain([[0.0, 0.0], [len, 0.0]]),
            );
            let top = hi[1] + 2.0 * f.radius() + 10.0;
            let m = Map::new(left, [lo[0].min(0.0), 0.0], [hi[0].max(len), top], 16.0);
            let mut edge: Vec<Pos2> = pts
                .iter()
                .map(|p| m.to(p.contact[0], p.contact[1]))
                .collect();
            edge.push(m.to(len, 0.0));
            edge.insert(0, m.to(0.0, 0.0));
            painter.add(egui::Shape::closed_line(edge, Stroke::new(1.6, blue)));
            let x0 = c.motion.segments.first().map_or(0.0, |s| s.span / 2.0);
            let p = c.point(x0).pitch;
            if let Follower::Roller { r } = f {
                circle(&painter, &m, p, r, Stroke::new(1.4, amber));
            }
            painter.line_segment(
                [m.to(p[0], p[1] + f.radius()), m.to(p[0], top)],
                Stroke::new(1.4, amber),
            );
            dims.push((
                "Base Height".into(),
                format!("hb = {}", fmt(c.base)),
                m.to(0.0, c.base / 2.0) + Vec2::new(34.0, 0.0),
                " mm",
                c.base,
            ));
        }
        AnyCam::Cylindrical(c, _) => {
            // The developed outer surface: x along the circumference.
            let u = 2.0 * std::f64::consts::PI * c.radius;
            let m = Map::new(left, [0.0, 0.0], [u, c.length], 16.0);
            painter.rect_stroke(
                Rect::from_two_pos(m.to(0.0, 0.0), m.to(u, c.length)),
                0.0,
                Stroke::new(1.2, blue),
                egui::StrokeKind::Middle,
            );
            for side in [-1.0, 0.0, 1.0] {
                let line: Vec<Pos2> = (0..=240)
                    .map(|i| {
                        let t = 2.0 * std::f64::consts::PI * i as f64 / 240.0;
                        let s = c.motion.at(t, true).s;
                        m.to(t * c.radius, c.start + s + side * c.roller)
                    })
                    .collect();
                let st = if side == 0.0 {
                    Stroke::new(0.8, faint)
                } else {
                    Stroke::new(1.4, blue)
                };
                painter.add(egui::Shape::line(line, st));
            }
            circle(
                &painter,
                &m,
                [0.0, c.start + c.motion.at(0.0, true).s],
                c.roller,
                Stroke::new(1.4, amber),
            );
            dims.push((
                "Cylinder Length".into(),
                format!("L = {}", fmt(c.length)),
                m.to(u, c.length / 2.0) + Vec2::new(-24.0, 0.0),
                " mm",
                c.length,
            ));
            dims.push((
                "Cylinder Radius".into(),
                format!("R = {}", fmt(c.radius)),
                m.to(u / 2.0, 0.0) + Vec2::new(0.0, 8.0),
                " mm",
                c.radius,
            ));
            dims.push((
                "Groove Start".into(),
                format!("z0 = {}", fmt(c.start)),
                m.to(0.0, c.start) + Vec2::new(22.0, -10.0),
                " mm",
                c.start,
            ));
        }
    }
    // ---- the displacement diagram ----
    let motion = cam.motion().clone();
    let total = motion.total().max(1e-9);
    let (s_lo, s_hi) = motion.range();
    let diag = right.shrink2(Vec2::new(12.0, 0.0));
    let mapx = |x: f64| diag.left() + (x / total) as f32 * diag.width();
    let span_h = (s_hi - s_lo).max(1e-6);
    let mapy =
        |s: f64| diag.bottom() - 30.0 - ((s - s_lo) / span_h) as f32 * (diag.height() - 62.0);
    painter.line_segment(
        [
            Pos2::new(diag.left(), mapy(s_lo)),
            Pos2::new(diag.right(), mapy(s_lo)),
        ],
        Stroke::new(0.8, faint),
    );
    let closed = which != Which::Linear;
    let curve: Vec<Pos2> = (0..=400)
        .map(|i| {
            let x = total * i as f64 / 400.0;
            Pos2::new(mapx(x), mapy(motion.at(x.min(total - 1e-9), closed).s))
        })
        .collect();
    painter.add(egui::Shape::line(curve, Stroke::new(1.6, amber)));
    let linear = which == Which::Linear;
    let word = if linear { "Length" } else { "Angle" };
    let mut x = 0.0;
    for (k, seg) in motion.segments.iter().enumerate() {
        let (a, b) = (mapx(x), mapx(x + seg.span));
        painter.line_segment(
            [
                Pos2::new(b, diag.top() + 16.0),
                Pos2::new(b, diag.bottom() - 22.0),
            ],
            Stroke::new(0.6, faint),
        );
        let shown = if linear {
            seg.span
        } else {
            seg.span.to_degrees()
        };
        dims.push((
            format!("Segment {} {word}", k + 1),
            if linear {
                fmt(shown)
            } else {
                format!("{}°", fmt(shown))
            },
            Pos2::new((a + b) / 2.0, diag.bottom() - 12.0),
            if linear { " mm" } else { "°" },
            shown,
        ));
        if seg.law != Law::Dwell {
            let s_mid = motion.at(x + seg.span * 0.5, closed).s;
            dims.push((
                format!("Segment {} Lift", k + 1),
                format!("{}{}", if seg.lift > 0.0 { "+" } else { "" }, fmt(seg.lift)),
                Pos2::new((a + b) / 2.0, mapy(s_mid) - 12.0),
                " mm",
                seg.lift,
            ));
        }
        painter.text(
            Pos2::new((a + b) / 2.0, diag.top() + 8.0),
            egui::Align2::CENTER_CENTER,
            short_law(seg.law),
            egui::FontId::proportional(10.0),
            faint,
        );
        x += seg.span;
    }
    dims_ui(d, ui, &painter, dims);
}

/// A message across the middle of `rect`, wrapped to its width.
pub(super) fn error_text(painter: &egui::Painter, rect: Rect, text: &str, color: Color32) {
    let galley = painter.layout(
        text.to_owned(),
        egui::FontId::proportional(13.0),
        color,
        rect.width() - 24.0,
    );
    let at = rect.center() - galley.size() / 2.0;
    painter.galley(at, galley, color);
}

/// Draws `dims` as clickable texts (a click opens the in-place box that
/// edits the panel row of the same label), the note under the picture and
/// the box being edited.
pub(super) fn dims_ui(
    d: &mut PartDialog,
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    dims: Vec<Dim>,
) {
    let tok = super::theme::tokens();
    let ink = ui.visuals().text_color();
    for (label, text, at, unit, value) in dims {
        let galley = painter.layout_no_wrap(text, egui::FontId::proportional(12.0), ink);
        let r = Rect::from_center_size(at, galley.size()).expand(2.0);
        let resp = ui.interact(r, ui.id().with(("cam_dim", &label)), Sense::click());
        if resp.hovered() {
            painter.rect_stroke(
                r,
                2.0,
                Stroke::new(1.0, tok.accent),
                egui::StrokeKind::Outside,
            );
        }
        painter.galley(r.min + Vec2::splat(2.0), galley, ink);
        if resp.clicked()
            && let Ok(mut b) = dim_box().lock()
        {
            *b = Some(DimBox {
                label,
                at: r.left_bottom(),
                unit,
                value,
                fresh: 2,
            });
        }
        resp.on_hover_text(super::i18n::tr("Click to type the value"));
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

fn short_law(l: Law) -> &'static str {
    match l {
        Law::Dwell => "Dwell",
        Law::Uniform => "Uniform",
        Law::Harmonic => "Harmonic",
        Law::Cycloidal => "Cycloidal",
        Law::Parabolic => "Parabolic",
        Law::Polynomial => "3-4-5",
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
    let area = egui::Area::new(egui::Id::new("cam_dim_edit"))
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
        d.set_num(0, &e.label, v);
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

impl super::CadCraftApp {
    /// Once a frame in an assembly while a cam panel is open: a newly
    /// picked shaft proposes the bore, the preview is built on a worker when
    /// the cam changed and the scene rebuilt when what it shows changed. The
    /// preview goes when the panel closes.
    pub(super) fn cam_follow(&mut self, ctx: &egui::Context) {
        let Some(which) = self.part_planned.as_ref().and_then(which_of) else {
            self.cam_preview_off();
            return;
        };
        // A picked shaft: its diameter is the bore (once per new pick).
        let picks = self
            .part_planned
            .as_ref()
            .map(|d| format!("{:?}", d.ref_of("cyl")))
            .unwrap_or_default();
        let fresh = preview().lock().is_ok_and(|s| s.picks != picks);
        if fresh {
            if let Ok(mut s) = preview().lock() {
                s.picks = picks;
            }
            let bore = self
                .part_planned
                .as_ref()
                .filter(|d| d.ref_of("cyl").is_some())
                .and_then(|d| self.axis_placement(d, "cyl", "", false).ok())
                .and_then(|(_, r)| r);
            if let (Some(r), Some(d)) = (bore, self.part_planned.as_mut()) {
                d.set_num(0, "Bore", 2.0 * r);
            }
        }
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let (Ok(cam), Ok((frame, _))) = (cam_of(which, d), self.cam_frame(d)) else {
            return;
        };
        let shape = follower_shape(which, d, &cam);
        let key = format!("{cam:?}{shape:?}");
        let Ok(mut slot) = preview().lock() else {
            return;
        };
        slot.shown = true;
        let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && slot.running.is_none() {
            slot.running = Some(key.clone());
            let c = cam.clone();
            std::thread::spawn(move || {
                let built = build_parts(&c, &shape).map(|v| v.into_iter().map(Arc::new).collect());
                if let Ok(mut slot) = preview().lock() {
                    slot.running = None;
                    slot.done = Some((key, (c, built)));
                    slot.rev += 1;
                }
            });
        }
        // A larger cam than the view shows: zoom out to it (never in).
        if slot.framed != slot.rev
            && let Some((_, (built, Ok(parts)))) = slot.done.as_ref()
        {
            let place = frame * follower_place(built);
            let mut lo = Point3::new(f64::MAX, f64::MAX, f64::MAX);
            let mut hi = Point3::new(f64::MIN, f64::MIN, f64::MIN);
            for (part, at) in parts.iter().zip([frame, place]) {
                if let Some((a, b)) = part_box(part) {
                    for q in corners(a, b) {
                        let q = at * q;
                        lo = lo.inf(&q);
                        hi = hi.sup(&q);
                    }
                }
            }
            slot.framed = slot.rev;
            if lo.x <= hi.x && self.camera.zoom_out_to(lo, hi, self.viewport_rect, 24.0) {
                self.scene_dirty = true;
            }
        }
        let scene = format!("{}|{:?}", slot.rev, frame.to_homogeneous());
        if slot.scene != scene {
            slot.scene = scene;
            self.scene_dirty = true;
        }
        if slot.running.is_some() {
            ctx.request_repaint_after(std::time::Duration::from_millis(60));
        }
    }

    fn cam_preview_off(&mut self) {
        if let Ok(mut slot) = preview().lock()
            && slot.shown
        {
            slot.shown = false;
            slot.scene.clear();
            slot.picks.clear();
            self.scene_dirty = true;
        }
    }

    /// The preview in the scene: the last built cam (blue) and follower
    /// (amber), see-through, where OK puts them.
    pub(super) fn cam_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| which_of(d).is_some()) else {
            return;
        };
        let Ok((frame, _)) = self.cam_frame(d) else {
            return;
        };
        let Ok(slot) = preview().lock() else {
            return;
        };
        let Some((_, (cam, Ok(parts)))) = slot.done.as_ref() else {
            return;
        };
        let places = [frame, frame * follower_place(cam)];
        let tints = [[0.35, 0.65, 1.0], [0.95, 0.7, 0.3]];
        for ((part, place), tint) in parts.iter().zip(places).zip(tints) {
            super::material::add_part_meshes_seen(g, part, Some(&place), Some(tint), Some(0.55));
        }
    }

    /// The preview's state for the messages strip.
    pub(super) fn cam_preview_state() -> Option<String> {
        let s = preview().lock().ok()?;
        if s.running.is_some() {
            return Some("Preview: building...".into());
        }
        match &s.done {
            Some((_, (_, Err(e)))) => Some(format!("Preview: {e}")),
            _ => None,
        }
    }
}

/// A part's box.
fn part_box(part: &PartDocument) -> Option<(Point3, Point3)> {
    part.body.bounding_box()
}

fn corners(a: Point3, b: Point3) -> [Point3; 8] {
    let p = |i: usize| {
        Point3::new(
            if i & 1 == 0 { a.x } else { b.x },
            if i & 2 == 0 { a.y } else { b.y },
            if i & 4 == 0 { a.z } else { b.z },
        )
    };
    [p(0), p(1), p(2), p(3), p(4), p(5), p(6), p(7)]
}
