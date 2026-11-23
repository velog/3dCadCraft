//! The 3D sketch's drawing plane in the view (`docs/spec/1.10-3d-sketch.md`,
//! Drawing plane): a click in empty space puts the point where the cursor's
//! ray meets the active plane (XY / XZ / YZ through the last point, or a
//! plane aligned to); Shift+Space cycles it, Align to Plane picks one, the
//! point is pulled onto the plane's axes through the last point (inference;
//! Ortho with Ctrl+R forces it), and a light grid square at the cursor shows
//! the plane, with its name and the in-plane deltas beside it.

use eframe::egui::{self, Align2, FontId, Pos2, Rect, Stroke};

use super::CadCraftApp;
use super::sketch3d::Tool3;
use crate::kernel::{Point3, Real, Vector3};
use crate::part::placement::PlaneRef;
use crate::part::sketch3d_plane::DrawPlane;

/// Half the grid square's side on screen (pixels).
const SQUARE_PX: f32 = 36.0;

/// The triad's plane squares at the last point: from this far along each
/// axis (pixels) ...
const TRIAD_IN_PX: f32 = 16.0;
/// ... to this far.
const TRIAD_OUT_PX: f32 = 34.0;

/// Whether `p` lies in the convex quadrilateral `q`.
fn in_quad(p: Pos2, q: &[Pos2; 4]) -> bool {
    let mut sign = 0.0f32;
    for k in 0..4 {
        let (a, b) = (q[k], q[(k + 1) % 4]);
        let c = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
        if c.abs() < 1e-6 {
            continue;
        }
        if sign == 0.0 {
            sign = c.signum();
        } else if c.signum() != sign {
            return false;
        }
    }
    sign != 0.0
}

impl CadCraftApp {
    /// Whether the running tool places points (and so draws on the plane).
    pub(super) fn sk3_draws_on_plane(&self) -> bool {
        matches!(
            self.sketch3d.as_ref().and_then(|e| e.tool),
            Some(Tool3::Line | Tool3::Point | Tool3::Arc | Tool3::Spline | Tool3::Helix)
        )
    }

    /// The point the part's planes pass through: the last point placed (the
    /// last pick of Arc / Spline / Helix, else the line's last point).
    pub(super) fn sk3_plane_through(&self) -> Option<Point3> {
        let e = self.sketch3d.as_ref()?;
        let s = self.part().sketches3d.get(e.index)?;
        e.picks.last().copied().or(e.last).and_then(|id| s.at(id))
    }

    /// Where a click at `p` lands on the drawing plane, after inference;
    /// the axis it snapped to (0 or 1). `None`: no tool draws, or the plane
    /// is seen edge-on.
    pub(super) fn sk3_plane_point(&self, p: Pos2, rect: Rect) -> Option<(Point3, Option<usize>)> {
        if !self.sk3_draws_on_plane() {
            return None;
        }
        let e = self.sketch3d.as_ref().filter(|e| !e.align_pick)?;
        let (o, d) = self.camera.ray(p, rect)?;
        let through = self.sk3_plane_through();
        let q = e.plane.ray_point(through, o, d)?;
        let Some(last) = through else {
            return Some((q, None));
        };
        let screen = |a: Point3, b: Point3| {
            Some(
                self.camera
                    .project(&a, rect)?
                    .distance(self.camera.project(&b, rect)?),
            )
        };
        Some(
            e.plane
                .infer(last, q, super::overlay::CURVE_SNAP_PX, e.ortho, screen),
        )
    }

    /// The planes of every UCS of the part, each moved through the last
    /// point: (work plane key `UCS1:XY`, the drawing plane).
    pub(super) fn sk3_ucs_planes(&self) -> Vec<(String, DrawPlane)> {
        use crate::part::Feature;
        use crate::part::work::WorkDef;
        let part = self.part();
        let mut out = Vec::new();
        for f in &part.features {
            let Feature::Work(w) = f else {
                continue;
            };
            if !matches!(w.def, WorkDef::Ucs(_)) {
                continue;
            }
            for (key, _) in crate::part::work::ucs_parts(&w.id).into_iter().take(3) {
                if let Some(plane) = part.work.planes.get(&key) {
                    let short = key.rsplit(':').next().unwrap_or("").to_owned();
                    out.push((
                        key.clone(),
                        DrawPlane::Through {
                            plane: plane.clone(),
                            name: format!("{}: {short}", w.name),
                        },
                    ));
                }
            }
        }
        out
    }

    /// The triad's three plane squares at the last point, as seen: (plane,
    /// corners). Empty before the first point or when no tool draws.
    fn sk3_triad_squares(&self, rect: Rect) -> Vec<(DrawPlane, [Pos2; 4])> {
        let Some(e) = self.sketch3d.as_ref() else {
            return Vec::new();
        };
        if !self.sk3_draws_on_plane() || e.align_pick {
            return Vec::new();
        }
        let Some(last) = self.sk3_plane_through() else {
            return Vec::new();
        };
        let Some(c) = self.camera.project(&last, rect) else {
            return Vec::new();
        };
        // Pixels per millimetre at the point (the longest axis on screen).
        let px = [Vector3::x(), Vector3::y(), Vector3::z()]
            .iter()
            .filter_map(|a| {
                self.camera
                    .project(&(last + a), rect)
                    .map(|s| s.distance(c))
            })
            .fold(0.0f32, f32::max);
        if px < 1e-6 {
            return Vec::new();
        }
        let mm = 1.0 / px as Real;
        let (i, o) = (TRIAD_IN_PX as Real * mm, TRIAD_OUT_PX as Real * mm);
        let mut out = Vec::new();
        for pl in [DrawPlane::Xy, DrawPlane::Xz, DrawPlane::Yz] {
            let [a, b] = pl.axes();
            let q = [(i, i), (o, i), (o, o), (i, o)]
                .map(|(u, v)| self.camera.project(&(last + a * u + b * v), rect));
            if let [Some(p0), Some(p1), Some(p2), Some(p3)] = q {
                // Seen edge-on it cannot be clicked.
                let area = ((p1 - p0).x * (p3 - p0).y - (p1 - p0).y * (p3 - p0).x).abs();
                if area > 30.0 {
                    out.push((pl, [p0, p1, p2, p3]));
                }
            }
        }
        out
    }

    /// The triad's plane square under `p`.
    fn sk3_triad_under(&self, p: Pos2, rect: Rect) -> Option<DrawPlane> {
        self.sk3_triad_squares(rect)
            .into_iter()
            .find(|(_, q)| in_quad(p, q))
            .map(|(pl, _)| pl)
    }

    /// A click on one of the triad's plane squares makes it the drawing
    /// plane (Inventor's way to switch). True when the click was taken.
    pub(super) fn sk3_triad_click(&mut self, p: Pos2, rect: Rect) -> bool {
        let Some(pl) = self.sk3_triad_under(p, rect) else {
            return false;
        };
        if let Some(e) = self.sketch3d.as_mut() {
            e.plane = pl;
        }
        true
    }

    /// The triad's plane squares at the last point: each in its normal's
    /// axis colour, the active plane filled, the one under the cursor lit.
    pub(super) fn sk3_draw_triad(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        let Some(e) = self.sketch3d.as_ref() else {
            return;
        };
        let c = super::theme::canvas();
        for (pl, q) in self.sk3_triad_squares(rect) {
            let col = match pl {
                DrawPlane::Xy => c.axis_z,
                DrawPlane::Xz => c.axis_y,
                _ => c.axis_x,
            };
            let hover = pointer.is_some_and(|p| in_quad(p, &q));
            let on = e.plane == pl;
            let alpha = if hover {
                150
            } else if on {
                90
            } else {
                30
            };
            painter.add(egui::Shape::convex_polygon(
                q.to_vec(),
                super::theme::with_alpha(col, alpha),
                Stroke::new(if hover || on { 2.0 } else { 1.0 }, col),
            ));
            if hover {
                painter.text(
                    q[2] + egui::vec2(4.0, -4.0),
                    Align2::LEFT_BOTTOM,
                    format!("{} plane (click)", pl.label()),
                    FontId::proportional(12.0),
                    col,
                );
            }
        }
    }

    /// Align to Plane waiting: the plane a click would take, lit at the
    /// cursor with its name.
    pub(super) fn sk3_draw_align_hover(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        let Some(p) = pointer.filter(|p| rect.contains(*p)) else {
            return;
        };
        if !self.sketch3d.as_ref().is_some_and(|e| e.align_pick) {
            return;
        }
        let Some(r) = self.plane_under_pub(p, rect) else {
            return;
        };
        let part = self.part();
        let Ok(plane) = crate::part::placement::plane_of(&r, &part.body, &part.work) else {
            return;
        };
        let Some((o, d)) = self.camera.ray(p, rect) else {
            return;
        };
        let Some(d) = d.try_normalize(1e-12) else {
            return;
        };
        let n = plane.normal.into_inner();
        let cos = d.dot(&n);
        if cos.abs() < 1e-3 {
            return;
        }
        let q = o + d * ((plane.origin - o).dot(&n) / cos);
        let Some(sq) = self.camera.project(&q, rect) else {
            return;
        };
        let a = plane.x_axis.into_inner();
        let b = n.cross(&a);
        let mm = self
            .camera
            .project(&(q + a), rect)
            .map(|s| s.distance(sq))
            .filter(|d| *d > 1e-6)
            .map_or(1.0, |d| 1.0 / d as Real);
        let h = 2.0 * SQUARE_PX as Real * mm;
        let col = super::theme::canvas().hover_edge;
        let corners: Vec<Pos2> = [(-h, -h), (h, -h), (h, h), (-h, h)]
            .iter()
            .filter_map(|(u, v)| self.camera.project(&(q + a * *u + b * *v), rect))
            .collect();
        if corners.len() == 4 {
            painter.add(egui::Shape::convex_polygon(
                corners,
                super::theme::with_alpha(col, 50),
                Stroke::new(2.0, col),
            ));
        }
        let name = match &r {
            PlaneRef::Origin(o) => format!("{o:?} Plane"),
            PlaneRef::Face(n) => n.clone(),
            PlaneRef::Work(id) => id.clone(),
            other => format!("{other:?}"),
        };
        painter.text(
            sq + egui::vec2(SQUARE_PX * 0.6, -SQUARE_PX * 0.6),
            Align2::LEFT_BOTTOM,
            format!("Align to {name}"),
            FontId::proportional(12.0),
            col,
        );
    }

    /// The 3D sketch's plane entries in the view's right-click menu: the
    /// part's planes, every UCS's planes, Align to Plane, Ortho. True when
    /// drawn.
    pub(super) fn sk3_plane_menu(&mut self, ui: &mut egui::Ui) -> bool {
        if !self.sk3_draws_on_plane() {
            return false;
        }
        let ucs = self.sk3_ucs_planes();
        let Some(e) = self.sketch3d.as_mut() else {
            return false;
        };
        ui.label(egui::RichText::new("Drawing Plane").weak());
        for pl in [DrawPlane::Xy, DrawPlane::Xz, DrawPlane::Yz]
            .into_iter()
            .chain(ucs.into_iter().map(|(_, p)| p))
        {
            let on = e.plane == pl && !e.align_pick;
            let text = format!("{} Plane", pl.label());
            if ui.radio(on, text).clicked() {
                e.plane = pl;
                e.align_pick = false;
                ui.close();
            }
        }
        if ui
            .radio(
                e.align_pick || matches!(e.plane, DrawPlane::Aligned { .. }),
                "Align to Plane...",
            )
            .clicked()
        {
            e.align_pick = true;
            ui.close();
        }
        if ui.checkbox(&mut e.ortho, "Ortho Mode (Ctrl+R)").clicked() {
            ui.close();
        }
        true
    }

    /// Shift+Space: the next drawing plane.
    pub(super) fn sk3_cycle_plane(&mut self) {
        if let Some(e) = self.sketch3d.as_mut() {
            e.plane = e.plane.next();
            e.align_pick = false;
        }
    }

    /// Ctrl+R: Ortho on / off.
    pub(super) fn sk3_toggle_ortho(&mut self) {
        if let Some(e) = self.sketch3d.as_mut() {
            e.ortho = !e.ortho;
        }
    }

    /// Align to Plane is waiting for its click: a planar face, a work or an
    /// origin plane becomes the drawing plane. True when the click was taken.
    pub(super) fn sk3_align_click(&mut self, p: Pos2, rect: Rect) -> bool {
        if !self.sketch3d.as_ref().is_some_and(|e| e.align_pick) {
            return false;
        }
        let picked = self.plane_under_pub(p, rect).and_then(|r| {
            let part = self.part();
            let plane = crate::part::placement::plane_of(&r, &part.body, &part.work).ok()?;
            let name = match &r {
                crate::part::placement::PlaneRef::Origin(o) => format!("{o:?} Plane"),
                crate::part::placement::PlaneRef::Face(n) => n.clone(),
                crate::part::placement::PlaneRef::Work(id) => id.clone(),
                other => format!("{other:?}"),
            };
            // A UCS's plane goes through the last point (spec 1.10).
            Some(
                match self
                    .sk3_ucs_planes()
                    .into_iter()
                    .find(|(k, _)| r == PlaneRef::Work(k.clone()))
                {
                    Some((_, through)) => through,
                    None => DrawPlane::Aligned { plane, name },
                },
            )
        });
        match picked {
            Some(pl) => {
                if let Some(e) = self.sketch3d.as_mut() {
                    e.plane = pl;
                    e.align_pick = false;
                }
                self.file_status = None;
            }
            None => {
                self.file_status = Some(Err(
                    "3D Sketch: Align to Plane takes a planar face, a work or an origin plane"
                        .into(),
                ));
            }
        }
        true
    }

    /// The status bar's note on the plane: `Plane: XY (Shift+Space)`.
    pub(super) fn sk3_plane_status(&self) -> Option<String> {
        let e = self.sketch3d.as_ref()?;
        if e.align_pick {
            return Some("Align to Plane: click a planar face, a work or an origin plane".into());
        }
        if !self.sk3_draws_on_plane() {
            return None;
        }
        Some(format!(
            "Plane: {} (Shift+Space){}",
            e.plane.label(),
            if e.ortho { " · Ortho (Ctrl+R)" } else { "" }
        ))
    }

    /// The plane at the cursor: a light grid square in the plane's colour
    /// (the colour of its normal's axis), its name and the deltas from the
    /// last point, and the inference line when the point snapped to an axis.
    pub(super) fn sk3_draw_plane(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
    ) {
        let (Some(e), Some(p)) = (self.sketch3d.as_ref(), pointer) else {
            return;
        };
        if !rect.contains(p) || e.align_pick {
            return;
        }
        let Some((q, snapped)) = self.sk3_plane_point(p, rect) else {
            return;
        };
        let c = super::theme::canvas();
        let col = match &e.plane {
            DrawPlane::Xy => c.axis_z,
            DrawPlane::Xz => c.axis_y,
            DrawPlane::Yz => c.axis_x,
            DrawPlane::Aligned { .. } | DrawPlane::Through { .. } => c.sketch_open,
        };
        let Some(sq) = self.camera.project(&q, rect) else {
            return;
        };
        // Millimetres per pixel at the point, along the plane's first axis.
        let [a, b] = e.plane.axes();
        let mm_per_px = self
            .camera
            .project(&(q + a), rect)
            .map(|s| s.distance(sq))
            .filter(|d| *d > 1e-6)
            .map_or(1.0, |d| 1.0 / d as Real);
        let h = SQUARE_PX as Real * mm_per_px;
        let faint = super::theme::with_alpha(col, 60);
        let edge = super::theme::with_alpha(col, 150);
        let corner = |u: Real, v: Real| self.camera.project(&(q + a * u + b * v), rect);
        // The square and three lines each way inside it.
        let corners: Vec<Pos2> = [(-h, -h), (h, -h), (h, h), (-h, h)]
            .iter()
            .filter_map(|(u, v)| corner(*u, *v))
            .collect();
        if corners.len() == 4 {
            painter.add(egui::Shape::closed_line(corners, Stroke::new(1.2, edge)));
        }
        for k in 1..4 {
            let t = -h + 2.0 * h * k as Real / 4.0;
            for (s, t2) in [(corner(t, -h), corner(t, h)), (corner(-h, t), corner(h, t))] {
                if let (Some(s), Some(t2)) = (s, t2) {
                    painter.line_segment([s, t2], Stroke::new(1.0, faint));
                }
            }
        }
        // The inference line through the last point.
        let through = self.sk3_plane_through();
        if let (Some(k), Some(last)) = (snapped, through) {
            let dir = e.plane.axes()[k];
            let far = (q - last).norm().max(h) * 1.5;
            if let (Some(s), Some(t)) = (
                self.camera.project(&(last - dir * far), rect),
                self.camera.project(&(last + dir * far), rect),
            ) {
                let axis_col = [c.axis_x, c.axis_y, c.axis_z][dir.iamax().min(2)];
                painter.add(egui::Shape::dashed_line(
                    &[s, t],
                    Stroke::new(1.2, axis_col),
                    6.0,
                    4.0,
                ));
            }
        }
        // The plane's name and Dynamic Input's deltas along it.
        let mut text = e.plane.label();
        if let Some(last) = through {
            let [du, dv] = e.plane.deltas(last, q);
            let [nu, nv] = e.plane.axis_names();
            text.push_str(&format!(
                "   {nu} {du:.2}   {nv} {dv:.2}   L {:.2}",
                (q - last).norm()
            ));
        }
        painter.text(
            // Above the cursor: the value next to it sits below.
            sq + egui::vec2(SQUARE_PX * 0.6, -SQUARE_PX * 0.6),
            Align2::LEFT_BOTTOM,
            text,
            FontId::proportional(12.0),
            col,
        );
    }
}
