//! The belt and chain generators' picture and live preview (spec
//! 6.2-design-calculators §3.8, the owner's generator rules of 2026-12-10):
//! the drive drawn to scale as OK builds it (pitch circles, the belt's pitch
//! line, its length), the sizes that define it clickable to type them in
//! place (the expression field of every number, rule 13), and the parts
//! built on a worker and shown see-through in the assembly where OK puts
//! them. Both follow the panel's values as they change.

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use std::sync::{Arc, Mutex, OnceLock};

use super::belt_window::{Which, sized, which_of};
use super::part_planned::PartDialog;
use super::valuefield::ExprValue;
use crate::design::belt_model::{Drive, DriveKind};
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

/// A dimension being edited in place: the panel field's label, where the
/// box stands, its unit, the value shown and a countdown to focus it.
#[derive(Clone, Debug)]
struct DimBox {
    label: &'static str,
    at: Pos2,
    unit: &'static str,
    value: f64,
    fresh: u8,
}

/// The preview's parts: what they were built for and the parts (pulleys in
/// the drive's order, then the belt).
type Built = (Drive, Result<Vec<Arc<PartDocument>>, String>);

/// The preview job's state, shared with its worker thread. One generator
/// panel is open at a time, so one slot serves them all.
#[derive(Default)]
struct Preview {
    running: Option<String>,
    done: Option<(String, Built)>,
    rev: u64,
    /// What the scene shows: a change rebuilds it.
    scene: String,
    /// The scene shows a preview.
    shown: bool,
    /// The build the view was last zoomed out for.
    framed: u64,
}

fn preview() -> &'static Mutex<Preview> {
    static P: OnceLock<Mutex<Preview>> = OnceLock::new();
    P.get_or_init(Default::default)
}

/// Rows the window keeps on automatic: the value it last wrote into each
/// (a row still holding it is automatic; one typed otherwise is the user's),
/// and the picks it last proposed values from.
#[derive(Default)]
struct Auto {
    which: Option<Which>,
    title: &'static str,
    held: Vec<(&'static str, f64)>,
    picks: String,
}

fn auto() -> &'static Mutex<Auto> {
    static A: OnceLock<Mutex<Auto>> = OnceLock::new();
    A.get_or_init(Default::default)
}

/// The panel's values with the automatic rows read as empty, so the drive
/// is worked out as if nothing were typed there.
struct Masked<'a> {
    d: &'a PartDialog,
    held: &'a [(&'static str, f64)],
}

impl super::belt_window::Values for Masked<'_> {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        let x = self.d.num(tab, label);
        if tab == 0 && self.held.iter().any(|(l, v)| *l == label && Some(*v) == x) {
            None
        } else {
            x
        }
    }
    fn index(&self, tab: usize, label: &str) -> usize {
        self.d.index(tab, label)
    }
    fn check(&self, tab: usize, label: &str) -> bool {
        self.d.check(tab, label)
    }
    fn fixed_centres(&self) -> bool {
        super::belt_window::Values::fixed_centres(self.d)
    }
}

fn dim_box() -> &'static Mutex<Option<DimBox>> {
    static D: OnceLock<Mutex<Option<DimBox>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// The picture's height in the window.
const HEIGHT: f32 = 230.0;

/// The rows of the pulleys' sizes and their symbols.
fn size_rows(which: Which) -> [(&'static str, &'static str, &'static str); 2] {
    match which {
        Which::VBelt => [
            ("Datum Diameter 1", "Ø", " mm"),
            ("Datum Diameter 2", "Ø", " mm"),
        ],
        Which::Sync | Which::Chain => [
            ("Number of Teeth 1", "z1 = ", ""),
            ("Number of Teeth 2", "z2 = ", ""),
        ],
    }
}

/// Draws the picture of panel `d` (nothing for another command) and the
/// dimension being edited.
pub(super) fn picture(d: &mut PartDialog, ui: &mut egui::Ui) {
    let Some(which) = which_of(d) else {
        return;
    };
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
    let tok = super::theme::tokens();
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4.0, ui.visuals().extreme_bg_color);
    let (drive, value, path) = match sized(which, d) {
        Ok((drive, value, path, _)) => (drive, value, path),
        Err(e) => {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("The drive cannot be laid out: {e}"),
                egui::FontId::proportional(13.0),
                tok.error,
            );
            edit_box(d, ui.ctx());
            return;
        }
    };
    let (_, outer, _) = drive.band_size();
    let n = drive.members.len();
    // What must fit: every pitch circle with the belt round it.
    let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
    for i in 0..n {
        let c = drive.members[i].center;
        let r = drive.pitch_radius(i) + outer.max(0.0);
        for k in 0..2 {
            lo[k] = lo[k].min(c[k] - r);
            hi[k] = hi[k].max(c[k] + r);
        }
    }
    let margin = 30.0;
    let sx = (f64::from(rect.width()) - 2.0 * margin) / (hi[0] - lo[0]).max(1e-6);
    let sy = (f64::from(rect.height()) - 2.0 * margin - 14.0) / (hi[1] - lo[1]).max(1e-6);
    let s = sx.min(sy).max(1e-6);
    let mid = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
    let to = |x: f64, y: f64| -> Pos2 {
        Pos2::new(
            rect.center().x + ((x - mid[0]) * s) as f32,
            rect.center().y - 7.0 - ((y - mid[1]) * s) as f32,
        )
    };
    let ink = ui.visuals().text_color();
    let colours = [
        Color32::from_rgb(90, 160, 255),
        Color32::from_rgb(100, 200, 120),
    ];
    for (i, m) in drive.members.iter().enumerate() {
        let c = to(m.center[0], m.center[1]);
        let col = if m.flat {
            ink.gamma_multiply(0.6)
        } else {
            colours[usize::from(i > 0)]
        };
        painter.circle_stroke(c, (drive.pitch_radius(i) * s) as f32, Stroke::new(1.2, col));
        painter.circle_filled(c, 2.0, ink);
    }
    // The belt's pitch line: spans and arcs.
    let belt = Color32::from_rgb(230, 170, 60);
    for i in 0..n {
        let sp = path.spans[i];
        painter.line_segment(
            [to(sp.from[0], sp.from[1]), to(sp.to[0], sp.to[1])],
            Stroke::new(1.6, belt),
        );
        let (a0, sw) = path.arc(i);
        let c = path.pulleys[i].center;
        let r = path.pulleys[i].radius;
        let steps = ((sw.abs() / 0.08).ceil() as usize).max(2);
        let pts: Vec<Pos2> = (0..=steps)
            .map(|k| {
                let a = a0 + sw * k as f64 / steps as f64;
                to(c[0] + r * a.cos(), c[1] + r * a.sin())
            })
            .collect();
        painter.add(egui::Shape::line(pts, Stroke::new(1.6, belt)));
    }
    // The dimensions: click one to edit it.
    let mut dims: Vec<(&'static str, String, Pos2, &'static str, f64)> = Vec::new();
    let top = rect.top() + 12.0;
    let length = match drive.kind {
        DriveKind::VBelt { .. } => format!("Ld = {} mm", fmt(value)),
        DriveKind::Sync { profile, .. } => {
            format!("{} teeth, L = {} mm", value, fmt(value * profile.pitch))
        }
        DriveKind::Chain { size, .. } => {
            format!("{value} links, L = {} mm", fmt(value * size.pitch))
        }
    };
    let length_row = match which {
        Which::VBelt => "Datum Length",
        Which::Sync => "Belt Teeth",
        Which::Chain => "",
    };
    dims.push((
        length_row,
        length,
        Pos2::new(rect.left() + 80.0, top),
        if which == Which::VBelt { " mm" } else { "" },
        value,
    ));
    let rows = size_rows(which);
    let mut k = 0;
    for (i, m) in drive.members.iter().enumerate() {
        let c = to(m.center[0], m.center[1]);
        if m.flat {
            dims.push((
                "Idler Diameter",
                format!("Ø{}", fmt(m.size)),
                c + Vec2::new(0.0, 12.0),
                " mm",
                m.size,
            ));
            continue;
        }
        let (label, sym, unit) = rows[k.min(1)];
        k += 1;
        let big = drive.pitch_radius(i) * s > 26.0;
        let at = if big {
            c + Vec2::new(0.0, 12.0)
        } else {
            c - Vec2::new(0.0, (drive.pitch_radius(i) * s) as f32 + 10.0)
        };
        dims.push((label, format!("{sym}{}", fmt(m.size)), at, unit, m.size));
    }
    // Centre distance between pulleys 1 and 2, under them.
    if let Some(j) = drive
        .members
        .iter()
        .rposition(|m| !m.flat)
        .filter(|&j| j > 0)
    {
        let (c1, c2) = (drive.members[0].center, drive.members[j].center);
        let y = lo[1];
        let (p0, p1) = (to(c1[0], y), to(c2[0], y));
        let p0 = p0 + Vec2::new(0.0, 8.0);
        let p1 = p1 + Vec2::new(0.0, 8.0);
        dim_line(&painter, p0, p1, ink);
        let a = ((c2[0] - c1[0]).powi(2) + (c2[1] - c1[1]).powi(2)).sqrt();
        dims.push((
            "Center Distance",
            format!("C = {}", fmt(a)),
            Pos2::new((p0.x + p1.x) / 2.0, p0.y + 10.0),
            " mm",
            a,
        ));
    }
    for (label, text, at, unit, value) in dims {
        let editable = !label.is_empty();
        let galley = painter.layout_no_wrap(
            text,
            egui::FontId::proportional(12.0),
            if editable {
                ink
            } else {
                ink.gamma_multiply(0.7)
            },
        );
        let r = Rect::from_center_size(at, galley.size()).expand(2.0);
        let id = ui.id().with(("belt_dim", label));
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
                label,
                at: r.left_bottom(),
                unit,
                value,
                fresh: 2,
            });
        }
        if editable {
            resp.on_hover_text(super::i18n::tr("Click to type the value"));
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

/// A dimension line with arrows between two points.
fn dim_line(painter: &egui::Painter, a: Pos2, b: Pos2, ink: Color32) {
    let st = Stroke::new(1.0, ink.gamma_multiply(0.7));
    painter.line_segment([a, b], st);
    let dir = (b - a).normalized();
    let n = Vec2::new(-dir.y, dir.x);
    for (p, d) in [(a, dir), (b, -dir)] {
        painter.line_segment([p, p + d * 7.0 + n * 3.0], st);
        painter.line_segment([p, p + d * 7.0 - n * 3.0], st);
    }
}

/// A number without trailing zeros (at most 2 decimals).
fn fmt(v: f64) -> String {
    let t = format!("{v:.2}");
    let t = t.trim_end_matches('0').trim_end_matches('.');
    t.to_owned()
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
    let area = egui::Area::new(egui::Id::new("belt_dim_edit"))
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

/// Builds every part of `drive`: the pulleys in its order, then the belt.
pub(super) fn build_parts(drive: &Drive) -> Result<Vec<PartDocument>, String> {
    let mut out = Vec::with_capacity(drive.members.len() + 1);
    for i in 0..drive.members.len() {
        out.push(super::background::regenerated(drive.member_part(i)?)?);
    }
    out.push(super::background::regenerated(drive.belt_part()?)?);
    Ok(out)
}

impl super::CadCraftApp {
    /// Where the drive stands: the picked plane and pulley 1's axis, else
    /// the assembly's XY plane at the origin; moved by Mid Plane Offset.
    /// Pulley 2 runs towards its picked axis when there is one.
    pub(super) fn belt_frame(&self, d: &PartDialog) -> Result<Transform3, String> {
        // Edit without new picks: the drive's own plane.
        if !d.element_edit.is_empty()
            && ["pulley1", "pulley2", "plane"]
                .iter()
                .all(|k| d.ref_of(k).is_none())
            && let Some(which) = super::belt_window::which_of(d)
            && let Ok(Some(old)) = self.belt_old_drive(which, d)
        {
            return Ok(old.frame);
        }
        let (frame, _) = self.axis_placement(d, "pulley1", "plane", false)?;
        let frame = match self.belt_pulley2_at(d, &frame)? {
            Some(q) => frame * Transform3::new(Vector3::zeros(), Vector3::z() * q[1].atan2(q[0])),
            None => frame,
        };
        let off = d.num(0, "Mid Plane Offset").unwrap_or(0.0);
        Ok(frame * Transform3::new(Vector3::new(0.0, 0.0, off), Vector3::zeros()))
    }

    /// Where pulley 2's picked axis crosses the drive's plane, in the
    /// coordinates of `frame` (pulley 1's): `None` without a pick.
    fn belt_pulley2_at(
        &self,
        d: &PartDialog,
        frame: &Transform3,
    ) -> Result<Option<[f64; 2]>, String> {
        if d.ref_of("pulley2").is_none() {
            return Ok(None);
        }
        let (f2, _) = self.axis_placement(d, "pulley2", "", false)?;
        let (z1, z2) = (frame * Vector3::z(), f2 * Vector3::z());
        if z1.dot(&z2).abs() < 0.9995 {
            return Err("the pulleys' axes are not parallel".into());
        }
        // The axis's point in the plane: along the axis from its origin.
        let o = frame.inverse() * (f2 * Point3::origin());
        let dz = frame.inverse() * z2;
        let o = o - dz * (o.z / dz.z);
        if o.x.hypot(o.y) < 1e-6 {
            return Err("the two pulleys share one axis".into());
        }
        Ok(Some([o.x, o.y]))
    }

    /// Once a frame while a belt or chain panel is open: picks propose
    /// values (a picked shaft its bore, both shafts the centre distance, once
    /// per new pick), and the rows on automatic (sizes, the belt's length)
    /// show what the drive takes.
    fn belt_rows_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let Some(which) = which_of(d) else {
            return;
        };
        let Ok(mut st) = auto().lock() else {
            return;
        };
        if st.which != Some(which) || d.kind.title() != st.title {
            *st = Auto {
                which: Some(which),
                title: d.kind.title(),
                ..Default::default()
            };
        }
        let key = format!(
            "{:?}|{:?}|{:?}",
            d.ref_of("pulley1"),
            d.ref_of("pulley2"),
            d.ref_of("plane")
        );
        let mut set: Vec<(&'static str, f64)> = Vec::new();
        let mut error = None;
        let picks_changed = st.picks != key;
        if picks_changed {
            st.picks = key;
            for (sel, row) in [("pulley1", "Bore 1"), ("pulley2", "Bore 2")] {
                if d.ref_of(sel).is_some()
                    && let Ok((_, Some(r))) = self.axis_placement(d, sel, "", false)
                {
                    set.push((row, 2.0 * r));
                }
            }
            if d.ref_of("pulley1").is_some() {
                let at = self
                    .axis_placement(d, "pulley1", "plane", false)
                    .and_then(|(f, _)| self.belt_pulley2_at(d, &f));
                match at {
                    Ok(Some(q)) => {
                        set.push((
                            "Center Distance",
                            (q[0].hypot(q[1]) * 100.0).round() / 100.0,
                        ));
                    }
                    Ok(None) => {}
                    Err(e) => error = Some(format!("{}: {e}", d.kind.title())),
                }
            }
        }
        match error {
            Some(e) => self.file_status = Some(Err(e)),
            // A good pick, or a generator opened anew, clears what an
            // earlier pick of these generators said.
            None if picks_changed => {
                let ours = ["V-Belts:", "Synchronous Belts:", "Roller Chains:"];
                if matches!(&self.file_status, Some(Err(e)) if ours.iter().any(|t| e.starts_with(t)))
                {
                    self.file_status = None;
                }
            }
            None => {}
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        for (row, v) in set {
            d.set_num(0, row, v);
        }
        let Ok((drive, value, ..)) = sized(which, &Masked { d, held: &st.held }) else {
            return;
        };
        let (l1, l2) = super::belt_window::size_rows(which);
        let second = drive.members.iter().skip(1).find(|m| !m.flat);
        let mut rows = vec![
            (l1, drive.members[0].size),
            (
                super::belt_window::length_row(which),
                (value * 100.0).round() / 100.0,
            ),
        ];
        if let Some(m) = second {
            rows.push((l2, m.size));
        }
        for (row, v) in rows {
            let cur = d.num(0, row);
            let automatic =
                cur.is_none_or(|c| c <= 0.0 || st.held.iter().any(|(l, h)| *l == row && *h == c));
            st.held.retain(|(l, _)| *l != row);
            if automatic {
                if cur != Some(v) {
                    d.set_num(0, row, v);
                }
                st.held.push((row, v));
            }
        }
    }

    /// Once a frame in an assembly while a belt or chain panel is open: the
    /// preview built on a worker when the drive changed, the scene rebuilt
    /// when what it shows changed. The preview goes when the panel closes.
    pub(super) fn belt_follow(&mut self, ctx: &egui::Context) {
        self.belt_rows_follow();
        let Some(d) = self.part_planned.as_ref() else {
            self.belt_preview_off();
            return;
        };
        let Some(which) = which_of(d) else {
            self.belt_preview_off();
            return;
        };
        let (Ok((drive, ..)), Ok(frame)) = (sized(which, d), self.belt_frame(d)) else {
            return;
        };
        let key = format!("{drive:?}");
        let Ok(mut slot) = preview().lock() else {
            return;
        };
        slot.shown = true;
        let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && slot.running.is_none() {
            slot.running = Some(key.clone());
            std::thread::spawn(move || {
                let built =
                    build_parts(&drive).map(|v| v.into_iter().map(Arc::new).collect::<Vec<_>>());
                if let Ok(mut slot) = preview().lock() {
                    slot.running = None;
                    slot.done = Some((key, (drive, built)));
                    slot.rev += 1;
                }
            });
        }
        // A larger drive than the view shows: zoom out to it (never in).
        if slot.framed != slot.rev
            && let Some((_, (built, Ok(_)))) = slot.done.as_ref()
        {
            let (mut lo, mut hi) = (
                Point3::new(f64::MAX, f64::MAX, f64::MAX),
                Point3::new(f64::MIN, f64::MIN, f64::MIN),
            );
            for (i, m) in built.members.iter().enumerate() {
                let r = built.pitch_radius(i) + 10.0;
                for (dx, dy) in [(-r, -r), (r, -r), (r, r), (-r, r)] {
                    let q = frame * Point3::new(m.center[0] + dx, m.center[1] + dy, 0.0);
                    lo = lo.inf(&q);
                    hi = hi.sup(&q);
                }
            }
            slot.framed = slot.rev;
            if self.camera.zoom_out_to(lo, hi, self.viewport_rect, 24.0) {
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

    fn belt_preview_off(&mut self) {
        if let Ok(mut slot) = preview().lock()
            && slot.shown
        {
            slot.shown = false;
            slot.scene.clear();
            self.scene_dirty = true;
        }
    }

    /// The preview in the scene: the last built parts, see-through, where
    /// OK puts them (the driver blue, the other pulleys green, the belt
    /// amber).
    pub(super) fn belt_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| which_of(d).is_some()) else {
            return;
        };
        let Ok(frame) = self.belt_frame(d) else {
            return;
        };
        let Ok(slot) = preview().lock() else {
            return;
        };
        let Some((_, (drive, Ok(parts)))) = slot.done.as_ref() else {
            return;
        };
        for (i, part) in parts.iter().enumerate() {
            let (place, tint) = match drive.members.get(i) {
                Some(m) => (
                    frame
                        * Transform3::new(
                            Vector3::new(m.center[0], m.center[1], 0.0),
                            Vector3::zeros(),
                        ),
                    if i == 0 {
                        [0.35, 0.65, 1.0]
                    } else {
                        [0.4, 0.85, 0.45]
                    },
                ),
                None => (frame, [0.95, 0.7, 0.3]),
            };
            super::material::add_part_meshes_seen(g, part, Some(&place), Some(tint), Some(0.55));
        }
    }

    /// The preview's state for the messages strip.
    pub(super) fn belt_preview_state() -> Option<String> {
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
