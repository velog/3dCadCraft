//! Where a relationship is (spec 3.1 §3.2c): a relationship (constraint, joint or motion
//! link) selected or hovered in the browser, or picked by its glyph, lights its two
//! components (Inventor: the two participants in different colours, the rest left as it
//! is) and the geometry each side references in that side's colour (faces tinted in the
//! overlay, edges thick, axes and points marked), shows its glyph and its value as a label
//! in the view, and the browser opens at its row. One right-click menu serves the browser
//! row and the glyph (rule 17). The tints are built once per focus and placement and kept
//! (rule 20): never per frame.

use std::cell::RefCell;
use std::hash::{Hash, Hasher};

use eframe::egui::{self, Color32, FontId, Pos2, Rect, Stroke, Vec2};

use super::CadCraftApp;
use super::constrain::{CONS_FIRST, CONS_SECOND};
use crate::assembly::motion::LinkKind;
use crate::assembly::relation::{self, ASSEMBLY, GeomRef};
use crate::kernel::{Point3, Real, Vector3};

/// The Relationships folder's filter (spec 3.1 §3.2c).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum RelFilter {
    #[default]
    All,
    Constraints,
    Joints,
    Sick,
    Suppressed,
}

impl RelFilter {
    pub const ALL: [RelFilter; 5] = [
        RelFilter::All,
        RelFilter::Constraints,
        RelFilter::Joints,
        RelFilter::Sick,
        RelFilter::Suppressed,
    ];

    pub fn label(self) -> &'static str {
        match self {
            RelFilter::All => "All",
            RelFilter::Constraints => "Constraints",
            RelFilter::Joints => "Joints",
            RelFilter::Sick => "Sick",
            RelFilter::Suppressed => "Suppressed",
        }
    }

    /// Does the folder list `c` (`sick`: it is sick now)?
    pub fn keeps(self, c: &relation::Constraint, sick: bool) -> bool {
        match self {
            RelFilter::All => true,
            RelFilter::Constraints => !c.kind.is_joint(),
            RelFilter::Joints => c.kind.is_joint(),
            RelFilter::Sick => sick,
            RelFilter::Suppressed => c.suppressed,
        }
    }
}

/// The browser is asked to open at a relationship's row: under component `under` (its
/// row unfolded), or in the Relationships folder (`None`). Kept a few frames, while the
/// component's node unfolds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Reveal {
    pub id: u32,
    pub under: Option<u32>,
    pub frames: u8,
}

/// The relationship in focus and the browser's part in it.
#[derive(Default)]
pub(super) struct RelFocus {
    /// The relationship row under the pointer in the browser (this frame).
    pub row_hover: Option<u32>,
    /// The motion link row under the pointer in the browser (this frame).
    pub link_hover: Option<u32>,
    /// The motion link selected in the browser.
    pub link_sel: Option<u32>,
    /// Open the browser at this row.
    pub reveal: Option<Reveal>,
    /// The Relationships folder's filter.
    pub filter: RelFilter,
    /// What the overlay was last built for (the focus and the sick ends).
    key: Vec<(u32, bool)>,
    /// The overlay's tints as built last, by the hash of what they show.
    built: RefCell<Option<(u64, super::renderer::SceneGeometry)>>,
}

/// A command of a relationship's right-click menu, run after the browser is drawn.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum RelCmd {
    Edit(u32),
    Drive(u32),
    Lock(u32),
    Flip(u32),
    Suppress(u32),
    Delete(u32),
    /// Its row under the other component (the one it was opened under, if any).
    OtherHalf(u32, Option<u32>),
    Isolate(u32),
    ShowOthers(u32),
    Find(u32),
    HideAll,
}

/// The components of a relationship (first-level occurrences, the assembly's origin left
/// out), first side first.
fn sides(c: &relation::Constraint) -> Vec<u32> {
    let mut v = Vec::new();
    for o in [c.a.occurrence(), c.b.occurrence()] {
        if o != ASSEMBLY && !v.contains(&o) {
            v.push(o);
        }
    }
    v
}

/// The component "Other Half" goes to: the side other than `under`; from the folder or the
/// view the second side (the first when the second is the assembly's origin).
fn other_half(c: &relation::Constraint, under: Option<u32>) -> Option<u32> {
    let (a, b) = (c.a.occurrence(), c.b.occurrence());
    let pick = match under {
        Some(u) if u == a => b,
        Some(u) if u == b => a,
        _ if b != ASSEMBLY => b,
        _ => a,
    };
    (pick != ASSEMBLY && Some(pick) != under).then_some(pick)
}

/// A value as typed in a field: `12.5 mm`, `90 deg`.
pub(super) fn value_text(v: Real, angle: bool) -> String {
    let (x, unit) = if angle {
        (v.to_degrees(), "deg")
    } else {
        (v, "mm")
    };
    let x = (x * 1e4).round() / 1e4;
    format!("{x} {unit}")
}

impl CadCraftApp {
    /// The relationships in focus, the selected first: the browser's selection and row
    /// under the pointer, and the two relationships a focused motion link ties. None while
    /// a Constrain / Joint is open (its own picks are lit then).
    pub(super) fn rel_focus_ids(&self) -> Vec<u32> {
        if self.cons.draft.is_some() || !self.is_assembly() {
            return Vec::new();
        }
        let Some(a) = self.assembly() else {
            return Vec::new();
        };
        let f = &self.cons.focus;
        let mut v: Vec<u32> = Vec::new();
        let mut add = |id: u32| {
            if !v.contains(&id) && a.constraint(id).is_some() {
                v.push(id);
            }
        };
        self.cons.selected.into_iter().for_each(&mut add);
        self.cons.more.iter().copied().for_each(&mut add);
        f.row_hover.into_iter().for_each(&mut add);
        for l in [f.link_sel, f.link_hover].into_iter().flatten() {
            if let Some(l) = a.motion.links.iter().find(|x| x.id == l) {
                add(l.driver);
                add(l.driven);
            }
        }
        v.truncate(12);
        v
    }

    /// Once a frame: the overlay is built again only when the focus changed (rule 20).
    pub(super) fn rel_focus_tick(&mut self) {
        let sick: Vec<u32> = self.cons.last.sick.iter().map(|(i, _)| *i).collect();
        let key: Vec<(u32, bool)> = self
            .rel_focus_ids()
            .into_iter()
            .map(|i| (i, sick.contains(&i)))
            .collect();
        if key != self.cons.focus.key {
            self.cons.focus.key = key;
            self.overlay_dirty = true;
        }
    }

    /// The focus's tints in the overlay: each side's component see-through in its colour
    /// (red where its geometry is gone), its face tinted. Kept by what it shows.
    pub(super) fn add_rel_focus(&self, g: &mut super::renderer::SceneGeometry) {
        let ids = self.rel_focus_ids();
        if ids.is_empty() {
            return;
        }
        let Some(a) = self.assembly() else {
            return;
        };
        // (geometry, colour, its geometry is gone).
        let mut ends: Vec<(GeomRef, Color32, bool)> = Vec::new();
        for id in &ids {
            let Some(c) = a.constraint(*id) else {
                continue;
            };
            let sick = self.cons.last.sick.iter().any(|(i, _)| i == id);
            for (r, col) in [(&c.a, CONS_FIRST), (&c.b, CONS_SECOND)] {
                let gone = sick && self.asm_local_geom(r).is_err();
                ends.push((r.clone(), col, gone));
            }
        }
        // The key: the ends, where their parts stand and the parts' meshes.
        let mut h = std::collections::hash_map::DefaultHasher::new();
        let mut parts = Vec::new();
        for (r, col, gone) in &ends {
            r.label().hash(&mut h);
            r.occurrence().hash(&mut h);
            col.hash(&mut h);
            gone.hash(&mut h);
            let part = self.geom_part(r);
            if let Some((component, t)) = &part {
                for x in t.to_homogeneous().iter() {
                    x.to_bits().hash(&mut h);
                }
                if let Some(m) = self.asm_mesh(*component) {
                    (std::sync::Arc::as_ptr(&m) as usize).hash(&mut h);
                }
            }
            parts.push(part);
        }
        let key = h.finish();
        if let Some((k, built)) = &*self.cons.focus.built.borrow()
            && *k == key
        {
            g.append(built);
            return;
        }
        let mut out = super::renderer::SceneGeometry::default();
        let error = super::theme::canvas().sketch_failed;
        let mut tinted: Vec<(crate::document::DocRef, String)> = Vec::new();
        for ((r, col, gone), part) in ends.iter().zip(&parts) {
            let Some((component, t)) = part else {
                continue;
            };
            let tint = if *gone { error } else { *col };
            // Each component once, in the colour of the side met first.
            let tag = format!("{:?}", t.to_homogeneous());
            if r.occurrence() != ASSEMBLY && !tinted.contains(&(*component, tag.clone())) {
                tinted.push((*component, tag));
                if let Some(m) = self.asm_mesh(*component) {
                    let eps = m
                        .bbox
                        .map_or(1e-3, |(lo, hi)| ((hi - lo).norm() * 4e-4).max(2e-4));
                    let mut pos: Vec<Point3> = Vec::new();
                    let mut normals: Vec<Vector3> = Vec::new();
                    let mut tris: Vec<[u32; 3]> = Vec::new();
                    for (_, [p, q, s]) in m.triangles() {
                        let (p, q, s) = (t * p, t * q, t * s);
                        let n = (q - p).cross(&(s - p));
                        let Some(n) = n.try_normalize(1e-12) else {
                            continue;
                        };
                        let k = pos.len() as u32;
                        for x in [p, q, s] {
                            pos.push(x + n * eps);
                            normals.push(n);
                        }
                        tris.push([k, k + 1, k + 2]);
                    }
                    let [x, y, z] = super::theme::scene_rgb(tint);
                    out.add_mesh_transparent(&pos, &normals, &tris, [x, y, z, 0.28]);
                }
            }
            if !gone {
                self.add_face_tint(&mut out, r, *col, true);
            }
        }
        g.append(&out);
        *self.cons.focus.built.borrow_mut() = Some((key, out));
    }

    /// The focus's edges, axes and points in their side's colour, and a note on each side
    /// whose geometry is gone (drawn each frame from cached edges and places).
    pub(super) fn rel_focus_view(&mut self, painter: &egui::Painter, rect: Rect) {
        let ids = self.rel_focus_ids();
        if ids.is_empty() {
            return;
        }
        let Some(a) = self.assembly() else {
            return;
        };
        let list: Vec<relation::Constraint> = ids
            .iter()
            .filter_map(|i| a.constraint(*i).cloned())
            .collect();
        let error = super::theme::canvas().sketch_failed;
        for c in list {
            let sick = self
                .cons
                .last
                .sick
                .iter()
                .find(|(i, _)| *i == c.id)
                .map(|(_, e)| e.clone());
            for (k, (r, col)) in [(&c.a, CONS_FIRST), (&c.b, CONS_SECOND)]
                .into_iter()
                .enumerate()
            {
                let gone = sick.is_some() && self.relation_local(c.id, k == 1, r).is_none();
                if !gone {
                    if !matches!(r, GeomRef::Face { .. }) {
                        self.draw_geom(painter, rect, r, col);
                    }
                    continue;
                }
                // What is missing, on its component.
                let Some((lo, hi)) = self.asm_box(r.occurrence()) else {
                    continue;
                };
                let middle = Point3::from((lo.coords + hi.coords) / 2.0);
                let Some(at) = self.camera.project(&middle, rect) else {
                    continue;
                };
                let text = format!("{}: Selection {} is gone ({})", c.name, k + 1, r.label());
                let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), error);
                let r = Rect::from_center_size(at, galley.size() + Vec2::splat(8.0));
                painter.rect(
                    r,
                    3.0,
                    super::theme::canvas().label_fill,
                    Stroke::new(1.5, error),
                    egui::StrokeKind::Middle,
                );
                painter.galley(r.min + Vec2::splat(4.0), galley, error);
            }
        }
    }

    /// The label of a focused motion link between its two relationships' glyphs.
    pub(super) fn link_label(&self, painter: &egui::Painter, glyph_at: &[(u32, Pos2)]) {
        let Some(a) = self.assembly() else {
            return;
        };
        let f = &self.cons.focus;
        for l in [f.link_sel, f.link_hover].into_iter().flatten() {
            let Some(l) = a.motion.links.iter().find(|x| x.id == l) else {
                continue;
            };
            let at = |id: u32| glyph_at.iter().find(|(i, _)| *i == id).map(|(_, p)| *p);
            let (Some(p), Some(q)) = (at(l.driver), at(l.driven)) else {
                continue;
            };
            let colours = super::theme::canvas();
            painter.line_segment([p, q], Stroke::new(1.5, colours.highlight));
            let text = match l.kind {
                LinkKind::Rotation => format!("Rotation {:.4}", l.ratio),
                LinkKind::RotationTranslation => {
                    format!("Rotation-Translation {:.4} mm/rad", l.ratio)
                }
                LinkKind::Linear => format!("Linear {:.4}", l.ratio),
                LinkKind::Transitional => "Transitional".to_owned(),
            };
            let galley =
                painter.layout_no_wrap(text, FontId::proportional(12.0), colours.label_text);
            let r = Rect::from_center_size(p + (q - p) / 2.0, galley.size() + Vec2::splat(8.0));
            painter.rect(
                r,
                3.0,
                colours.label_fill,
                Stroke::new(1.0, colours.highlight),
                egui::StrokeKind::Middle,
            );
            painter.galley(r.min + Vec2::splat(4.0), galley, colours.label_text);
        }
    }

    /// A relationship's value label in the view (a dimension's text): `None` when it has
    /// no value. Returns its rectangle.
    pub(super) fn rel_value_label(
        &mut self,
        painter: &egui::Painter,
        c: &relation::Constraint,
        at: Pos2,
        colour: Color32,
    ) -> Option<Rect> {
        let axes = self.relation_axes(c);
        if !super::asm_relations::has_value(c, axes) {
            return None;
        }
        let angle = super::asm_relations::is_angle(c.kind, axes);
        let held = c.holds_value() || (axes && c.locked);
        let v = if held {
            c.value
        } else {
            self.relation_value_now(c).unwrap_or(c.value)
        };
        let text = if angle {
            format!("{:.2}°", v.to_degrees())
        } else {
            format!("{v:.2} mm")
        };
        let text = if held { text } else { format!("({text})") };
        let colours = super::theme::canvas();
        let galley = painter.layout_no_wrap(text, FontId::proportional(12.0), colour);
        let r = Rect::from_center_size(at, galley.size() + Vec2::new(8.0, 4.0));
        painter.rect(
            r,
            2.0,
            colours.label_fill,
            Stroke::new(1.0, colour),
            egui::StrokeKind::Middle,
        );
        painter.galley(r.min + Vec2::new(4.0, 2.0), galley, colour);
        Some(r)
    }

    /// A relationship's right-click menu (rule 17, Inventor's order), the same in the
    /// browser (`under`: the component row it is listed under) and on its glyph.
    pub(super) fn relation_menu(
        &mut self,
        ui: &mut egui::Ui,
        id: u32,
        under: Option<u32>,
        in_view: bool,
    ) -> Option<RelCmd> {
        let c = self.assembly().and_then(|a| a.constraint(id)).cloned()?;
        let mut out = None;
        let mut item = |ui: &mut egui::Ui, text: &str, cmd: RelCmd| {
            if ui.button(text).clicked() {
                out = Some(cmd);
                ui.close();
            }
        };
        let axes = self.relation_axes(&c);
        let valued = super::asm_relations::has_value(&c, axes) || c.kind.joint_value().is_some();
        item(ui, "Edit", RelCmd::Edit(id));
        if valued {
            item(ui, "Drive...", RelCmd::Drive(id));
        }
        if (c.kind.is_joint() && c.kind.joint_value().is_some()) || axes {
            item(
                ui,
                if c.locked { "Unlock" } else { "Lock" },
                RelCmd::Lock(id),
            );
        }
        if super::asm_relations::flipped(&c).is_some() {
            item(ui, "Flip", RelCmd::Flip(id));
        }
        item(
            ui,
            if c.suppressed {
                "Unsuppress"
            } else {
                "Suppress"
            },
            RelCmd::Suppress(id),
        );
        item(ui, "Delete", RelCmd::Delete(id));
        ui.separator();
        if other_half(&c, under).is_some() {
            item(ui, "Other Half", RelCmd::OtherHalf(id, under));
        }
        let two = sides(&c);
        if !two.is_empty() {
            item(ui, "Isolate Components", RelCmd::Isolate(id));
            item(ui, "Show Their Relationships", RelCmd::ShowOthers(id));
            item(ui, "Find in Window", RelCmd::Find(id));
        }
        if valued {
            let angle = super::asm_relations::is_angle(c.kind, axes);
            let v = if c.holds_value() || (axes && c.locked) {
                c.value
            } else {
                self.relation_value_now(&c).unwrap_or(c.value)
            };
            if ui.button("Copy Value").clicked() {
                let text = value_text(v, angle);
                ui.ctx().copy_text(text.clone());
                self.file_status = Some(Ok(format!("Copy Value: {text}")));
                ui.close();
            }
        }
        if in_view {
            ui.separator();
            if ui.button("Hide All").clicked() {
                out = Some(RelCmd::HideAll);
                ui.close();
            }
        }
        out
    }

    /// Runs a relationship menu's command.
    pub(super) fn run_rel_cmd(&mut self, cmd: RelCmd) {
        let constraint =
            |app: &Self, id: u32| app.assembly().and_then(|a| a.constraint(id)).cloned();
        match cmd {
            RelCmd::Edit(id) => self.edit_constraint(id),
            RelCmd::Drive(id) => self.open_drive(id),
            RelCmd::Lock(id) => self.toggle_relation_lock(id),
            RelCmd::Flip(id) => self.flip_relation(id),
            RelCmd::Suppress(id) => {
                for c in self.constraints_with(id) {
                    self.toggle_constraint_suppress(c);
                }
            }
            RelCmd::Delete(_) if self.reps_refuse_structure() => {}
            RelCmd::Delete(id) => {
                for c in self.constraints_with(id) {
                    self.delete_constraint(c);
                }
            }
            RelCmd::OtherHalf(id, under) => {
                let Some(c) = constraint(self, id) else {
                    return;
                };
                let Some(to) = other_half(&c, under) else {
                    self.file_status = Some(Ok(
                        "Other Half: the other side is the assembly's own origin".into(),
                    ));
                    return;
                };
                self.select_relation(id, Some(to));
            }
            RelCmd::Isolate(id) => {
                let Some(c) = constraint(self, id) else {
                    return;
                };
                self.isolate(Some(sides(&c)));
                self.file_status = Some(Ok(format!(
                    "Isolate Components: {} and its components; Undo Isolate in a component's menu shows the rest",
                    c.name
                )));
            }
            RelCmd::ShowOthers(id) => {
                let Some(c) = constraint(self, id) else {
                    return;
                };
                for o in sides(&c) {
                    self.show_relationships_of(o, false);
                }
                self.file_status = Some(Ok(
                    "Show: the relationships of both components (Hide All takes them away)".into(),
                ));
            }
            RelCmd::Find(id) => {
                let Some(c) = constraint(self, id) else {
                    return;
                };
                let mut b: Option<(Point3, Point3)> = None;
                for o in sides(&c) {
                    if let Some((lo, hi)) = self.asm_box(o) {
                        b = Some(match b {
                            Some((l, h)) => (l.inf(&lo), h.sup(&hi)),
                            None => (lo, hi),
                        });
                    }
                }
                if let Some((lo, hi)) = b {
                    let before = self.camera.clone();
                    self.camera.fit(lo, hi);
                    self.view_cube.animate(before, &mut self.camera);
                }
            }
            RelCmd::HideAll => self.hide_relationships(),
        }
    }

    /// Selects relationship `id` alone and opens the browser at its row (under component
    /// `under`, else under its first component).
    pub(super) fn select_relation(&mut self, id: u32, under: Option<u32>) {
        self.cons.selected = Some(id);
        self.cons.more.clear();
        self.cons.focus.link_sel = None;
        self.asm.sel.clear();
        self.asm.sub.clear();
        let under = under.or_else(|| {
            let c = self.assembly()?.constraint(id)?;
            sides(c).first().copied()
        });
        self.cons.focus.reveal = Some(Reveal {
            id,
            under,
            frames: 6,
        });
    }

    /// The browser's end of a frame: a reveal not reached is given up after a few frames.
    pub(super) fn rel_reveal_tick(&mut self) {
        if let Some(r) = self.cons.focus.reveal.as_mut() {
            if r.frames == 0 {
                self.cons.focus.reveal = None;
            } else {
                r.frames -= 1;
            }
        }
    }

    /// The component whose node the browser must unfold for a reveal.
    pub(super) fn rel_reveal_under(&self) -> Option<u32> {
        self.cons.focus.reveal.and_then(|r| r.under)
    }

    /// Whether the row of `id` listed under `under` is the one to scroll to (taken once).
    pub(super) fn rel_reveal_take(&mut self, id: u32, under: Option<u32>) -> bool {
        match self.cons.focus.reveal {
            Some(r) if r.id == id && r.under == under => {
                self.cons.focus.reveal = None;
                true
            }
            _ => false,
        }
    }
}

/// A link's ratio as its panel shows it: the size (Rotation-Translation as
/// the distance per turn, mm) and whether it runs in reverse.
pub(super) fn shown_ratio(kind: LinkKind, ratio: Real) -> (Real, bool) {
    let per = if kind == LinkKind::RotationTranslation {
        std::f64::consts::TAU
    } else {
        1.0
    };
    (ratio.abs() * per, ratio < 0.0)
}

/// The stored ratio from what the panel shows (the inverse of `shown_ratio`).
pub(super) fn stored_ratio(kind: LinkKind, shown: Real, reverse: bool) -> Real {
    let per = if kind == LinkKind::RotationTranslation {
        std::f64::consts::TAU
    } else {
        1.0
    };
    let r = shown.abs() / per;
    if reverse { -r } else { r }
}

impl CadCraftApp {
    /// Properties of the motion link selected in the browser (spec 3.1 §3.2c):
    /// its kind, the two relationships it ties, the ratio as a field and the
    /// direction, Suppress, Edit... and Delete. False when no link is selected.
    pub(super) fn motion_link_properties(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(id) = self.cons.focus.link_sel else {
            return false;
        };
        let Some(a) = self.assembly() else {
            return false;
        };
        let Some(l) = a.motion.links.iter().find(|l| l.id == id).cloned() else {
            return false;
        };
        let name = |c: u32| {
            a.constraint(c)
                .map_or_else(|| format!("#{c}"), |c| c.name.clone())
        };
        let (driver, driven) = (name(l.driver), name(l.driven));
        let cam = l
            .cam
            .and_then(|o| a.find(o))
            .map_or_else(|| "?".to_owned(), |o| o.name.clone());
        let kind = match l.kind {
            LinkKind::Rotation => "Rotation",
            LinkKind::RotationTranslation => "Rotation-Translation",
            LinkKind::Linear => "Linear",
            LinkKind::Transitional => "Transitional",
        };
        ui.label(egui::RichText::new(format!("{kind} link")).strong());
        let mut ratio_now = None;
        let mut edit = false;
        let mut delete = false;
        let mut suppress = None;
        egui::Grid::new("motion_link_props")
            .num_columns(2)
            .min_col_width(super::panels::label_width(ui.ctx()))
            .show(ui, |ui| {
                super::panels::plabel(ui, "Type");
                ui.label(kind);
                ui.end_row();
                if l.kind == LinkKind::Transitional {
                    super::panels::plabel(ui, "Cam");
                    ui.label(&cam);
                    ui.end_row();
                    super::panels::plabel(ui, "Driven");
                    ui.label(&driven);
                    ui.end_row();
                } else {
                    super::panels::plabel(ui, "Driver");
                    ui.label(&driver);
                    ui.end_row();
                    super::panels::plabel(ui, "Driven");
                    ui.label(&driven);
                    ui.end_row();
                    let (mut v, mut reverse) = shown_ratio(l.kind, l.ratio);
                    let per_turn = l.kind == LinkKind::RotationTranslation;
                    super::panels::plabel(
                        ui,
                        if per_turn {
                            "Distance per turn"
                        } else {
                            "Ratio"
                        },
                    );
                    let field = super::valuefield::ExprValue::new(&mut v).suffix(if per_turn {
                        " mm"
                    } else {
                        ""
                    });
                    let mut changed = ui.add(field).changed();
                    ui.end_row();
                    super::panels::plabel(ui, "Solution");
                    ui.horizontal(|ui| {
                        changed |= ui
                            .selectable_value(&mut reverse, false, "Forward")
                            .changed();
                        changed |= ui.selectable_value(&mut reverse, true, "Reverse").changed();
                    });
                    ui.end_row();
                    if changed && v.abs() > 1e-12 {
                        ratio_now = Some(stored_ratio(l.kind, v, reverse));
                    }
                }
            });
        let mut off = l.suppressed;
        if ui.checkbox(&mut off, "Suppress").changed() {
            suppress = Some(off);
        }
        ui.horizontal(|ui| {
            edit = ui.button("Edit...").clicked();
            delete = ui.button("Delete").clicked();
        });
        if let Some(r) = ratio_now {
            // The driven side stays where it stands at the driver's present value.
            let values = self.assembly().and_then(|a| {
                let (cx, cy) = (
                    a.constraint(l.driver)?.clone(),
                    a.constraint(l.driven)?.clone(),
                );
                Some((
                    self.relation_value(&cx).unwrap_or(cx.value),
                    self.relation_value(&cy).unwrap_or(cy.value),
                ))
            });
            if let Some((vx, vy)) = values {
                self.edit_assembly("Motion Link", |a| {
                    if let Some(k) = a.motion.links.iter_mut().find(|k| k.id == id) {
                        k.ratio = r;
                        k.offset = vy - r * vx;
                        k.last = Some(vx);
                    }
                });
            }
        }
        if let Some(s) = suppress {
            self.edit_assembly("Motion Link", |a| {
                if let Some(k) = a.motion.links.iter_mut().find(|k| k.id == id) {
                    k.suppressed = s;
                }
            });
        }
        if edit {
            self.edit_motion_link(id);
        }
        if delete {
            self.edit_assembly("Motion Link", |a| a.motion.links.retain(|k| k.id != id));
            self.cons.focus.link_sel = None;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::assembly::relation::{Constraint, ConstraintKind, OriginItem};

    fn on(occurrence: u32) -> GeomRef {
        GeomRef::Origin {
            occurrence,
            sub: Vec::new(),
            item: OriginItem::XyPlane,
        }
    }

    #[test]
    fn other_half_goes_to_the_other_component() {
        let c = Constraint::new(ConstraintKind::Mate, on(1), on(2));
        assert_eq!(other_half(&c, Some(1)), Some(2));
        assert_eq!(other_half(&c, Some(2)), Some(1));
        // From the folder or the view: the second side.
        assert_eq!(other_half(&c, None), Some(2));
        // The assembly's origin has no row of its own.
        let g = Constraint::new(ConstraintKind::Flush, on(3), on(ASSEMBLY));
        assert_eq!(other_half(&g, Some(3)), None);
        assert_eq!(other_half(&g, None), Some(3));
        assert_eq!(sides(&g), vec![3]);
        assert_eq!(sides(&c), vec![1, 2]);
    }

    #[test]
    fn the_folder_filter_keeps_its_kind() {
        let mate = Constraint::new(ConstraintKind::Mate, on(1), on(2));
        let joint = Constraint::new(ConstraintKind::Rotational, on(1), on(2));
        assert!(RelFilter::Constraints.keeps(&mate, false));
        assert!(!RelFilter::Constraints.keeps(&joint, false));
        assert!(RelFilter::Joints.keeps(&joint, false));
        assert!(RelFilter::Sick.keeps(&mate, true));
        assert!(!RelFilter::Sick.keeps(&mate, false));
        let mut off = mate.clone();
        off.suppressed = true;
        assert!(RelFilter::Suppressed.keeps(&off, false));
        assert!(RelFilter::All.keeps(&joint, false));
    }

    #[test]
    fn a_link_ratio_round_trips_through_its_panel() {
        for kind in [
            LinkKind::Rotation,
            LinkKind::RotationTranslation,
            LinkKind::Linear,
        ] {
            for r in [2.0, -0.5, 31.831] {
                let (v, rev) = shown_ratio(kind, r);
                assert!(v > 0.0);
                assert!((stored_ratio(kind, v, rev) - r).abs() < 1e-12);
            }
        }
        let (v, _) = shown_ratio(LinkKind::RotationTranslation, 1.0);
        assert!((v - std::f64::consts::TAU).abs() < 1e-12);
    }

    #[test]
    fn copied_values_read_as_typed() {
        assert_eq!(value_text(12.5, false), "12.5 mm");
        assert_eq!(value_text(std::f64::consts::FRAC_PI_2, true), "90 deg");
    }
}
