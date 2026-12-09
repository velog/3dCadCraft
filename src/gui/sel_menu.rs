//! The right-click menu of what is selected in the part (rule 17,
//! `docs/spec/2.0-part-commands.md` §3.9): every command that can take the
//! selection, grouped as Inventor groups them; starting one fills its first
//! input with the selection. A right click on something not selected
//! selects it first (as Inventor does).

use eframe::egui;

use super::CadCraftApp;
use super::part_planned::PartPlanned as Pp;
use super::ribbon::Action;
use super::select::SelItem;
use crate::kernel::{FaceId, Point3, Surface};
use crate::part::{LineRef, PlaneRef, PointRef};

/// What the selection is, for its menu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SelKind {
    PlanarFace,
    CurvedFace,
    Edge,
    StraightEdge,
    /// A free edge of a sheet metal part's sheet (a flange can stand on it).
    SheetEdge,
    /// A sheet metal part's thickness edge where two flanges meet.
    SheetCorner,
    Vertex,
    Solid,
    SurfaceBody,
    Sketch,
    WorkPlane,
    WorkAxis,
    WorkPoint,
    /// Items of different kinds: only what takes any of them.
    Mixed,
}

/// One entry of the menu.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Entry {
    NewSketch,
    PressPull,
    Hole,
    Slot,
    Shell,
    FaceDraft,
    Thread,
    Thicken,
    DeleteFace,
    MoveBodies,
    Fillet,
    Chamfer,
    /// Sheet metal Flange on the selected sheet edges.
    Flange,
    /// Sheet metal Hem on the selected sheet edges.
    Hem,
    /// Sheet metal Corner Seam at the selected corner.
    CornerSeam,
    WorkPlane,
    WorkAxis,
    WorkPoint,
    Combine,
    Split,
    Extrude,
    Revolve,
    /// Sweep / Coil / Rib with the sketch as their profile (rule 17).
    Sweep,
    Coil,
    Rib,
    EditSketch,
    /// Sketch Doctor on the sketch (spec 1.9a).
    SketchDoctor,
    EditFeature,
    LookAt,
    /// Export Face As: the selected planar faces as DXF / SVG.
    ExportFace,
    /// Recognize Features of the imported bodies (spec 7.7b).
    RecognizeFeatures,
    /// Find Errors of the selected bodies (Repair Bodies, spec 7.7d).
    FindErrors,
    /// Visibility of the selected bodies (of the bodies of selected faces); Alt+V.
    Visibility,
    Planned(Pp),
    Separator,
}

impl Entry {
    fn label(self) -> &'static str {
        match self {
            Entry::NewSketch => "New Sketch",
            Entry::PressPull => "Extrude (Press/Pull)",
            Entry::Hole => "Hole",
            Entry::Slot => "Slot",
            Entry::Shell => "Shell (remove these faces)",
            Entry::FaceDraft => "Face Draft",
            Entry::Thread => "Thread",
            Entry::Thicken => "Thicken/Offset",
            Entry::DeleteFace => "Delete Face",
            Entry::MoveBodies => "Move Bodies",
            Entry::Fillet => "Fillet",
            Entry::Chamfer => "Chamfer",
            Entry::Flange => "Flange",
            Entry::Hem => "Hem",
            Entry::CornerSeam => "Corner Seam",
            Entry::WorkPlane => "Work Plane",
            Entry::WorkAxis => "Work Axis",
            Entry::WorkPoint => "Work Point",
            Entry::Combine => "Combine",
            Entry::Split => "Split",
            Entry::Extrude => "Extrude",
            Entry::Revolve => "Revolve",
            Entry::Sweep => "Sweep",
            Entry::Coil => "Coil",
            Entry::Rib => "Rib",
            Entry::EditSketch => "Edit Sketch",
            Entry::SketchDoctor => "Sketch Doctor",
            Entry::EditFeature => "Edit Feature",
            Entry::LookAt => "Look At",
            Entry::ExportFace => "Export Face As...",
            Entry::RecognizeFeatures => "Recognize Features",
            Entry::FindErrors => "Find Errors",
            Entry::Visibility => "Visibility (Alt+V)",
            Entry::Planned(p) => p.title(),
            Entry::Separator => "",
        }
    }
}

use Entry as E;

/// Draws `list` as menu rows (icons, separators only between groups, a
/// separator after the last row) and returns the entry clicked; the menu
/// is closed then. The view's selection menu and the browser's menu of a
/// sketch both draw their commands through it.
pub(super) fn menu_rows(
    ui: &mut egui::Ui,
    list: &[Entry],
    available: impl Fn(Entry) -> bool,
) -> Option<Entry> {
    let mut last_sep = true;
    let mut chosen = None;
    for &e in list {
        if e == E::Separator {
            if !last_sep {
                ui.separator();
            }
            last_sep = true;
            continue;
        }
        let mut b = super::icons::menu_item(ui, entry_icon(e), e.label(), available(e));
        if let E::Planned(p) = e {
            b = b.on_hover_text(format!(
                "Opens its panel; the logic comes next (FEATURES {})",
                p.section()
            ));
        }
        if b.clicked() {
            chosen = Some(e);
            ui.close();
        }
        last_sep = false;
    }
    if !last_sep {
        ui.separator();
    }
    chosen
}

/// The browser's menu of a sketch: the view's menu of the same sketch
/// (`entries(SelKind::Sketch, true)`, rule 17), with Edit Sketch left out
/// while the sketch is edited (the browser shows Finish 2D Sketch there).
pub(super) fn browser_sketch_entries(editing: bool) -> Vec<Entry> {
    entries(SelKind::Sketch, true)
        .into_iter()
        .filter(|e| !(editing && *e == E::EditSketch))
        .collect()
}

/// The menu of a selection kind, in Inventor's order (create, modify,
/// work features, edit, view); `one` when a single item is selected.
pub(super) fn entries(kind: SelKind, one: bool) -> Vec<Entry> {
    let mut v = match kind {
        SelKind::PlanarFace => vec![
            E::NewSketch,
            E::PressPull,
            E::Hole,
            E::Slot,
            E::Planned(Pp::Emboss),
            E::Separator,
            E::Shell,
            E::FaceDraft,
            E::Thicken,
            E::DeleteFace,
            E::Planned(Pp::Direct),
            E::Planned(Pp::CopyObject),
            E::Separator,
            E::WorkPlane,
        ],
        SelKind::CurvedFace => vec![
            E::Thread,
            E::Separator,
            E::Shell,
            E::FaceDraft,
            E::Thicken,
            E::DeleteFace,
            E::Planned(Pp::Direct),
            E::Planned(Pp::CopyObject),
            E::Separator,
            E::WorkAxis,
        ],
        SelKind::StraightEdge => vec![
            E::Fillet,
            E::Chamfer,
            E::Separator,
            E::Planned(Pp::Lip),
            E::Planned(Pp::RuleFillet),
            E::Planned(Pp::RuledSurface),
            E::Separator,
            E::WorkAxis,
            E::WorkPoint,
        ],
        // Sheet metal: its own commands first, as Inventor's sheet metal
        // environment offers them, then the part's.
        SelKind::SheetEdge => vec![
            E::Flange,
            E::Hem,
            E::Separator,
            E::Fillet,
            E::Chamfer,
            E::Separator,
            E::WorkAxis,
            E::WorkPoint,
        ],
        SelKind::SheetCorner => vec![
            E::CornerSeam,
            E::Separator,
            E::Fillet,
            E::Chamfer,
            E::Separator,
            E::WorkAxis,
            E::WorkPoint,
        ],
        SelKind::Edge => vec![
            E::Fillet,
            E::Chamfer,
            E::Separator,
            E::Planned(Pp::RuledSurface),
            E::Planned(Pp::Connection),
            E::Separator,
            E::WorkPoint,
        ],
        SelKind::Vertex => vec![E::WorkPoint, E::WorkPlane],
        SelKind::Solid => vec![
            E::Combine,
            E::Split,
            E::MoveBodies,
            E::Planned(Pp::CopyObject),
            E::Planned(Pp::MakeComponents),
            E::Planned(Pp::MakePart),
            E::Separator,
            E::RecognizeFeatures,
            E::Planned(Pp::RepairBodies),
            E::FindErrors,
        ],
        SelKind::SurfaceBody => vec![
            E::Planned(Pp::Stitch),
            E::Planned(Pp::Sculpt),
            E::Thicken,
            E::Planned(Pp::TrimSurface),
            E::Split,
            E::Separator,
            E::Planned(Pp::RepairBodies),
            E::FindErrors,
        ],
        SelKind::Sketch => vec![
            E::EditSketch,
            E::SketchDoctor,
            E::Separator,
            E::Extrude,
            E::Revolve,
            E::Sweep,
            E::Coil,
            E::Rib,
            E::Hole,
            E::Slot,
            E::Planned(Pp::Emboss),
            E::Planned(Pp::Grill),
            E::Planned(Pp::Boss),
            E::Planned(Pp::Rest),
            E::Planned(Pp::SnapFit),
            E::Planned(Pp::SketchDrivenPattern),
        ],
        SelKind::WorkPlane => vec![E::NewSketch, E::Split, E::WorkPlane],
        SelKind::WorkAxis => vec![E::WorkPlane, E::WorkPoint],
        SelKind::WorkPoint => vec![E::WorkPlane, E::WorkAxis],
        SelKind::Mixed => vec![E::Planned(Pp::CopyObject)],
    };
    // A face, an edge or a sketch also edits what made it.
    let edits: &[Entry] = match kind {
        SelKind::PlanarFace => &[E::EditFeature, E::EditSketch, E::LookAt],
        SelKind::CurvedFace
        | SelKind::Edge
        | SelKind::StraightEdge
        | SelKind::SheetEdge
        | SelKind::SheetCorner => &[E::EditFeature],
        _ => &[],
    };
    if one && !edits.is_empty() {
        v.push(E::Separator);
        v.extend_from_slice(edits);
    }
    // Planar faces, one or many, go out as a 2D drawing.
    if kind == SelKind::PlanarFace {
        v.push(E::Separator);
        v.push(E::ExportFace);
    }
    // Bodies, surfaces and faces can be hidden (Inventor: Visibility, Alt+V).
    if matches!(
        kind,
        SelKind::Solid | SelKind::SurfaceBody | SelKind::PlanarFace | SelKind::CurvedFace
    ) {
        v.push(E::Separator);
        v.push(E::Visibility);
    }
    // Commands that take one item only.
    if !one {
        v.retain(|e| !matches!(e, E::NewSketch | E::PressPull | E::LookAt | E::Thread));
    }
    v
}

/// The icon of a selection-menu entry: its command's, found by name
/// ("Shell (remove these faces)" is Shell).
fn entry_icon(e: Entry) -> Option<super::icons::Icon> {
    use super::icons::Icon;
    if e == Entry::NewSketch {
        return Some(Icon::StartSketch);
    }
    let label = e.label();
    let head = label.split(" (").next().unwrap_or(label);
    let head = head.trim_end_matches("...");
    super::commands::COMMANDS
        .iter()
        .find(|c| c.name == head)
        .map(|c| c.icon)
}

impl CadCraftApp {
    /// Whether model face `name` is planar.
    fn face_is_planar(&self, name: &str) -> bool {
        let body = &self.part().body;
        let Some(face) = body.find_face(name).and_then(|f| body.face(f)) else {
            return false;
        };
        let plane = body
            .surface(face.facet_of.unwrap_or(face.surface))
            .is_some_and(|s| matches!(s, Surface::Plane(_)));
        // Free-form faces carry a placeholder plane: the mesh's normals tell (all parallel).
        let flat = face.mesh.as_ref().is_none_or(|m| {
            let Some(n0) = m.normals.first() else {
                return true;
            };
            m.normals.iter().all(|n| n.dot(n0) > 1.0 - 1e-6)
        });
        plane && flat
    }

    /// A point on face `name` (for commands that want the click point).
    fn face_point(&self, name: &str) -> Option<(FaceId, Point3)> {
        let body = &self.part().body;
        let f = body.find_face(name)?;
        let r = crate::part::shell::face_ref(body, f, None)?;
        Some((f, Point3::from(r.hint)))
    }

    /// The kind of one item.
    fn item_kind(&self, item: &SelItem) -> SelKind {
        let part = self.part();
        match item {
            SelItem::Face(n) if self.face_is_planar(n) => SelKind::PlanarFace,
            SelItem::Face(_) => SelKind::CurvedFace,
            SelItem::Edge(e) if self.sm_sheet_edge_of(*e).is_some() => SelKind::SheetEdge,
            SelItem::Edge(e) if self.sm_corner_of(*e).is_some() => SelKind::SheetCorner,
            SelItem::Edge(e) if crate::part::select::edge_is_straight(&part.body, *e) => {
                SelKind::StraightEdge
            }
            SelItem::Edge(_) => SelKind::Edge,
            SelItem::Vertex(_) | SelItem::Point(..) => SelKind::Vertex,
            SelItem::Body(n) if crate::part::select::body_is_surface(&part.body, n) => {
                SelKind::SurfaceBody
            }
            SelItem::Body(_) => SelKind::Solid,
            SelItem::Sketch(_) => SelKind::Sketch,
            SelItem::Feature(id) if part.work.axes.contains_key(id) => SelKind::WorkAxis,
            SelItem::Feature(id) if part.work.points.contains_key(id) => SelKind::WorkPoint,
            SelItem::Feature(_) => SelKind::WorkPlane,
        }
    }

    /// The kind of the whole selection (`None`: nothing selected).
    pub(super) fn selection_kind(&self) -> Option<SelKind> {
        let mut kinds = self.sel.iter().map(|x| self.item_kind(x));
        let first = kinds.next()?;
        // Straight and curved edges together are edges; planar and curved
        // faces together are curved faces (the commands both take).
        Some(
            kinds.fold(first, |a, b| match (a, b) {
                _ if a == b => a,
                (
                    SelKind::SheetEdge | SelKind::SheetCorner,
                    SelKind::SheetEdge | SelKind::SheetCorner,
                )
                | (
                    SelKind::Edge | SelKind::StraightEdge,
                    SelKind::SheetEdge | SelKind::SheetCorner,
                )
                | (
                    SelKind::SheetEdge | SelKind::SheetCorner,
                    SelKind::Edge | SelKind::StraightEdge,
                ) => SelKind::StraightEdge,
                (SelKind::Edge | SelKind::StraightEdge, SelKind::Edge | SelKind::StraightEdge) => {
                    SelKind::Edge
                }
                (
                    SelKind::PlanarFace | SelKind::CurvedFace,
                    SelKind::PlanarFace | SelKind::CurvedFace,
                ) => SelKind::CurvedFace,
                _ => SelKind::Mixed,
            }),
        )
    }

    /// The bodies of the selection: selected bodies, and the bodies of selected faces.
    fn bodies_of_selection(&self) -> Vec<String> {
        let body = &self.part().body;
        let mut out: Vec<String> = Vec::new();
        for x in &self.sel {
            let name = match x {
                SelItem::Body(b) => Some(b.clone()),
                SelItem::Face(n) => body
                    .find_face(n)
                    .and_then(|f| crate::part::select::body_of_face(body, f)),
                _ => None,
            };
            if let Some(n) = name
                && !out.contains(&n)
            {
                out.push(n);
            }
        }
        out
    }

    /// Visibility (Alt+V): each body of the selection is hidden, or shown when it was hidden
    /// (a hidden body picked in the browser comes back). One Undo step.
    pub(super) fn toggle_selection_visibility(&mut self) {
        let bodies = self.bodies_of_selection();
        if bodies.is_empty() {
            return;
        }
        self.checkpoint("Visibility");
        let part = self.part_mut();
        for b in &bodies {
            if let Some(i) = part.hidden_bodies.iter().position(|h| h == b) {
                part.hidden_bodies.remove(i);
            } else {
                part.hidden_bodies.push(b.clone());
            }
        }
        // A hidden body cannot stay selected in the view.
        let hidden = self.part().hidden_bodies.clone();
        let keep: Vec<bool> = {
            let body = &self.part().body;
            self.sel
                .iter()
                .map(|x| match x {
                    SelItem::Face(n) => body
                        .find_face(n)
                        .and_then(|f| crate::part::select::body_of_face(body, f))
                        .is_none_or(|b| !hidden.contains(&b)),
                    _ => true,
                })
                .collect()
        };
        let mut k = keep.into_iter();
        self.sel.retain(|_| k.next().unwrap_or(true));
        self.scene_dirty = true;
    }

    /// Show All Bodies: every hidden body of the part visible again.
    pub(super) fn show_all_bodies(&mut self) {
        if self.part().hidden_bodies.is_empty() {
            return;
        }
        self.checkpoint("Show All Bodies");
        self.part_mut().hidden_bodies.clear();
        self.scene_dirty = true;
    }

    /// A right click on an item that is not selected selects it (alone).
    pub(super) fn select_for_menu(&mut self, item: Option<SelItem>) {
        if let Some(item) = item
            && !self.sel.contains(&item)
        {
            self.sel = vec![item];
            self.face_sel = None;
            self.edge_sel = None;
        }
    }

    /// The selection's commands (top of the right-click menu).
    pub(super) fn selection_menu(&mut self, ui: &mut egui::Ui) {
        let Some(kind) = self.selection_kind() else {
            return;
        };
        let list = entries(kind, self.sel.len() == 1);
        if let Some(e) = menu_rows(ui, &list, |e| self.entry_available(e)) {
            self.run_entry(e);
        }
    }

    /// Runs entry `e` of a sketch's menu with sketch `i` as the selection
    /// (the browser's menu of a sketch, rule 17).
    pub(super) fn run_sketch_entry(&mut self, i: usize, e: Entry) {
        if i >= self.part().sketches.len() {
            return;
        }
        self.sel = vec![SelItem::Sketch(i)];
        self.face_sel = None;
        self.edge_sel = None;
        self.selection = super::Selection::Sketch(i);
        self.run_entry(e);
    }

    /// Whether entry `e` can run on the selection now.
    fn entry_available(&self, e: Entry) -> bool {
        match (e, self.sel.first()) {
            (E::EditFeature, Some(SelItem::Face(n))) => self.face_feature(n).is_some(),
            (E::EditFeature, Some(SelItem::Edge(x))) => self.edge_feature(*x).is_some(),
            (E::CornerSeam, _) => self.sel.len() == 1,
            (E::EditSketch, Some(SelItem::Face(n))) => self.face_sketch(n).is_some(),
            (E::Combine, _) => self.part().body.solids().filter(|(_, s)| !s.open).count() > 1,
            _ => true,
        }
    }

    /// The sketch of the feature that made face `name`.
    fn face_sketch(&self, name: &str) -> Option<usize> {
        let k = self.face_feature(name)?;
        let id = self.part().features[k].sketch()?.to_owned();
        self.part().sketches.iter().position(|s| s.id == id)
    }

    /// Runs entry `e` with the selection as its input.
    pub(super) fn run_entry(&mut self, e: Entry) {
        let sel = self.sel.clone();
        let first = sel.first().cloned();
        let faces: Vec<String> = sel
            .iter()
            .filter_map(|x| match x {
                SelItem::Face(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        match e {
            E::NewSketch => {
                let plane = match &first {
                    Some(SelItem::Face(n)) => Some(PlaneRef::Face(n.clone())),
                    Some(SelItem::Feature(id)) => Some(PlaneRef::Work(id.clone())),
                    _ => None,
                };
                if let Some(p) = plane {
                    self.sel.clear();
                    self.mode = super::Mode::PickPlane(super::PickPurpose::NewSketch);
                    self.plane_picked(p);
                }
            }
            E::PressPull => {
                if let Some(SelItem::Face(n)) = first {
                    let at = self.face_sel.as_ref().map_or(egui::Pos2::ZERO, |s| s.1);
                    self.sel.clear();
                    self.press_pull(n, at);
                }
            }
            E::Hole => self.apply(Action::Hole),
            E::Slot => self.apply(Action::Slot),
            E::ExportFace => self.export_face_start(),
            E::RecognizeFeatures => self.recognize_start(),
            E::FindErrors => self.repair_start(true),
            E::Shell => self.apply(Action::Shell),
            E::FaceDraft => {
                self.apply(Action::Draft);
                for n in &faces {
                    if let Some((f, at)) = self.face_point(n)
                        && let Some(d) = self.draft_draft.as_mut()
                    {
                        let keep = d.input;
                        d.input = super::draft::DraftInput::Faces;
                        self.draft_pick(super::draft::DraftPick::Face(f, at));
                        if let Some(d) = self.draft_draft.as_mut() {
                            d.input = keep;
                        }
                    }
                }
            }
            E::Thread => {
                self.apply(Action::Thread);
                if let Some(n) = faces.first()
                    && let Some((f, at)) = self.face_point(n)
                {
                    self.thread_pick(f, at);
                }
            }
            E::Thicken => self.apply(Action::Thicken),
            E::DeleteFace => self.apply(Action::DeleteFace),
            E::MoveBodies => self.apply(Action::MoveBodies),
            E::Fillet => self.apply(Action::Fillet),
            E::Chamfer => self.apply(Action::Chamfer),
            E::Flange | E::Hem | E::CornerSeam => {
                let edges: Vec<crate::kernel::EdgeId> = sel
                    .iter()
                    .filter_map(|x| match x {
                        SelItem::Edge(e) => Some(*e),
                        _ => None,
                    })
                    .collect();
                self.sel.clear();
                self.sm_start_with_edges(
                    match e {
                        E::Flange => Action::SmFlange,
                        E::Hem => Action::SmHem,
                        _ => Action::SmCornerSeam,
                    },
                    &edges,
                );
            }
            E::WorkPlane | E::WorkAxis | E::WorkPoint => {
                let action = match e {
                    E::WorkAxis => Action::WorkAxis,
                    E::WorkPoint => Action::WorkPoint,
                    _ => Action::WorkPlane,
                };
                self.apply(action);
                for x in &sel {
                    if let Some(input) = self.work_input(x)
                        && let Some(d) = self.work_draft.as_mut()
                    {
                        d.pick(input);
                    }
                }
                self.sel.clear();
            }
            E::Combine => self.apply(Action::Combine),
            E::Split => {
                self.apply(Action::Split);
                let pick = match &first {
                    Some(SelItem::Feature(id)) => Some(super::combine_split::BodyPick::Plane(
                        PlaneRef::Work(id.clone()),
                    )),
                    Some(SelItem::Body(n))
                        if crate::part::select::body_is_surface(&self.part().body, n) =>
                    {
                        Some(super::combine_split::BodyPick::Surface(n.clone()))
                    }
                    _ => None,
                };
                if let Some(p) = pick {
                    self.body_cmd_pick(p);
                }
            }
            E::Extrude | E::Revolve | E::Sweep | E::Coil | E::Rib => {
                if let Some(SelItem::Sketch(i)) = first {
                    self.selection = super::Selection::Sketch(i);
                }
                self.apply(match e {
                    E::Extrude => Action::Extrude,
                    E::Revolve => Action::Revolve,
                    E::Sweep => Action::Sweep,
                    E::Coil => Action::Coil,
                    _ => Action::Rib,
                });
                // The sketch is now the command's input, drawn in its
                // selector's colour: its selection highlight (every curve
                // blue) would hide which profile was taken (rule 23).
                if matches!(e, E::Sweep | E::Coil | E::Rib) {
                    self.sel.clear();
                }
            }
            E::EditSketch => {
                let i = match &first {
                    Some(SelItem::Sketch(i)) => Some(*i),
                    Some(SelItem::Face(n)) => self.face_sketch(n),
                    _ => None,
                };
                if let Some(i) = i {
                    self.sel.clear();
                    self.edit_sketch(i);
                }
            }
            E::SketchDoctor => {
                if let Some(SelItem::Sketch(i)) = &first {
                    let i = *i;
                    self.sel.clear();
                    self.sketch_doctor_on(i);
                }
            }
            E::EditFeature => {
                let k = match &first {
                    Some(SelItem::Face(n)) => self.face_feature(n),
                    Some(SelItem::Edge(x)) => self.edge_feature(*x),
                    _ => None,
                };
                if let Some(k) = k {
                    self.sel.clear();
                    self.edit_feature_dialog(k);
                }
            }
            E::LookAt => {
                if let Some(SelItem::Face(n)) = first {
                    self.look_at_face(n);
                }
            }
            E::Visibility => self.toggle_selection_visibility(),
            E::Planned(p) => self.start_part_planned(p),
            E::Separator => {}
        }
    }

    /// A selected item as a work feature input.
    fn work_input(&self, x: &SelItem) -> Option<super::work::WpInput> {
        use super::work::WpInput;
        let body = &self.part().body;
        match x {
            SelItem::Face(n) if self.face_is_planar(n) => {
                Some(WpInput::Plane(PlaneRef::Face(n.clone())))
            }
            SelItem::Edge(e) if crate::part::select::edge_is_straight(body, *e) => body
                .edge(*e)
                .and_then(|x| x.name.clone())
                .map(|n| WpInput::Line(LineRef::Edge(n))),
            SelItem::Vertex(n) => Some(WpInput::Point(PointRef::Vertex(n.clone()))),
            SelItem::Feature(id) if self.part().work.axes.contains_key(id) => {
                Some(WpInput::Line(LineRef::Work(id.clone())))
            }
            SelItem::Feature(id) if self.part().work.points.contains_key(id) => {
                Some(WpInput::Point(PointRef::Work(id.clone())))
            }
            SelItem::Feature(id) => Some(WpInput::Plane(PlaneRef::Work(id.clone()))),
            _ => None,
        }
    }
}

impl CadCraftApp {
    /// Export Face As: the selected faces' outline, then the file dialog
    /// (DXF or SVG by the extension typed).
    pub(super) fn export_face_start(&mut self) {
        let faces: Vec<String> = self
            .sel
            .iter()
            .filter_map(|x| match x {
                SelItem::Face(n) => Some(n.clone()),
                _ => None,
            })
            .collect();
        if faces.is_empty() {
            self.file_status = Some(Err(
                "Export Face As: select one or more planar faces first (Shift or Ctrl + click adds)"
                    .into(),
            ));
            return;
        }
        match crate::part::face_export::outline(&self.part().body, &faces) {
            Ok(o) => {
                self.face_export = Some(o);
                self.open_dialog(super::files::DialogPurpose::ExportFace);
            }
            Err(e) => self.file_status = Some(Err(format!("Export Face As: {e}"))),
        }
    }

    /// Writes the waiting outline to `path` (atomic).
    pub(super) fn export_face_to(&mut self, path: &std::path::Path) {
        use crate::part::face_export::{self, FaceFormat};
        let Some(o) = self.face_export.take() else {
            return;
        };
        let format = FaceFormat::of_path(path).unwrap_or(FaceFormat::Dxf);
        let text = face_export::text(&o, format);
        self.file_status = Some(
            crate::diagnostics::write_atomic(path, text.as_bytes())
                .map(|()| {
                    format!(
                        "Face exported to {} ({:.1} x {:.1} mm)",
                        path.display(),
                        o.size[0],
                        o.size[1]
                    )
                })
                .map_err(|e| format!("Export Face As: {e}")),
        );
        log::info!("Export Face As: {}", path.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every kind has commands; one-item commands leave a multi-selection;
    /// a face and an edge also edit their feature.
    #[test]
    fn menus_by_kind() {
        for k in [
            SelKind::PlanarFace,
            SelKind::CurvedFace,
            SelKind::Edge,
            SelKind::StraightEdge,
            SelKind::SheetEdge,
            SelKind::SheetCorner,
            SelKind::Vertex,
            SelKind::Solid,
            SelKind::SurfaceBody,
            SelKind::Sketch,
            SelKind::WorkPlane,
            SelKind::WorkAxis,
            SelKind::WorkPoint,
            SelKind::Mixed,
        ] {
            assert!(entries(k, true).iter().any(|e| *e != E::Separator), "{k:?}");
        }
        let one = entries(SelKind::PlanarFace, true);
        assert!(one.contains(&E::NewSketch) && one.contains(&E::EditFeature));
        let many = entries(SelKind::PlanarFace, false);
        assert!(!many.contains(&E::NewSketch) && many.contains(&E::Shell));
        assert!(entries(SelKind::StraightEdge, true).contains(&E::Fillet));
        // A sheet edge offers Flange first, then Hem, then the part's blends.
        let sheet = entries(SelKind::SheetEdge, true);
        assert_eq!(&sheet[..2], &[E::Flange, E::Hem]);
        assert!(sheet.contains(&E::Fillet) && sheet.contains(&E::Chamfer));
        assert_eq!(entries(SelKind::SheetCorner, true)[0], E::CornerSeam);
        assert!(entries(SelKind::CurvedFace, true).contains(&E::Thread));
        assert!(entries(SelKind::Solid, false).contains(&E::Combine));
        // Every command whose first input is a sketch profile (rule 17).
        let sketch = entries(SelKind::Sketch, true);
        for e in [E::Extrude, E::Revolve, E::Sweep, E::Coil, E::Rib] {
            assert!(sketch.contains(&e), "{e:?}");
            assert!(entry_icon(e).is_some(), "{e:?} has its command's icon");
        }
    }

    /// The browser's menu of a sketch offers what the view's menu of the
    /// same sketch does (rule 17); while edited it has Finish instead of
    /// Edit Sketch.
    #[test]
    fn browser_sketch_menu_is_the_views() {
        assert_eq!(
            browser_sketch_entries(false),
            entries(SelKind::Sketch, true)
        );
        let editing = browser_sketch_entries(true);
        assert!(!editing.contains(&E::EditSketch));
        for e in [
            E::Extrude,
            E::Revolve,
            E::Sweep,
            E::Coil,
            E::Rib,
            E::SketchDoctor,
        ] {
            assert!(editing.contains(&e), "{e:?}");
        }
    }
}
