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
use crate::assembly::relation::{ASSEMBLY, Geom};
use crate::design::belt_layout::{Place, Source};
use crate::design::belt_model::{Drive, DriveKind};
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

/// What a row's new arm-centre or direction pick proposes.
enum Proposal {
    /// The arm's centre, drive coordinates.
    Pivot([f64; 2]),
    /// The sliding direction, degrees from X.
    Angle(f64),
}

/// What a dimension of the picture edits: a number row of the panel, a
/// pulley's size, or the distance from pulley 1 to pulley `i` (moving `i`
/// along that line).
#[derive(Clone, Copy, Debug, PartialEq)]
enum Target {
    Row(&'static str),
    Size(usize),
    Distance(usize),
}

/// A dimension being edited in place: what it edits, where the box stands,
/// its unit, the value shown and a countdown to focus it.
#[derive(Clone, Debug)]
struct DimBox {
    label: Target,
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
/// (a row still holding it is automatic; one typed otherwise is the user's).
#[derive(Default)]
struct Auto {
    which: Option<Which>,
    title: &'static str,
    held: Vec<(&'static str, f64)>,
    /// The length Lock Belt Length froze (it was automatic before).
    locked: Option<f64>,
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
    fn rows(&self) -> Option<Vec<crate::design::belt_layout::Row>> {
        super::belt_window::Values::rows(self.d)
    }
}

fn dim_box() -> &'static Mutex<Option<DimBox>> {
    static D: OnceLock<Mutex<Option<DimBox>>> = OnceLock::new();
    D.get_or_init(Default::default)
}

/// The picture's height in the window.
const HEIGHT: f32 = 230.0;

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
            let g = painter.layout(
                format!("The drive cannot be laid out: {e}"),
                egui::FontId::proportional(13.0),
                tok.error,
                rect.width() - 24.0,
            );
            painter.galley(rect.center() - g.size() / 2.0, g, tok.error);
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
    let current = d.belt.current;
    let rows = super::belt_window::rows_of(d);
    // The sliding pulley's way and a tensioner's arm, under everything.
    let way = Stroke::new(1.0, ink.gamma_multiply(0.45));
    for (i, r) in rows.iter().enumerate().take(n) {
        let c = drive.members[i].center;
        match r.place {
            Place::Rotation => {
                painter.line_segment([to(r.pivot[0], r.pivot[1]), to(c[0], c[1])], way);
                painter.circle_stroke(to(r.pivot[0], r.pivot[1]), 3.0, way);
            }
            Place::FreeSliding | Place::ControlledSliding => {
                let dir = crate::design::belt_layout::slide_direction(&drive, &rows, i);
                let l = 0.6 * drive.pitch_radius(i) + 20.0 / s;
                painter.line_segment(
                    [
                        to(c[0] - dir[0] * l, c[1] - dir[1] * l),
                        to(c[0] + dir[0] * l, c[1] + dir[1] * l),
                    ],
                    way,
                );
            }
            _ => {}
        }
    }
    let colours = [
        Color32::from_rgb(90, 160, 255),
        Color32::from_rgb(100, 200, 120),
    ];
    let mut clicked_member = None;
    for (i, m) in drive.members.iter().enumerate() {
        let c = to(m.center[0], m.center[1]);
        let col = if m.flat {
            ink.gamma_multiply(0.6)
        } else {
            colours[usize::from(i > 0)]
        };
        let pr = (drive.pitch_radius(i) * s) as f32;
        let width = if i == current { 2.6 } else { 1.2 };
        painter.circle_stroke(c, pr, Stroke::new(width, col));
        painter.circle_filled(c, 2.0, ink);
        // The row's number beside its centre; a click on the pulley makes
        // its row the current one.
        painter.text(
            c + Vec2::new(-pr * 0.7 - 2.0, -pr * 0.7 - 2.0),
            egui::Align2::RIGHT_BOTTOM,
            format!("{}", i + 1),
            egui::FontId::proportional(11.0),
            col,
        );
        let hit = Rect::from_center_size(c, Vec2::splat((2.0 * pr).max(12.0)));
        if ui
            .interact(hit, ui.id().with(("belt_member", i)), Sense::click())
            .clicked()
        {
            clicked_member = Some(i);
        }
    }
    if let Some(i) = clicked_member {
        d.belt.current = i;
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
    let mut dims: Vec<(Option<Target>, String, Pos2, &'static str, f64)> = Vec::new();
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
        Which::VBelt => Some(Target::Row("Datum Length")),
        Which::Sync => Some(Target::Row("Belt Teeth")),
        Which::Chain => None,
    };
    dims.push((
        length_row,
        length,
        Pos2::new(rect.left() + 80.0, top),
        if which == Which::VBelt { " mm" } else { "" },
        value,
    ));
    for (i, m) in drive.members.iter().enumerate() {
        let c = to(m.center[0], m.center[1]);
        let (sym, unit) = match (which, m.flat) {
            (Which::VBelt, _) | (_, true) => ("Ø", " mm"),
            _ => ("z = ", ""),
        };
        let big = drive.pitch_radius(i) * s > 26.0;
        let at = if big {
            c + Vec2::new(0.0, 12.0)
        } else {
            c - Vec2::new(0.0, (drive.pitch_radius(i) * s) as f32 + 10.0)
        };
        dims.push((
            Some(Target::Size(i)),
            format!("{sym}{}", fmt(m.size)),
            at,
            unit,
            m.size,
        ));
    }
    // The distance from pulley 1 to the next pulley, under them.
    if let Some(j) = (1..n).find(|&k| !drive.members[k].flat) {
        let (c1, c2) = (drive.members[0].center, drive.members[j].center);
        let y = lo[1];
        let (p0, p1) = (to(c1[0], y), to(c2[0], y));
        let p0 = p0 + Vec2::new(0.0, 8.0);
        let p1 = p1 + Vec2::new(0.0, 8.0);
        dim_line(&painter, p0, p1, ink);
        let a = ((c2[0] - c1[0]).powi(2) + (c2[1] - c1[1]).powi(2)).sqrt();
        dims.push((
            Some(Target::Distance(j)),
            format!("C = {}", fmt(a)),
            Pos2::new((p0.x + p1.x) / 2.0, p0.y + 10.0),
            " mm",
            a,
        ));
    }
    for (k, (label, text, at, unit, value)) in dims.into_iter().enumerate() {
        let editable = label.is_some();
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
        let id = ui.id().with(("belt_dim", k));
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
        if let Some(label) = label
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
        match e.label {
            Target::Row(l) => d.set_num(0, l, v),
            Target::Size(i) if v > 0.0 => {
                d.belt.ensure();
                if let Some(r) = d.belt.rows.get_mut(i) {
                    r.size = if e.unit.is_empty() { v.round() } else { v };
                }
            }
            Target::Distance(j) if v > 0.0 => {
                // Pulley j moves along the line from pulley 1 (a fixed one
                // by its X / Y, a sliding one by where it starts).
                d.belt.ensure();
                let c0 = d.belt.rows[0].at;
                if let Some(r) = d.belt.rows.get_mut(j) {
                    let dv = [r.at[0] - c0[0], r.at[1] - c0[1]];
                    let l = dv[0].hypot(dv[1]);
                    let u = if l > 1e-9 {
                        [dv[0] / l, dv[1] / l]
                    } else {
                        [1.0, 0.0]
                    };
                    let shift = [c0[0] + u[0] * v - r.at[0], c0[1] + u[1] * v - r.at[1]];
                    r.at = [r.at[0] + shift[0], r.at[1] + shift[1]];
                    r.pivot = [r.pivot[0] + shift[0], r.pivot[1] + shift[1]];
                }
            }
            _ => {}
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

/// Builds every part of `drive`: the pulleys in its order, then the belt.
/// A member whose source is Existing gets no part (an empty stand-in: the
/// assembly's own part is the pulley, whatever its size); a Virtual one is
/// tried for the preview's ghost, an empty stand-in when its size cannot be
/// made (it never becomes a part).
pub(super) fn build_parts(drive: &Drive, sources: &[Source]) -> Result<Vec<PartDocument>, String> {
    let mut out = Vec::with_capacity(drive.members.len() + 1);
    for i in 0..drive.members.len() {
        out.push(match sources.get(i).copied().unwrap_or_default() {
            Source::Component => super::background::regenerated(drive.member_part(i)?)?,
            Source::Existing => PartDocument::default(),
            Source::Virtual => drive
                .member_part(i)
                .and_then(super::background::regenerated)
                .unwrap_or_default(),
        });
    }
    out.push(super::background::regenerated(drive.belt_part()?)?);
    Ok(out)
}

/// The tensioner arm of member `i` of `drive` (part `member`, built)
/// turning about `pivot` (drive coordinates): from the pivot to the member's
/// centre, 8 mm thick, 2 mm under the member's lowest face, its end bored
/// for the member's bore and its pivot for a Ø10 pin.
pub(super) fn arm_for(
    drive: &Drive,
    member: &PartDocument,
    i: usize,
    pivot: [f64; 2],
) -> Result<PartDocument, String> {
    let m = drive.members.get(i).ok_or("no such pulley")?;
    let length = (m.center[0] - pivot[0]).hypot(m.center[1] - pivot[1]);
    let low = member
        .body
        .bounding_box()
        .map_or(10.0, |(lo, _)| (-lo.z).max(0.0));
    let end_bore = m.bore.max(0.0);
    let pivot_bore = 10.0;
    let hub = (end_bore.max(pivot_bore) + 14.0).max(26.0);
    let (part, ..) =
        crate::design::belt_model::arm_part(length, hub, 8.0, pivot_bore, end_bore, low + 2.0)?;
    Ok(part)
}

/// A tensioner arm part's seats (`belt_model::arm_part`): its `Pivot` and
/// `End` coordinate systems' ids and their height above its origin.
pub(super) fn arm_ucs(part: &PartDocument) -> Option<(String, String, f64)> {
    let mut ucs = part.features.iter().filter_map(|f| match f {
        crate::part::Feature::Work(w) => match &w.def {
            crate::part::work::WorkDef::Ucs(crate::part::work::UcsDef::Offsets { z, .. }) => {
                Some((w.id.clone(), *z))
            }
            _ => None,
        },
        _ => None,
    });
    let (pivot, drop) = ucs.next()?;
    let (end, _) = ucs.next()?;
    Some((pivot, end, drop))
}

impl super::CadCraftApp {
    /// Where the drive stands: Edit keeps the drive's own plane; else the
    /// picked plane and pulley 1's shaft (the X axis towards the next row's
    /// shaft), else the assembly's XY plane at the origin; moved by Mid
    /// Plane Offset.
    pub(super) fn belt_frame(&self, d: &PartDialog) -> Result<Transform3, String> {
        if let Some(f) = d.belt.edit_frame {
            return Ok(f);
        }
        let s0 = d.belt.shaft_of(0);
        let (frame, _) = self.axis_placement_of(s0, d.ref_of("plane"), false)?;
        let other = (1..d.belt.rows.len()).find_map(|i| d.belt.shaft_of(i));
        let frame = match (s0, other) {
            (Some(_), Some(g)) => {
                let q = self.belt_axis_at(g, &frame)?;
                frame * Transform3::new(Vector3::zeros(), Vector3::z() * q[1].atan2(q[0]))
            }
            _ => frame,
        };
        let off = d.num(0, "Mid Plane Offset").unwrap_or(0.0);
        Ok(frame * Transform3::new(Vector3::new(0.0, 0.0, off), Vector3::zeros()))
    }

    /// The picked geometry `g` in assembly coordinates.
    fn belt_geom(&self, g: &crate::assembly::GeomRef) -> Result<Geom, String> {
        let a = self.assembly().ok_or("no assembly")?;
        let l = self.asm_local_in(a, g)?;
        Ok(if g.occurrence() == ASSEMBLY {
            l
        } else {
            let o = a
                .find(g.occurrence())
                .ok_or("the component no longer exists")?;
            l.moved(&o.transform)
        })
    }

    /// An arm's centre from a pick, in the coordinates of `frame`: a point
    /// where it stands, an axis (cylinder, circular edge) where it crosses
    /// the drive's plane.
    fn belt_point_at(
        &self,
        g: &crate::assembly::GeomRef,
        frame: &Transform3,
    ) -> Result<[f64; 2], String> {
        match self.belt_geom(g)? {
            Geom::Point { p } => {
                let q = frame.inverse() * p;
                Ok([q.x, q.y])
            }
            _ => self.belt_axis_at(g, frame),
        }
    }

    /// A sliding direction from a pick (a straight edge or an axis) as an
    /// angle from the drive's X axis, degrees.
    fn belt_dir_at(&self, g: &crate::assembly::GeomRef, frame: &Transform3) -> Result<f64, String> {
        let d = match self.belt_geom(g)? {
            Geom::Axis { d, .. } | Geom::Cylinder { d, .. } => d,
            _ => return Err("pick a straight edge or an axis for the sliding direction".into()),
        };
        let v = frame.inverse() * d;
        if v.z.abs() > 0.02 {
            return Err("the sliding direction is not in the belt's plane".into());
        }
        Ok(v.y.atan2(v.x).to_degrees())
    }

    /// Where the picked shaft `g` crosses the drive's plane, in the
    /// coordinates of `frame`.
    fn belt_axis_at(
        &self,
        g: &crate::assembly::GeomRef,
        frame: &Transform3,
    ) -> Result<[f64; 2], String> {
        let (f2, _) = self.axis_placement_of(Some(g), None, false)?;
        let (z1, z2) = (frame * Vector3::z(), f2 * Vector3::z());
        if z1.dot(&z2).abs() < 0.9995 {
            return Err("the shaft is not square to the belt's plane".into());
        }
        // The axis's point in the plane: along the axis from its origin.
        let o = frame.inverse() * (f2 * Point3::origin());
        let dz = frame.inverse() * z2;
        let o = o - dz * (o.z / dz.z);
        Ok([o.x, o.y])
    }

    /// Once a frame while a belt or chain panel is open: the Shaft selector
    /// shows the current row's shaft and gives a new pick to it (the row
    /// then stands on it); a row's new shaft places the row where the shaft
    /// crosses the drive's plane and proposes its bore (once per pick); the
    /// length row on automatic shows the length taken.
    fn belt_rows_follow(&mut self) {
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        let Some(which) = which_of(d) else {
            return;
        };
        d.belt.ensure();
        // The selectors and the current row: each per-row selector shows the
        // current row's pick and gives a new pick to it.
        use super::belt_window::{ARM, ROW_SELECTORS, SHAFT, SLIDE};
        let cur = d.belt.current;
        let mut fresh: Vec<(&'static str, usize, crate::assembly::GeomRef)> = Vec::new();
        if d.belt.shown != Some(cur) {
            for key in ROW_SELECTORS {
                match d.belt.picks_of(key)[cur].clone() {
                    Some((label, g)) => d.set_ref(key, label, g),
                    None => {
                        d.refs.remove(key);
                        d.picks.remove(key);
                    }
                }
            }
            d.belt.shown = Some(cur);
        } else {
            for key in ROW_SELECTORS {
                let now = d.refs.get(key).and_then(|v| v.first()).cloned();
                let label = d
                    .picks
                    .get(key)
                    .and_then(|v| v.first())
                    .cloned()
                    .unwrap_or_default();
                let before = d.belt.picks_of(key)[cur].as_ref().map(|s| s.1.clone());
                if now == before {
                    continue;
                }
                d.belt.picks_of(key)[cur] = now.clone().map(|g| (label, g));
                match (key, now) {
                    (SHAFT, Some(_)) => {
                        d.belt.rows[cur].place = crate::design::belt_layout::Place::Geometry;
                    }
                    (_, Some(g)) => fresh.push((key, cur, g)),
                    _ => {}
                }
            }
        }
        let Some(d) = self.part_planned.as_ref() else {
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
        // Rows on shafts: where the shafts are, once per new pick or plane.
        let frame = self.belt_frame(d);
        let mut moves: Vec<(usize, [f64; 2], Option<f64>)> = Vec::new();
        let mut error = None;
        let mut picks_changed = false;
        if let Ok(frame) = &frame {
            let fkey = format!("{:?}", frame.to_homogeneous());
            for i in 0..d.belt.rows.len() {
                let Some(g) = d.belt.shaft_of(i) else {
                    continue;
                };
                let k = format!("{g:?}|{fkey}");
                if d.belt.proposed[i] == k {
                    continue;
                }
                picks_changed = true;
                let bore_new = !d.belt.proposed[i].starts_with(&format!("{g:?}|"));
                match self.belt_axis_at(g, frame) {
                    Ok(q) => {
                        let bore = if bore_new {
                            self.axis_placement_of(Some(g), None, false)
                                .ok()
                                .and_then(|(_, r)| r)
                                .map(|r| 2.0 * r)
                        } else {
                            None
                        };
                        let q = [
                            (q[0] * 100.0).round() / 100.0,
                            (q[1] * 100.0).round() / 100.0,
                        ];
                        moves.push((i, q, bore));
                    }
                    Err(e) => error = Some(format!("{}: {e}", d.kind.title())),
                }
            }
        }
        match error {
            Some(e) => self.file_status = Some(Err(e)),
            // A good pick clears what an earlier pick of these generators
            // said.
            None if picks_changed => {
                let ours = ["V-Belts:", "Synchronous Belts:", "Roller Chains:"];
                if matches!(&self.file_status, Some(Err(e)) if ours.iter().any(|t| e.starts_with(t)))
                {
                    self.file_status = None;
                }
            }
            None => {}
        }
        let fkey = frame
            .as_ref()
            .map(|f| format!("{:?}", f.to_homogeneous()))
            .unwrap_or_default();
        // A new arm centre or sliding direction: the row's numbers from it.
        let mut proposals: Vec<(usize, Result<Proposal, String>)> = Vec::new();
        if let Ok(frame) = &frame {
            for (key, i, g) in &fresh {
                let p = match *key {
                    ARM => self.belt_point_at(g, frame).map(Proposal::Pivot),
                    SLIDE => self.belt_dir_at(g, frame).map(Proposal::Angle),
                    _ => continue,
                };
                proposals.push((*i, p));
            }
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        for (i, p) in proposals {
            let round = |v: f64| (v * 100.0).round() / 100.0;
            match p {
                Ok(Proposal::Pivot(q)) => d.belt.rows[i].pivot = q.map(round),
                Ok(Proposal::Angle(a)) => d.belt.rows[i].angle = round(a),
                Err(e) => self.file_status = Some(Err(format!("{}: {e}", d.kind.title()))),
            }
        }
        let kind = super::belt_window::drive_kind(which, &*d).ok().map(|k| k.0);
        for (i, q, bore) in moves {
            let r = &mut d.belt.rows[i];
            let shift = [q[0] - r.at[0], q[1] - r.at[1]];
            r.at = q;
            r.pivot = [r.pivot[0] + shift[0], r.pivot[1] + shift[1]];
            if let Some(b) = bore {
                // A shaft's diameter is the bore; an existing pulley's is its
                // size (sizes from picks, once per pick).
                if r.source == crate::design::belt_layout::Source::Existing {
                    if let Some(k) = kind {
                        r.size = crate::design::belt_layout::size_from_diameter(&k, r.kind, b);
                    }
                } else {
                    r.bore = b;
                }
            }
            if let Some(g) = d.belt.shaft_of(i) {
                d.belt.proposed[i] = format!("{g:?}|{fkey}");
            }
        }
        let Ok((_, value, ..)) = sized(which, &Masked { d, held: &st.held }) else {
            return;
        };
        let row = super::belt_window::length_row(which);
        let v = (value * 100.0).round() / 100.0;
        let cur = d.num(0, row);
        let mut automatic =
            cur.is_none_or(|c| c <= 0.0 || st.held.iter().any(|(l, h)| *l == row && *h == c));
        // Lock Belt Length: the length taken stays (the sliding pulley or
        // tensioner keeps it as the others move); unlocked, a frozen length
        // nobody typed over is automatic again.
        let lock = which != Which::Chain && d.check(0, crate::design::belt_layout::LOCK);
        if lock {
            if automatic && let Some(c) = cur.filter(|c| *c > 0.0) {
                st.locked = Some(c);
            }
            st.held.retain(|(l, _)| *l != row);
            return;
        }
        if let Some(c) = st.locked.take()
            && cur == Some(c)
        {
            automatic = true;
        }
        st.held.retain(|(l, _)| *l != row);
        if automatic {
            if cur != Some(v) {
                d.set_num(0, row, v);
            }
            st.held.push((row, v));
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
        let sources: Vec<Source> = d.belt.rows.iter().map(|r| r.source).collect();
        let key = format!("{drive:?}{sources:?}");
        let Ok(mut slot) = preview().lock() else {
            return;
        };
        slot.shown = true;
        let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
        if !current && slot.running.is_none() {
            slot.running = Some(key.clone());
            std::thread::spawn(move || {
                let built = build_parts(&drive, &sources)
                    .map(|v| v.into_iter().map(Arc::new).collect::<Vec<_>>());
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
        use crate::design::belt_layout::Source;
        for (i, part) in parts.iter().enumerate() {
            // An existing pulley is there already; a virtual one is only a
            // ghost (nothing is made for it).
            let source = d.belt.rows.get(i).map_or(Source::Component, |r| r.source);
            if source == Source::Existing {
                continue;
            }
            let alpha = if source == Source::Virtual { 0.2 } else { 0.55 };
            // A virtual member is drawn as its pitch circle as well: its part
            // may not be buildable at that size (an empty stand-in), and the
            // circle is where the belt wraps it — on both faces of the band
            // (extruded symmetric about the drive's plane), or the band hides it.
            if source == Source::Virtual
                && let Some(m) = drive.members.get(i)
            {
                let r = drive.pitch_radius(i);
                let half = drive.band_size().2 / 2.0 + 0.5;
                let ink = super::theme::scene_rgb(super::theme::canvas().model_edges);
                for z in [-half, half] {
                    let ring: Vec<Point3> = (0..=72)
                        .map(|k| {
                            let a = k as f64 * std::f64::consts::TAU / 72.0;
                            frame
                                * Point3::new(
                                    m.center[0] + r * a.cos(),
                                    m.center[1] + r * a.sin(),
                                    z,
                                )
                        })
                        .collect();
                    for w in ring.windows(2) {
                        g.add_line(&w[0], &w[1], ink);
                    }
                }
            }
            let (place, tint) = match drive.members.get(i) {
                Some(m) => (
                    frame
                        * Transform3::new(
                            Vector3::new(m.center[0], m.center[1], 0.0),
                            Vector3::zeros(),
                        ),
                    if i == 0 {
                        [0.35, 0.65, 1.0]
                    } else if m.flat {
                        [0.7, 0.7, 0.72]
                    } else {
                        [0.4, 0.85, 0.45]
                    },
                ),
                None => (frame, [0.95, 0.7, 0.3]),
            };
            super::material::add_part_meshes_seen(g, part, Some(&place), Some(tint), Some(alpha));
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
