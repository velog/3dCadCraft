//! The pin generators' picture and live preview (spec
//! 6.2-design-calculators §3.10, the owner's generator rules of 2026-12-10):
//! the joint drawn to scale (a clevis pin through the fork and the rod seen
//! from the side; a secure or radial pin in the section of shaft and hub),
//! its sizes clickable to type them in place, and the pin built on a worker
//! and shown see-through where OK puts it.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex, OnceLock};

use super::cam_picture::{Dim, HEIGHT, Map, dims_ui, error_text, fmt};
use super::part_planned::PartDialog;
use super::pin_window::{joint_of, which_of};
use crate::design::pin::{PinJoint, PinKind, clevis_proportions, pin_part};
use crate::part::PartDocument;

/// The preview job's state, shared with its worker thread.
#[derive(Default)]
struct Preview {
    running: Option<String>,
    done: Option<(String, Result<Arc<PartDocument>, String>)>,
    rev: u64,
    scene: String,
    shown: bool,
}

fn preview() -> &'static Mutex<Preview> {
    static P: OnceLock<Mutex<Preview>> = OnceLock::new();
    P.get_or_init(Default::default)
}

/// A filled rectangle with an outline, model coordinates.
fn block(p: &egui::Painter, m: &Map, lo: [f64; 2], hi: [f64; 2], fill: Color32, st: Stroke) {
    let r = Rect::from_two_pos(m.to(lo[0], lo[1]), m.to(hi[0], hi[1]));
    p.rect_filled(r, 0.0, fill);
    p.rect_stroke(r, 0.0, st, egui::StrokeKind::Middle);
}

/// Draws the picture of a pin panel `d` (nothing for another command).
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let Some(kind) = which_of(d) else {
        return;
    };
    let width = ui.available_width().max(260.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let j = joint_of(kind, d);
    if let Err(e) = j.validate() {
        error_text(
            &painter,
            rect,
            &format!("The joint cannot be laid out: {e}"),
            super::theme::tokens().error,
        );
        dims_ui(d, ui, &painter, Vec::new());
        return;
    }
    let ink = ui.visuals().text_color();
    let faint = ink.gamma_multiply(0.45);
    let part_fill = ink.gamma_multiply(0.12);
    let pin_fill = Color32::from_rgba_unmultiplied(230, 170, 60, 90);
    let amber = Color32::from_rgb(230, 170, 60);
    let area = rect.shrink2(Vec2::new(8.0, 10.0));
    let mut dims: Vec<Dim> = Vec::new();
    let r = j.d / 2.0;
    match kind {
        PinKind::Clevis => clevis(
            &painter,
            area,
            &j,
            &mut dims,
            (faint, part_fill, pin_fill, amber),
        ),
        PinKind::Secure | PinKind::Radial => {
            let (rs, rh) = (j.shaft / 2.0, j.hub / 2.0);
            let m = Map::new(area, [-rh, -rh], [rh, rh], 26.0);
            painter.circle(
                m.to(0.0, 0.0),
                (rh * m.s) as f32,
                part_fill,
                Stroke::new(1.0, faint),
            );
            painter.circle(
                m.to(0.0, 0.0),
                (rs * m.s) as f32,
                part_fill.gamma_multiply(1.6),
                Stroke::new(1.0, faint),
            );
            let (lo, hi) = if kind == PinKind::Secure {
                ([-rh, -r], [rh, r])
            } else {
                ([-r, rs - j.depth], [r, rh])
            };
            block(&painter, &m, lo, hi, pin_fill, Stroke::new(1.4, amber));
            painter.circle_filled(m.to(0.0, 0.0), 2.0, ink);
            dims.push((
                "Shaft Diameter".into(),
                format!("Ø{}", fmt(j.shaft)),
                m.to(-rs * 0.45, -rs * 0.5),
                " mm",
                j.shaft,
            ));
            dims.push((
                "Hub Diameter".into(),
                format!("Ø{}", fmt(j.hub)),
                m.to(-(rs + rh) * 0.5 * 0.7, -(rs + rh) * 0.5 * 0.7),
                " mm",
                j.hub,
            ));
            if kind == PinKind::Secure {
                dims.push((
                    "Pin Diameter".into(),
                    format!("Ø{}", fmt(j.d)),
                    m.to(rh, r) + Vec2::new(18.0, -10.0),
                    " mm",
                    j.d,
                ));
            } else {
                dims.push((
                    "Pin Diameter".into(),
                    format!("Ø{}", fmt(j.d)),
                    m.to(r, rh) + Vec2::new(24.0, -6.0),
                    " mm",
                    j.d,
                ));
                dims.push((
                    "Depth in Shaft".into(),
                    format!("t = {}", fmt(j.depth)),
                    m.to(r, rs - j.depth / 2.0) + Vec2::new(30.0, 0.0),
                    " mm",
                    j.depth,
                ));
            }
        }
    }
    dims_ui(d, ui, &painter, dims);
}

/// A clevis joint from the side: the pin along x from its head, the fork's
/// halves and the rod between them.
fn clevis(
    painter: &egui::Painter,
    area: Rect,
    j: &PinJoint,
    dims: &mut Vec<Dim>,
    (faint, part_fill, pin_fill, amber): (Color32, Color32, Color32, Color32),
) {
    let (dk, k, dp, e) = clevis_proportions(j.d);
    let (r, l, a, b) = (j.d / 2.0, j.length, j.rod, j.fork);
    let reach = 2.6 * j.d.max(dk / 2.0);
    let side = 1.9 * j.d.max(dk / 2.0);
    let m = Map::new(area, [-k - 2.0, -reach], [l + 2.0, reach], 22.0);
    let st = Stroke::new(1.0, faint);
    // Fork halves (open upwards) and the rod between them (downwards).
    block(painter, &m, [0.0, -1.4 * j.d], [b, side], part_fill, st);
    block(
        painter,
        &m,
        [b + a, -1.4 * j.d],
        [2.0 * b + a, side],
        part_fill,
        st,
    );
    block(
        painter,
        &m,
        [b, -side],
        [b + a, 1.4 * j.d],
        part_fill.gamma_multiply(1.6),
        st,
    );
    // The pin, its head and the split pin's hole.
    let pst = Stroke::new(1.4, amber);
    block(painter, &m, [0.0, -r], [l, r], pin_fill, pst);
    block(painter, &m, [-k, -dk / 2.0], [0.0, dk / 2.0], pin_fill, pst);
    let x = l - e;
    block(
        painter,
        &m,
        [x - dp / 2.0, -r],
        [x + dp / 2.0, r],
        Color32::TRANSPARENT,
        pst,
    );
    let (x0, x1, y) = (
        m.to(0.0, 0.0).x,
        m.to(l, 0.0).x,
        m.to(0.0, -(side + reach) / 2.0).y,
    );
    painter.line_segment(
        [Pos2::new(x0, y), Pos2::new(x1, y)],
        Stroke::new(0.8, faint),
    );
    for x in [x0, x1] {
        painter.line_segment(
            [Pos2::new(x, y - 4.0), Pos2::new(x, y + 4.0)],
            Stroke::new(0.8, faint),
        );
    }
    dims.push((
        "Pin Length".into(),
        format!("L = {}", fmt(l)),
        Pos2::new((x0 + x1) / 2.0, y + 9.0),
        " mm",
        l,
    ));
    dims.push((
        "Pin Diameter".into(),
        format!("Ø{}", fmt(j.d)),
        m.to(l, r) + Vec2::new(-14.0, -12.0),
        " mm",
        j.d,
    ));
    dims.push((
        "Rod Width".into(),
        format!("a = {}", fmt(a)),
        m.to(b + a / 2.0, -(side + r) / 2.0),
        " mm",
        a,
    ));
    dims.push((
        "Fork Width".into(),
        format!("b = {}", fmt(b)),
        m.to(b / 2.0, side) + Vec2::new(0.0, -9.0),
        " mm",
        b,
    ));
}

impl super::CadCraftApp {
    /// Once a frame while a pin panel is open: the pin built on a worker
    /// when the joint changed and the scene rebuilt when what it shows
    /// changed. The preview goes when the panel closes.
    pub(super) fn pin_preview_follow(&mut self, ctx: &egui::Context) {
        let Some(kind) = self.part_planned.as_ref().and_then(which_of) else {
            if let Ok(mut slot) = preview().lock()
                && slot.shown
            {
                slot.shown = false;
                slot.scene.clear();
                self.scene_dirty = true;
            }
            return;
        };
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let j = joint_of(kind, d);
        if j.validate().is_err() {
            return;
        }
        let Ok((frame, _)) = self.axis_placement(d, "hole", "start", false) else {
            return;
        };
        let key = format!("{j:?}");
        let Ok(mut slot) = preview().lock() else {
            return;
        };
        slot.shown = true;
        let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && slot.running.is_none() {
            slot.running = Some(key.clone());
            std::thread::spawn(move || {
                let built = pin_part(&j)
                    .and_then(super::background::regenerated)
                    .map(Arc::new);
                if let Ok(mut slot) = preview().lock() {
                    slot.running = None;
                    slot.done = Some((key, built));
                    slot.rev += 1;
                }
            });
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

    /// The preview in the scene: the last built pin, amber and see-through,
    /// where OK puts it.
    pub(super) fn pin_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| which_of(d).is_some()) else {
            return;
        };
        let Ok((frame, _)) = self.axis_placement(d, "hole", "start", false) else {
            return;
        };
        let Ok(slot) = preview().lock() else {
            return;
        };
        if let Some((_, Ok(part))) = slot.done.as_ref() {
            super::material::add_part_meshes_seen(
                g,
                part,
                Some(&frame),
                Some([0.95, 0.7, 0.3]),
                Some(0.55),
            );
        }
    }

    /// The preview's state for the messages strip.
    pub(super) fn pin_preview_state() -> Option<String> {
        let s = preview().lock().ok()?;
        if s.running.is_some() {
            return Some("Preview: building...".into());
        }
        match &s.done {
            Some((_, Err(e))) => Some(format!("Preview: {e}")),
            _ => None,
        }
    }
}
