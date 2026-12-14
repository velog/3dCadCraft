//! Desktop GUI: egui panels + a wgpu-rendered 3D viewport.
//!
//! Only compiled with the `gui` feature. The window follows Inventor's layout
//! so users can migrate without relearning (see `docs/UI.md`): Quick Access
//! bar and File menu, ribbon with tabs, Model Browser (left), Properties
//! (right), ViewCube, status bar, Inventor mouse profile and function keys.
//!
//! ## State
//!
//! The single source of truth is [`Project`]; the GUI edits its active part
//! ([`PartDocument`]) through `part::` operations. Every user action records
//! a snapshot in [`History`] first, which gives Undo/Redo (Ctrl+Z / Ctrl+Y).
//!
//! ## Sketch workflow (Inventor's Start 2D Sketch)
//!
//! *Start 2D Sketch* (S) → origin planes appear, faces highlight under the
//! mouse → click one → the sketch is created with projected origin and face
//! edges, the view turns to look at it, the Sketch tab opens → edit →
//! *Finish Sketch*. Sketches are listed in the browser (double-click = Edit,
//! right-click = Edit / Redefine / Visibility / Delete), and follow their
//! face when the box is resized.
//!
//! Set `CADCRAFT3D_DEMO=rectangle|slot|tangents|lines` to start with a demo
//! sketch on the box's top face.

mod ai_connector;
mod alias_input;
mod asm_browser;
mod asm_create;
mod asm_features;
mod asm_pattern;
mod asm_pattern_drag;
mod asm_planned;
mod asm_recognize;
mod asm_relations;
mod asm_replace;
mod asm_select;
mod asm_select_modes;
mod assembly;
mod background;
mod beam_picture;
mod beam_window;
mod belt_grid;
mod belt_picture;
mod belt_window;
mod blend;
mod bolted;
mod bolted_calc;
mod bolted_ok;
mod bom;
mod bom_thumbs;
mod breadcrumb;
mod browser_edit;
mod calc_picture;
mod calc_records;
mod calc_window;
mod cam_picture;
mod cam_window;
mod camera;
mod cmd_search;
mod coil_rib;
mod combine_split;
mod command_ui;
mod commands;
mod constrain;
mod cursor_value;
mod delete_face;
mod demos;
mod derive;
mod design_doctor;
mod design_projects;
mod diag;
mod direct_edit;
mod doc_settings;
mod doc_tabs;
mod documents;
mod draft;
mod drawing;
mod drawing_annot;
mod drawing_arrange;
mod drawing_bend;
mod drawing_bom;
mod drawing_break;
mod drawing_breakout;
mod drawing_chamfer;
mod drawing_dim;
mod drawing_dimset;
mod drawing_gdt;
mod drawing_holetable;
mod drawing_orient;
mod drawing_overlay;
mod drawing_participation;
mod drawing_planned;
mod drawing_resources;
mod drawing_revision;
mod drawing_section;
mod drawing_sheet;
mod drawing_sketch;
mod drawing_steps;
mod drawing_styles;
mod drawing_symbols;
mod drawing_text;
mod drive;
mod elem_picture;
mod explain;
mod feature_cmd;
mod file_explorer;
mod files;
mod format_text;
mod frame;
mod frame_analysis;
mod frame_anchor;
mod frame_ctx;
mod frame_drag;
mod frame_edit;
mod frame_joints;
mod frame_list;
mod frame_manip;
mod frame_select;
mod frame_trace;
mod freeform;
mod gear_key;
mod gear_more;
mod gear_picture;
mod gear_window;
mod generated;
mod handbook;
mod hole;
mod hole_dims;
mod hole_panel;
mod home;
mod i18n;
mod icons;
mod if_builder;
mod import;
mod insert_dxf;
mod interference;
mod inventor_keys;
mod iprops;
mod keymap;
mod keys;
mod layout;
mod library;
mod loft;
mod make;
mod manip;
mod material;
mod measure;
mod measure_pick;
mod mech_calc;
mod mech_picture;
mod mini_bar;
mod motion;
mod move_bodies;
mod nav;
mod new_file;
mod overlay;
mod pack;
mod palette;
mod panel_warning;
mod panels;
mod param_link;
mod part_family;
mod part_planned;
mod pattern_dialog;
mod pattern_feature;
mod pin_picture;
mod pin_window;
mod place;
mod plastic;
mod plastic_diagram;
mod presets;
mod project;
mod recognize;
mod rel_focus;
mod renderer;
mod repair;
mod reps;
mod ribbon;
mod sel_menu;
mod select;
mod shaft;
mod sheet_metal;
mod shell;
mod show_dims;
mod simplify;
mod sketch3d;
mod sketch3d_insert;
mod sketch3d_other;
mod sketch3d_plane;
mod sketch3d_view;
mod sketch_doctor;
mod sketch_marking;
mod sketch_text;
mod sketch_tools;
mod sm_planned;
mod smart_drop;
mod spring_picture;
mod spring_window;
mod steps;
mod surface_cmd;
mod sweep;
mod theme;
mod thicken;
mod trim_preview;
mod valuefield;
mod variants;
mod view_nav;
mod view_style;
mod viewcube;
mod work;
mod work_panel;

use eframe::egui::{self, Color32, Key, PointerButton, RichText, Sense};

use crate::command::History;
use crate::command::depth;
use crate::document::{DocumentData, DocumentId, Project, SaveOptions};
use crate::kernel::{Point3, Real, TessellationOptions};
use crate::part::PartSketch;
use crate::part::{OriginPlane, PartDocument, PlaneRef, SketchOptions, SketchPlacement};
use crate::sketch::{Constraint, ConstraintId, EntityId, Style, Vector2};
use crate::sketch::{Point2, PointId, SolveReport, SolveStatus};
use camera::OrbitCamera;
use demos::Demo;
use renderer::{SceneGeometry, ViewportRenderer};
use ribbon::{Action, Tab};
use sketch_tools::{Align, ClickResult, Pick, SketchTools, Snap, Tool};
use viewcube::StandardView;

/// Launches the desktop application, optionally opening a project
/// (`.3dcadcraft` file or unpacked folder).
pub fn run(open: Option<std::path::PathBuf>) -> eframe::Result {
    if let Some(p) = &open {
        log::info!("open at start: {}", p.display());
    }
    let start = layout::startup_window();
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("3DCadCraft")
        .with_inner_size(start.size)
        .with_maximized(start.maximized);
    if let Some(p) = start.pos {
        viewport = viewport.with_position(p);
    }
    let options = eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "3DCadCraft",
        options,
        Box::new(move |cc| {
            let mut app = CadCraftApp::new(cc);
            app.mark_saved();
            if let Some(path) = open {
                app.open_path(&path);
            }
            Ok(Box::new(app))
        }),
    )
}

/// Mouse navigation profiles (Tools → Application Options).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
enum MousePreset {
    /// Inventor defaults: Shift+middle orbit, middle pan, F2/F3/F4 + left.
    Inventor,
    /// Left orbit, right/middle pan (3DCadCraft's original scheme).
    Classic,
}

impl MousePreset {
    fn label(self) -> &'static str {
        match self {
            MousePreset::Inventor => "Standard",
            MousePreset::Classic => "Classic (left = orbit)",
        }
    }
}

/// What the Model Browser has selected; drives the Properties panel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Selection {
    Project,
    Body,
    /// A feature (by index) other than the box, which is `Body`.
    Feature(usize),
    Sketch(usize),
    Document(DocumentId),
}

/// Why the user is picking a plane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickPurpose {
    /// Start 2D Sketch.
    NewSketch,
    /// Redefine sketch #i.
    Redefine(usize),
    /// The sketch plane of a primitive (Box, Cylinder, Sphere, Torus).
    Primitive(crate::part::PrimitiveKind),
}

/// The point of segment `a`–`b` nearest to the line through `o` along `d`.
/// [`closest_on_segment`] for the other GUI modules.
pub(super) fn closest_on_segment_pub(
    a: &Point3,
    b: &Point3,
    o: &Point3,
    d: &crate::kernel::Vector3,
) -> Point3 {
    closest_on_segment(a, b, o, d)
}

fn closest_on_segment(a: &Point3, b: &Point3, o: &Point3, d: &crate::kernel::Vector3) -> Point3 {
    let u = b - a;
    let w = a - o;
    let (uu, ud, dd) = (u.dot(&u), u.dot(d), d.dot(d));
    let (uw, dw) = (u.dot(&w), d.dot(&w));
    let den = uu * dd - ud * ud;
    let s = if den.abs() < 1e-12 * uu.max(1e-12) * dd.max(1e-12) {
        0.0
    } else {
        ((ud * dw - dd * uw) / den).clamp(0.0, 1.0)
    };
    a + u * s
}

/// Interaction mode of the viewport.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Normal,
    PickPlane(PickPurpose),
}

/// The options of a feature command in progress.
#[derive(Clone, Debug)]
enum DraftDef {
    Extrude(crate::part::ExtrudeFeature),
    Revolve(crate::part::RevolveFeature),
}

impl DraftDef {
    fn profiles(&self) -> &Vec<crate::part::ProfileRef> {
        match self {
            DraftDef::Extrude(e) => &e.profiles,
            DraftDef::Revolve(r) => &r.profiles,
        }
    }

    fn profiles_mut(&mut self) -> &mut Vec<crate::part::ProfileRef> {
        match self {
            DraftDef::Extrude(e) => &mut e.profiles,
            DraftDef::Revolve(r) => &mut r.profiles,
        }
    }

    /// Inventor's command name.
    fn command(&self) -> &'static str {
        match self {
            DraftDef::Extrude(_) => "Extrude",
            DraftDef::Revolve(_) => "Revolve",
        }
    }
}

/// The Extrude / Revolve command in progress: its profile sketch, chosen
/// regions and options (Inventor's feature dialog).
#[derive(Clone, Debug)]
struct ExtrudeDraft {
    sketch: usize,
    /// All options; id, name and sketch are assigned on OK.
    def: DraftDef,
    /// Revolve: clicks pick the axis (Inventor's Axis selector) instead of
    /// profiles; also set while no axis has been chosen.
    axis_pick: bool,
    /// Revolve: an axis has been chosen.
    axis_set: bool,
    /// The sketch was made for this command (Press/Pull on a face): Cancel
    /// removes it again.
    temp_sketch: bool,
    /// Edit Feature of this feature index (OK replaces it in place).
    edit: Option<usize>,
    /// The operation seen last frame: a switch to Cut / Intersect turns the
    /// direction into the material (Inventor), see `sync_extrude_direction`.
    last_op: Option<crate::part::Operation>,
    /// The direction was turned by that, not by the user.
    auto_flipped: bool,
    /// The operation follows Predict Boolean Operation (until the user
    /// picks one).
    op_auto: bool,
    /// The inputs the prediction was made for.
    predicted_for: Option<String>,
    /// The panel's breadcrumb (`Sketch1 > Extrusion1`).
    crumbs: breadcrumb::BreadcrumbState,
    /// Made by a primitive command (Box, Cylinder, Sphere, Torus).
    primitive: Option<crate::part::PrimitiveKind>,
}

impl ExtrudeDraft {
    /// A new command on sketch `sketch` with `def` (no edit, axis unset).
    fn new(sketch: usize, def: DraftDef) -> Self {
        Self {
            sketch,
            def,
            axis_pick: false,
            axis_set: false,
            temp_sketch: false,
            edit: None,
            last_op: None,
            auto_flipped: false,
            op_auto: true,
            predicted_for: None,
            crumbs: breadcrumb::BreadcrumbState::at(1),
            primitive: None,
        }
    }
}

/// Something in the model that can be picked in the view.
/// Select Other (Inventor): with the cursor resting where several things
/// overlap, a small control cycles through them.
#[derive(Clone, Debug)]
struct SelectOther {
    /// Where the cursor rested.
    at: egui::Pos2,
    /// Candidates (every category that passes the filters), the default
    /// pick first.
    items: Vec<select::SelItem>,
    /// The current one.
    index: usize,
}

/// The Select Other control at `at` ("2 / 3  Face ...", arrows either side of it) and
/// its keys (Left / Right, Up / Down, Shift + wheel): the step it asks for and whether its
/// name was clicked (take the candidate). Shared by parts and assemblies.
pub(super) fn select_other_chip(
    ctx: &egui::Context,
    rect: egui::Rect,
    at: egui::Pos2,
    index: usize,
    n: usize,
    label: &str,
) -> (i32, bool) {
    let id = egui::Id::new("select_other");
    let size = ctx
        .memory(|m| m.area_rect(id))
        .map_or(egui::vec2(260.0, 30.0), |r| r.size());
    let mut step = 0i32;
    let mut accept = false;
    if let Some(pos) = chip_place(rect, at, size, &floating_windows(ctx)) {
        egui::Area::new(id)
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(3.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            if theme::glyph(ui, theme::Glyph::Left)
                                .on_hover_text("Previous (Left)")
                                .clicked()
                            {
                                step = -1;
                            }
                            if theme::glyph(ui, theme::Glyph::Right)
                                .on_hover_text("Next (Right)")
                                .clicked()
                            {
                                step = 1;
                            }
                            if ui
                                .selectable_label(true, format!("{} / {n}  {label}", index + 1))
                                .on_hover_text("Click to select it")
                                .clicked()
                            {
                                accept = true;
                            }
                        });
                    });
            });
    }
    let keys = select_other_keys(ctx);
    if keys != 0 {
        step = keys;
    }
    (step, accept)
}

/// The rectangles of the floating windows (egui `Window`s, `Order::Middle`) on show.
pub(super) fn floating_windows(ctx: &egui::Context) -> Vec<egui::Rect> {
    ctx.memory(|m| {
        m.areas()
            .visible_layer_ids()
            .into_iter()
            .filter(|l| l.order == egui::Order::Middle)
            .filter_map(|l| m.area_rect(l.id))
            .collect()
    })
}

/// Where the Select Other chip of `size` stands for a rest at `at` in the view `rect`: above
/// and right of the cursor, else on another side of it that keeps clear of the floating
/// windows `windows` (resting just beside Application Options, the chip lay over its rows);
/// `None` when no side is clear: the chip is not drawn (its keys still step).
pub(super) fn chip_place(
    rect: egui::Rect,
    at: egui::Pos2,
    size: egui::Vec2,
    windows: &[egui::Rect],
) -> Option<egui::Pos2> {
    let fit = |x: f32, y: f32| {
        egui::pos2(
            x.clamp(rect.left(), (rect.right() - size.x).max(rect.left())),
            y.clamp(rect.top() + 4.0, (rect.bottom() - size.y).max(rect.top())),
        )
    };
    let tries = [
        fit((at.x + 14.0).min(rect.right() - 260.0), at.y - 40.0),
        fit(at.x - 14.0 - size.x, at.y - 40.0),
        fit(at.x + 14.0, at.y + 24.0),
        fit(at.x - 14.0 - size.x, at.y + 24.0),
    ];
    tries.iter().copied().find(|p| {
        let r = egui::Rect::from_min_size(*p, size);
        !windows.iter().any(|w| w.intersects(r))
    })
}

/// Whether a floating window (an egui `Window`, `Order::Middle`) lies under the latest pointer:
/// a window over the view is not the view, so Select Other neither opens nor stays there
/// (Application Options open over the view showed the strip on top of its rows). The
/// topmost layer is not enough: the strip itself (`Order::Foreground`) sits over the window.
pub(super) fn window_under_pointer(ctx: &egui::Context) -> bool {
    let Some(p) = ctx.pointer_latest_pos() else {
        return false;
    };
    ctx.memory(|m| {
        m.areas().visible_layer_ids().into_iter().any(|l| {
            l.order == egui::Order::Middle && m.area_rect(l.id).is_some_and(|r| r.contains(p))
        })
    })
}

/// The step Select Other's keys ask for this frame: Left / Up back, Right / Down on,
/// Shift + wheel either way (egui turns it into a sideways scroll); 0 while a text field
/// takes the keys (a focused button does not: a click on a panel's option leaves it focused).
pub(super) fn select_other_keys(ctx: &egui::Context) -> i32 {
    if ctx.text_edit_focused() {
        return 0;
    }
    ctx.input(|i| {
        let back = i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::ArrowUp);
        let on = i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::ArrowDown);
        let d: egui::Vec2 = i
            .events
            .iter()
            .filter_map(|e| match e {
                egui::Event::MouseWheel { delta, .. } => Some(*delta),
                _ => None,
            })
            .fold(egui::Vec2::ZERO, |a, b| a + b);
        let wheel = if d.y != 0.0 { d.y } else { d.x };
        if back {
            -1
        } else if on {
            1
        } else if i.modifiers.shift && wheel != 0.0 {
            if wheel > 0.0 { -1 } else { 1 }
        } else {
            0
        }
    })
}

/// Picking data of the body, built once per body (a part after Booleans
/// has many thousands of facet faces: testing them one by one each frame,
/// with a fresh tessellation, made the view crawl).
pub(super) struct PickCache {
    /// Every triangle of every face.
    tris: Vec<(crate::kernel::FaceId, [Point3; 3])>,
    /// Runs of at most [`PICK_CHUNK`] triangles of one face with their box, so a ray tests only
    /// the triangles of the boxes it passes through (a part of 612 bodies has millions).
    chunks: Vec<(std::ops::Range<usize>, Point3, Point3)>,
    /// Runs of [`PICK_CHUNK`] chunks with the box round them.
    groups: Vec<(std::ops::Range<usize>, Point3, Point3)>,
    /// Faces using each edge.
    edge_faces: std::collections::HashMap<crate::kernel::EdgeId, Vec<crate::kernel::FaceId>>,
}

impl PickCache {
    fn build(
        body: &crate::kernel::BRep,
        hidden: &std::collections::HashSet<crate::kernel::FaceId>,
    ) -> Self {
        let opts = TessellationOptions::default();
        let mut tris = Vec::new();
        let mut edge_faces: std::collections::HashMap<_, Vec<_>> = Default::default();
        for (fid, face) in body.faces() {
            if hidden.contains(&fid) {
                continue;
            }
            if let Ok(mesh) = body.face_mesh(fid, &opts) {
                for t in &mesh.triangles {
                    tris.push((
                        fid,
                        [
                            mesh.positions[t[0] as usize],
                            mesh.positions[t[1] as usize],
                            mesh.positions[t[2] as usize],
                        ],
                    ));
                }
            }
            for lp in std::iter::once(&face.outer).chain(&face.inner) {
                for ce in &lp.coedges {
                    let v = edge_faces.entry(ce.edge).or_default();
                    if !v.contains(&fid) {
                        v.push(fid);
                    }
                }
            }
        }
        Self::from_parts(tris, edge_faces)
    }

    /// The cache of these triangles (each face's in one run), boxed in [`PICK_CHUNK`]s.
    fn from_parts(
        tris: Vec<(crate::kernel::FaceId, [Point3; 3])>,
        edge_faces: std::collections::HashMap<crate::kernel::EdgeId, Vec<crate::kernel::FaceId>>,
    ) -> Self {
        let mut chunks = Vec::new();
        let mut start = 0;
        while start < tris.len() {
            let face = tris[start].0;
            let mut end = start;
            let (mut lo, mut hi) = (tris[start].1[0], tris[start].1[0]);
            while end < tris.len() && tris[end].0 == face && end - start < PICK_CHUNK {
                for q in &tris[end].1 {
                    lo = lo.inf(q);
                    hi = hi.sup(q);
                }
                end += 1;
            }
            chunks.push((start..end, lo, hi));
            start = end;
        }
        let groups = chunks
            .chunks(PICK_CHUNK)
            .enumerate()
            .filter_map(|(k, run)| {
                let (lo, hi) = run
                    .iter()
                    .map(|(_, lo, hi)| (*lo, *hi))
                    .reduce(|(a, b), (c, d)| (a.inf(&c), b.sup(&d)))?;
                Some((k * PICK_CHUNK..k * PICK_CHUNK + run.len(), lo, hi))
            })
            .collect();
        Self {
            tris,
            chunks,
            groups,
            edge_faces,
        }
    }

    /// Every face the ray `o + t·d` (t > 0) hits, nearest first, with t.
    pub(super) fn hits(
        &self,
        o: &Point3,
        d: &crate::kernel::Vector3,
    ) -> Vec<(crate::kernel::FaceId, f64)> {
        let mut out: Vec<(crate::kernel::FaceId, f64)> = Vec::new();
        let inv = d.map(|x| 1.0 / x);
        let crosses = |lo: &Point3, hi: &Point3| {
            // Slab test, the box grown a little (triangles on its faces).
            let pad = 1e-9 * (hi - lo).norm().max(1.0);
            let (mut t0, mut t1) = (0.0_f64, f64::INFINITY);
            for k in 0..3 {
                let (a, b) = ((lo[k] - pad - o[k]) * inv[k], (hi[k] + pad - o[k]) * inv[k]);
                if a.is_nan() || b.is_nan() {
                    // A ray along the slab: inside it or not at all.
                    if o[k] < lo[k] - pad || o[k] > hi[k] + pad {
                        return false;
                    }
                    continue;
                }
                t0 = t0.max(a.min(b));
                t1 = t1.min(a.max(b));
            }
            t0 <= t1
        };
        let tris = self
            .groups
            .iter()
            .filter(|(_, lo, hi)| crosses(lo, hi))
            .flat_map(|(g, _, _)| &self.chunks[g.clone()])
            .filter(|(_, lo, hi)| crosses(lo, hi))
            .flat_map(|(r, _, _)| &self.tris[r.clone()]);
        for (f, [a, b, c]) in tris {
            // Möller–Trumbore.
            let (e1, e2) = (b - a, c - a);
            let p = d.cross(&e2);
            let det = e1.dot(&p);
            if det.abs() < 1e-14 {
                continue;
            }
            let inv = 1.0 / det;
            let s = o - a;
            let u = s.dot(&p) * inv;
            if !(-1e-9..=1.0 + 1e-9).contains(&u) {
                continue;
            }
            let q = s.cross(&e1);
            let v = d.dot(&q) * inv;
            if v < -1e-9 || u + v > 1.0 + 1e-9 {
                continue;
            }
            let t = e2.dot(&q) * inv;
            if t <= 0.0 {
                continue;
            }
            match out.iter_mut().find(|(g, _)| g == f) {
                Some(x) => x.1 = x.1.min(t),
                None => out.push((*f, t)),
            }
        }
        out.sort_by(|x, y| x.1.total_cmp(&y.1));
        out
    }

    /// The nearest face hit by the ray.
    pub(super) fn pick(
        &self,
        o: &Point3,
        d: &crate::kernel::Vector3,
    ) -> Option<(crate::kernel::FaceId, f64)> {
        let mut best: Option<(crate::kernel::FaceId, f64)> = None;
        for (f, t) in self.hits(o, d) {
            if best.is_none_or(|(_, bt)| t < bt) {
                best = Some((f, t));
            }
        }
        best
    }

    /// The nearest hit among faces `take` accepts.
    pub(super) fn pick_among(
        &self,
        o: &Point3,
        d: &crate::kernel::Vector3,
        take: impl Fn(crate::kernel::FaceId) -> bool,
    ) -> Option<(crate::kernel::FaceId, f64)> {
        let mut best: Option<(crate::kernel::FaceId, f64)> = None;
        for (f, t) in self.hits(o, d) {
            if take(f) && best.is_none_or(|(_, bt)| t < bt) {
                best = Some((f, t));
            }
        }
        best
    }

    /// Faces using edge `e`.
    pub(super) fn faces_of(&self, e: crate::kernel::EdgeId) -> Vec<crate::kernel::FaceId> {
        self.edge_faces.get(&e).cloned().unwrap_or_default()
    }
}

/// Triangles per box of [`PickCache`].
const PICK_CHUNK: usize = 64;

/// Visible model edges with their sampled points.
type EdgePolylines = std::rc::Rc<EdgeSet>;

/// [`EdgePolylines`]: the edges and a bounding sphere of each, so the edges near the cursor are
/// found without projecting every point of every edge.
pub(super) struct EdgeSet {
    lines: Vec<(crate::kernel::EdgeId, Vec<Point3>)>,
    spheres: SphereGroups,
}

impl EdgeSet {
    fn new(lines: Vec<(crate::kernel::EdgeId, Vec<Point3>)>) -> Self {
        let spheres = SphereGroups::new(lines.iter().map(|(_, pts)| sphere_of(pts)).collect());
        Self { lines, spheres }
    }

    /// The edges that may pass within `px` pixels of the eye ray `o + t·d` (`d` a unit
    /// vector): those whose bounding sphere does.
    pub(super) fn near_ray<'a>(
        &'a self,
        o: &Point3,
        d: &crate::kernel::Vector3,
        map: &camera::ScreenMap,
        px: f32,
    ) -> impl Iterator<Item = &'a (crate::kernel::EdgeId, Vec<Point3>)> + 'a {
        self.spheres
            .near_ray(o, d, map, px)
            .filter_map(|k| self.lines.get(k))
    }
}

/// The bounding sphere of `pts` (radius −1 when there are none).
fn sphere_of(pts: &[Point3]) -> (Point3, Real) {
    let Some(first) = pts.first() else {
        return (Point3::origin(), -1.0);
    };
    let (lo, hi) = pts
        .iter()
        .fold((*first, *first), |(lo, hi), q| (lo.inf(q), hi.sup(q)));
    (nalgebra::center(&lo, &hi), (hi - lo).norm() / 2.0)
}

/// Bounding spheres of items (edges, points), in runs of [`PICK_CHUNK`] consecutive ones under
/// a sphere of their own: a ray tests a run's sphere first (a board of 612 bodies has hundreds
/// of thousands of edges and points).
pub(super) struct SphereGroups {
    items: Vec<(Point3, Real)>,
    runs: Vec<(std::ops::Range<usize>, Point3, Real)>,
}

impl SphereGroups {
    pub(super) fn new(items: Vec<(Point3, Real)>) -> Self {
        let mut runs = Vec::new();
        let mut start = 0;
        while start < items.len() {
            let end = (start + PICK_CHUNK).min(items.len());
            let mut b: Option<(Point3, Point3)> = None;
            for (c, r) in items[start..end].iter().filter(|(_, r)| *r >= 0.0) {
                let (lo, hi) = (
                    c - crate::kernel::Vector3::repeat(*r),
                    c + crate::kernel::Vector3::repeat(*r),
                );
                b = Some(b.map_or((lo, hi), |(a, z)| (a.inf(&lo), z.sup(&hi))));
            }
            if let Some((lo, hi)) = b {
                runs.push((
                    start..end,
                    nalgebra::center(&lo, &hi),
                    (hi - lo).norm() / 2.0,
                ));
            }
            start = end;
        }
        Self { items, runs }
    }

    /// The indices of the items whose sphere comes within `px` pixels of the eye ray `o + t·d`
    /// (`d` a unit vector).
    pub(super) fn near_ray<'a>(
        &'a self,
        o: &Point3,
        d: &crate::kernel::Vector3,
        map: &camera::ScreenMap,
        px: f32,
    ) -> impl Iterator<Item = usize> + 'a {
        let (o, d, map) = (*o, *d, *map);
        let near = move |c: &Point3, r: Real| {
            if r < 0.0 {
                return false;
            }
            let v = c - o;
            let off = (v - d * v.dot(&d)).norm();
            // The pixel's size at the sphere's far side (the larger one).
            off <= r + map.world_px(1.5 * px as Real, map.eye_distance(c) + r)
        };
        self.runs
            .iter()
            .filter(move |(_, c, r)| near(c, *r))
            .flat_map(move |(run, _, _)| {
                run.clone()
                    .filter(move |&k| self.items.get(k).is_some_and(|(c, r)| near(c, *r)))
            })
    }
}

impl std::ops::Deref for EdgeSet {
    type Target = Vec<(crate::kernel::EdgeId, Vec<Point3>)>;
    fn deref(&self) -> &Self::Target {
        &self.lines
    }
}

/// How long after the wheel's last step the view still counts as moving (s): a wheel zoom
/// comes in steps a few frames apart, and the hover between them was thrown away.
const WHEEL_REST_S: f64 = 0.2;

/// What tells [`view_moving`] that the view moves this frame.
#[derive(Clone, Copy, Debug, Default)]
struct NavInput {
    /// A drag with the middle button (pan, or orbit with Shift, in both mouse presets).
    middle_drag: bool,
    /// A drag with the left button.
    primary_drag: bool,
    /// A drag with the right button.
    secondary_drag: bool,
    /// F2 / F3 / F4 held (Inventor: a left drag pans, zooms, orbits).
    fkey: bool,
    /// The previous frame navigated by a drag (a Classic left / right drag).
    was_dragging: bool,
    /// A button went down or up this frame: a click must find what is under the cursor.
    button_event: bool,
    /// Seconds since the wheel last zoomed.
    since_wheel: f64,
    /// The View Cube is dragged or turns the view.
    cube: bool,
    /// A sketch is open: its tools follow the cursor through a wheel zoom.
    sketching: bool,
}

/// Whether the view is moving, so that nothing is picked under the cursor this frame
/// (Inventor suspends prehighlight while the view moves and brings it back when it stops).
fn view_moving(n: NavInput) -> bool {
    if n.cube || n.middle_drag || (n.primary_drag && n.fkey) {
        return true;
    }
    if n.was_dragging && (n.primary_drag || n.secondary_drag) {
        return true;
    }
    !n.button_event && !n.sketching && n.since_wheel < WHEEL_REST_S
}

/// What [`CadCraftApp::edge_under`] depends on besides the selection filter (checked before
/// it): the pointer, the view's rectangle, the camera and the body (its key also covers hidden
/// bodies and shown edges).
#[derive(Clone, Debug, PartialEq)]
struct HoverKey {
    pos: [u32; 2],
    rect: [u32; 4],
    camera: [u64; 8],
    projection: camera::Projection,
    body: String,
}

impl HoverKey {
    fn new(pos: egui::Pos2, rect: egui::Rect, cam: &OrbitCamera, body: String) -> Self {
        Self {
            pos: [pos.x.to_bits(), pos.y.to_bits()],
            rect: [
                rect.min.x.to_bits(),
                rect.min.y.to_bits(),
                rect.max.x.to_bits(),
                rect.max.y.to_bits(),
            ],
            camera: [
                cam.target.x.to_bits(),
                cam.target.y.to_bits(),
                cam.target.z.to_bits(),
                cam.distance.to_bits(),
                cam.yaw.to_bits(),
                cam.pitch.to_bits(),
                cam.fov_y.to_bits(),
                cam.roll.to_bits(),
            ],
            projection: cam.projection,
            body,
        }
    }
}

/// The visible edge within [`overlay::EDGE_PICK_PX`] of `pos` (eye ray `o + t·d`, `d` a unit
/// vector): the edges near the ray, their segments on screen, and none hidden behind the face
/// the ray hits first. One hover's work ([`CadCraftApp::edge_under`]).
fn hover_edge(
    picker: &PickCache,
    edges: &EdgeSet,
    map: &camera::ScreenMap,
    pos: egui::Pos2,
    origin: &Point3,
    dir: &crate::kernel::Vector3,
) -> Option<crate::kernel::EdgeId> {
    let face_t = {
        let _t = frame_trace::span("edge under: face ray");
        picker.pick(origin, dir).map(|(_, t)| t)
    };
    let mut best: Option<(crate::kernel::EdgeId, f32)> = None;
    for (e, pts) in edges.near_ray(origin, dir, map, overlay::EDGE_PICK_PX) {
        for w in pts.windows(2) {
            let (Some(a), Some(b)) = (map.project(&w[0]), map.project(&w[1])) else {
                continue;
            };
            let ab = b - a;
            let t = ((pos - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
            let d = (a + ab * t).distance(pos);
            if d > overlay::EDGE_PICK_PX || best.is_some_and(|(_, bd)| bd <= d) {
                continue;
            }
            // Hidden behind a face? The segment's point nearest the eye
            // ray (the screen parameter is not the 3D one under
            // perspective: on a long straight edge that put the point
            // millimetres off and hid the edge).
            let q = closest_on_segment(&w[0], &w[1], origin, dir);
            let te = (q - origin).dot(dir) / dir.norm_squared();
            if face_t.is_some_and(|ft| ft < te - 0.01 * te.abs().max(1.0)) {
                continue;
            }
            best = Some((*e, d));
        }
    }
    best.map(|(e, _)| e)
}

/// A drawn handle of an interpolation spline.
struct SplineGrip {
    spline: EntityId,
    /// Index of the fit point in the spline's point list.
    k: usize,
    base: Point2,
    grip: Point2,
    set: bool,
}

/// Dynamic Input (Inventor's heads-up display): value fields next to the
/// cursor while drawing. Typed values lock the geometry and become
/// dimensions.
#[derive(Clone, Debug, Default)]
struct Hud {
    /// (tool, clicks) the fields belong to; a change resets them.
    key: Option<(Tool, usize)>,
    /// Locked values (mm, or degrees for angles).
    vals: [Option<f64>; 2],
    /// The field typing goes to.
    focus: usize,
    /// Text being typed into the focused field.
    text: String,
    /// Tab (+1) / Shift+Tab (−1) presses taken from the raw input.
    tab: i32,
}

/// Whose values a manipulator edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ManipOwner {
    /// The open Extrude / Revolve dialog.
    Draft,
    /// Feature `k` selected in the browser.
    Feature(usize),
    /// The open Work Plane / Axis / Point dialog.
    Work,
    /// The open Shell dialog (thickness arrow).
    Shell,
    /// The open Hole dialog (arrows of the centres, `hole_dims`).
    Hole,
    /// The open Fillet / Chamfer dialog (size arrows, `blend_handles`).
    Blend,
    /// The open sheet metal Flange (Width Extents arrows, `sm_handles`).
    SheetMetal,
    /// The open Direct Edit panel (its distance arrow or angle arc, `direct_handles`).
    Direct,
}

impl ManipOwner {
    /// A dialog's handle: its value follows the drag live.
    fn live(self) -> bool {
        matches!(
            self,
            ManipOwner::Draft
                | ManipOwner::Shell
                | ManipOwner::Hole
                | ManipOwner::Blend
                | ManipOwner::SheetMetal
                | ManipOwner::Direct
        )
    }
}

/// Edge polylines of an Extrude preview, or why it cannot be built.
type PreviewResult = Result<Vec<Vec<Point3>>, String>;

/// The preview's "error" while it is computed on its worker thread.
pub(super) const PREVIEW_PENDING: &str = "Computing the preview...";

/// Which Extrude input a click in the graphics window sets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetSlot {
    /// The start face (From / Between).
    From,
    /// The termination (To).
    To,
}

/// Whose target is being picked: the open Extrude dialog or feature `k`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TargetOwner {
    Draft,
    Feature(usize),
}

/// Hidden runs of drawn model polylines per polyline key, valid for one camera, view and body
/// (`CadCraftApp::visible_memo`).
type VisibleMemo = (Option<HoverKey>, std::collections::HashMap<u64, Vec<bool>>);

/// Top-level application state.
struct CadCraftApp {
    project: Project,
    /// The part being edited (always a Part document of `project`).
    part_id: DocumentId,
    /// Empty stand-in returned by `part`/`part_mut` should `part_id` ever
    /// not name a part (a programming error), so the GUI never panics.
    fallback_part: PartDocument,
    history: History<Project>,
    /// Open documents (`doc_tabs`): the active one is `None` here (it lives
    /// in the fields above), the others wait in their slot.
    tabs: Vec<Option<doc_tabs::DocTab>>,
    /// Index of the active document in `tabs`.
    active_tab: usize,
    /// The open file the active tab shows (`DocTab::group`): tabs of one
    /// file share its project, Undo and Save.
    tab_group: u64,
    /// The group the next opened file gets.
    next_tab_group: u64,
    /// Tabs whose changes the quit was told to drop (Don't Save).
    quit_dropped: Vec<usize>,
    /// Ctrl+Tab steps taken from the raw input this frame.
    tab_step: i32,

    /// Index of the sketch in edit mode.
    editing: Option<usize>,
    mode: Mode,
    selection: Selection,
    /// Solver report of the sketch in edit mode.
    report: Option<Result<SolveReport, String>>,
    sketch_opts: SketchOptions,
    show_labels: bool,
    /// Application Options → Display → Thread texture (cosmetic threads).
    thread_texture: bool,
    /// Application Options → Display → Mini-toolbar (spec 0.21 V7).
    mini_toolbar: bool,
    /// Where the mini-toolbar was last dragged to in the view (`None`: beside the
    /// command's last click) and that click.
    mini_bar: mini_bar::MiniBarState,
    /// Application Options › Part › Fast path for many identical through cuts.
    fast_cuts: bool,
    /// Application Options › Part › Build in the background (spec 0.19 §3.3); off in tests.
    background_ok: bool,
    /// The job building the part on a worker thread (spec 0.19 §3.3).
    bg: Option<background::BgJob>,
    /// Tools › AI Connector: the app as an agent's MCP server (spec 0.7 §3.9).
    ai: ai_connector::AiUi,
    /// Engineer's Handbook window.
    handbook: handbook::HandbookUi,
    /// Application Options › Assembly › Frame member file names (pattern).
    frame_member_naming: String,
    /// Application Options › Display: the projection at start.
    default_projection: camera::Projection,
    /// Application Options › Display: the visual style at start.
    default_visual_style: view_style::VisualStyle,
    /// The defaults above have been applied once.
    view_defaults_taken: bool,
    /// Application Options → Display → Internal names in hover text.
    internal_names: bool,
    /// Application Options → Show command alias input dialog (G6).
    alias_input: bool,
    /// The open alias field (`alias_input`).
    alias: alias_input::AliasInput,
    /// Letters of a multi-letter alias typed with the field off.
    alias_buf: alias_input::AliasBuffer,
    /// The rest of an alias whose command started from a unique prefix.
    alias_tail: alias_input::AliasTail,
    /// The user's aliases and keys (Tools → Customize → Keyboard).
    keymap: keymap::Keymap,
    /// The Customize window.
    customize: keymap::CustomizeUi,
    /// The ribbon's tooltip keys must be rebuilt from `keymap`.
    keymap_tips_dirty: bool,
    /// A STEP file being read on a worker thread (`gui/import.rs`).
    import_job: Option<import::ImportJob>,
    /// File → Open of an import file waiting for the Import Options window.
    import_ask: Option<import::ImportAsk>,
    /// The Import Options chosen last.
    import_last: import::OpenOptions,
    /// Reference Model imports whose file changed (`gui/import.rs`).
    import_stale: import::Stale,
    /// View → Object Visibility (persisted with the Application Options).
    obj_vis: layout::ObjectVisibility,

    camera: OrbitCamera,
    renderer: Option<ViewportRenderer>,
    scene_dirty: bool,
    /// The overlay over the model must be built again ([`Self::build_overlay`]).
    overlay_dirty: bool,
    /// Regions of the last few sketches asked about, keyed by a hash of the
    /// sketch's serialised form (recomputed only when a sketch changes). A
    /// command that reads two sketches a frame (Face's hover over every
    /// visible sketch, its picks in another) thrashed a single entry: a
    /// sheet metal Face over two circles took ~300 ms a frame.
    regions_cache: std::cell::RefCell<Vec<(u64, Vec<crate::sketch::Region>)>>,
    /// The open sketch's open ends and no-profile flag (`sketch_doctor::open_info`).
    open_info_cache: std::cell::RefCell<Option<(String, sketch_doctor::OpenInfo)>>,
    dragging: Option<PointId>,
    /// The 3D view's rectangle at the last frame (to put in-place editors
    /// over dimension texts).
    viewport_rect: egui::Rect,
    /// The Parameters window is open.
    show_params: bool,
    /// The Parameters dialog's Link... window (spec 3.10 §3.9).
    param_link: param_link::LinkUi,
    /// Text being typed in Parameters cells (key: column + name).
    param_buf: std::collections::HashMap<String, String>,
    /// Parameters table filter: All, User, Model, Used, Unused.
    param_filter: u8,
    /// The body the table's physical properties were measured on.
    param_phys_key: String,
    /// Parameters table: text size, column widths (persisted), search text.
    param_font: f32,
    param_cols: [f32; 3],
    param_search: String,
    /// Multi-Value list being edited: user parameter index, text.
    param_values_edit: Option<(usize, String)>,
    /// The Suppress if window: feature index, condition text.
    suppress_if_edit: Option<(usize, if_builder::CondBuilder, Option<String>)>,
    /// The in-place dimension editor shows its tolerance part.
    dim_tol_open: bool,
    /// How dimension texts are shown (status bar: Value / Name / …).
    dim_display: crate::sketch::DimDisplay,
    /// The last command started, for Repeat.
    last_command: Option<Action>,
    /// Registry ids of the recently run commands, newest first
    /// (`commands::remember`; saved in `settings.json` → `options`).
    recent_commands: Vec<String>,
    /// Folders pinned to the file dialog's places (spec 0.21 F12).
    file_pins: Vec<String>,
    /// Place from Library: the Standard filter and the level, kept in the settings.
    library_standard: Option<String>,
    library_detail: String,
    /// Place from Library places by hand instead of Smart Drop.
    library_manual: bool,
    /// Place from Library's History and Favorites (family and size), kept in the settings.
    library_recent: Vec<String>,
    library_favorites: Vec<String>,
    /// Bolted Connections' inputs as last seen (assembly, connection → a hash of
    /// their components' geometry and places): a change makes them again.
    bolt_keys: std::collections::HashMap<(crate::document::DocumentId, u32), u64>,
    /// The command search field (Alt+S, `cmd_search`).
    cmd_search: cmd_search::CmdSearch,
    /// The Extrude command, while its dialog is open.
    extrude: Option<ExtrudeDraft>,
    /// An Extrude / Revolve waiting while its sketch is edited (breadcrumb).
    suspended_draft: Option<ExtrudeDraft>,
    /// A primitive being placed (clicks in its sketch).
    prim_draft: Option<feature_cmd::PrimDraft>,
    /// Advanced Settings of the feature panels.
    feature_settings: feature_cmd::FeatureSettings,
    /// Picking a face or vertex for an extrusion's From / To.
    target_pick: Option<(TargetOwner, TargetSlot)>,
    /// Preview of the Extrude dialog: key, edge polylines or the error.
    extrude_preview: std::cell::RefCell<Option<(String, PreviewResult)>>,
    /// The preview being computed on a worker thread (the exact kernel can
    /// take seconds; computing it in the frame froze the UI).
    preview_job: std::cell::RefCell<Option<(String, std::sync::mpsc::Receiver<PreviewResult>)>>,
    /// The part a preview built (key, signature of the part it started
    /// from, result): OK takes it instead of building the feature again on
    /// the UI thread (a pattern took seconds and looked like it did nothing).
    preview_part: std::sync::Arc<std::sync::Mutex<Option<(String, u64, PartDocument)>>>,
    /// Plane under the cursor when the viewport context menu opened.
    context_target: Option<PlaneRef>,
    /// Edge under the cursor when the viewport context menu opened (an open command's chain
    /// entries start from it).
    context_edge: Option<crate::kernel::EdgeId>,
    /// Face under the cursor then, whatever the pick filter takes (Select Face Boundary of a
    /// selector of edges).
    context_face: Option<String>,

    file_path: String,
    /// The open file dialog (Open / Save As / Export).
    file_dialog: Option<files::FileDialog>,
    /// Signature of the project when last saved or opened.
    saved_sig: u64,
    /// (time checked, dirty) — "unsaved changes", recomputed once a second.
    dirty_cache: (f64, bool),
    /// [`History::generation`] at the last look of [`Self::is_dirty`].
    dirty_generation: u64,
    /// "Save changes?" is open for this.
    unsaved_prompt: Option<files::Pending>,
    /// What runs once the save the prompt asked for succeeds.
    after_save: Option<files::Pending>,
    /// Close All / Close Tabs to the Right (spec 0.21 D1): the tabs from this
    /// index on close one by one, each changed file asking as on quit; the tab
    /// to show at the end.
    close_run: Option<(usize, Option<usize>)>,
    /// The 3D view's Rotate at Angle window (spec 0.21 V3).
    rotate_view: Option<view_nav::RotateView>,
    /// The window may close now (saved, or changes discarded).
    close_ok: bool,
    /// A project dropped on the window, waiting for "save changes?".
    dropped: Option<std::path::PathBuf>,
    /// The window title last set.
    window_title: String,
    /// Result of the last file operation, shown in the status bar.
    file_status: Option<Result<String, String>>,
    /// The assembly environment (`assembly.rs`).
    asm: assembly::AsmUi,
    /// The Frame Analysis environment (spec 7.1a).
    fa: frame_analysis::FaUi,
    /// Drawing environment state (`drawing.rs`).
    drw: drawing::DrwUi,
    /// Assembly constraints (`constrain.rs`).
    cons: constrain::ConstrainUi,
    /// Constraints keep the current distance (else 0); remembered.
    constrain_current_offset: bool,
    /// Application Options › General › Documents (spec 0.21 D4, D5, D7).
    doc_opts: layout::DocumentOptions,
    /// The assembly browser's view and filters (an application setting:
    /// kept outside `AsmUi`, which opening a file resets).
    asm_browser: asm_browser::AsmBrowserOpts,
    /// The generated gear pairs' mesh after the last solve (`gear_key.rs`).
    gear_mesh: gear_key::MeshWatch,
    /// A belt's warning in the status bar (`belt_window.rs`): Undo / Redo
    /// take it away with the state that caused it.
    drive_warning: Option<String>,
    /// Application Options › Display: the floating toolbar of a drawing's
    /// view sketch.
    sketch_toolbar: bool,
    /// Application Options › Assembly, in-place modeling.
    in_place_opts: layout::InPlaceOptions,
    /// Application Options › Save: the preview picture.
    thumbnail_source: layout::ThumbnailSource,
    /// The Properties window (`iprops.rs`).
    iprops: Option<iprops::IPropsWin>,
    /// The Bill of Materials window (`bom.rs`) and the CSV waiting for its
    /// Export file name.
    bom: Option<bom::BomWin>,
    /// The Recognize Relationships window (`asm_recognize.rs`).
    asm_recognize: Option<asm_recognize::RecWin>,
    /// The Drive window (`drive.rs`).
    drive: Option<drive::DriveWin>,
    /// The Create New File window is open (`new_file.rs`).
    new_file: bool,
    /// The Home page (`home.rs`).
    home: home::HomeUi,
    /// Design projects and templates (spec 0.6a, 0.6c).
    projects: design_projects::ProjectsUi,
    /// The open Pack and Go window (spec 0.6d).
    pack: Option<pack::PackUi>,
    /// Manage › Documents: the Documents window, Rename (spec 0.6b).
    docs: documents::DocsUi,
    /// The Sheet Metal environment (`sheet_metal.rs`).
    sm: sheet_metal::SheetUi,
    bom_export: Option<String>,
    /// Export Face As: the outline waiting for the file dialog's path.
    face_export: Option<crate::part::face_export::FaceOutline>,

    tab: Tab,
    /// The ribbon tab before Edit Sketch (Finish Sketch returns to it).
    tab_before_sketch: Tab,
    mouse: MousePreset,
    invert_wheel: bool,
    /// Application Options › Display: Default Orbit Type.
    orbit_type: camera::OrbitType,
    /// Orbit about the model point under the cursor (when there is one).
    orbit_at_cursor: bool,
    /// The wheel zooms towards the cursor.
    zoom_to_cursor: bool,
    /// Zoom out by itself when new geometry leaves the view (`nav.rs`).
    fit_new_geometry: bool,
    /// The running orbit's pivot (`Some(None)`: about the screen centre).
    nav_pivot: Option<Option<Point3>>,
    /// Signature of the geometry `keep_in_view` watches.
    fit_sig: Option<u64>,
    show_options: bool,
    /// In-canvas Color Schemes (spec 0.18).
    colors: theme::ColorsUi,

    /// Sketch tools of the sketch in edit mode.
    tools: SketchTools,
    /// The Text command's panel.
    text_draft: Option<sketch_text::TextDraft>,
    /// Insert AutoCAD File's panel (spec 1.11a).
    dxf_draft: Option<insert_dxf::DxfDraft>,
    /// The open Sketch Doctor panel (spec 1.9a).
    doctor: Option<sketch_doctor::DoctorUi>,
    /// The Design Doctor window (spec 0.22).
    design_doctor: design_doctor::DesignDoctorUi,
    /// A profile command's error offers Sketch Doctor on this sketch (while that message shows).
    doctor_offer: Option<(usize, String)>,
    /// The last text's options (the next one starts with them).
    last_text: Option<crate::sketch::text::TextSpec>,
    /// Line tool: dragging from a curve end (point, start position in
    /// sketch coordinates, initial drag direction once known).
    arc_drag: Option<(PointId, Point2, Option<Vector2>)>,
    /// Select tool: dragging a whole curve (entity, last cursor position).
    dragging_entity: Option<(EntityId, Point2)>,
    /// Box selection in a sketch: where the drag started (screen).
    box_select: Option<egui::Pos2>,
    /// A dimension whose text is being dragged.
    dragging_dim: Option<ConstraintId>,
    /// Degrees of freedom of the edited sketch (recomputed after each solve).
    dof: Option<crate::sketch::DofAnalysis>,
    /// Show All Degrees of Freedom (status-bar toggle, as in Inventor).
    show_dof: bool,
    /// Relax mode: dragging changes dimensions instead of fighting them.
    relax: bool,
    /// Slice Graphics (F7): the model in front of the edited sketch's plane
    /// is cut away.
    slice: bool,
    /// ViewCube → Set Current View as Home: (yaw, pitch) in degrees.
    home_view: Option<(f64, f64)>,
    /// The last right-click was on the ViewCube.
    cube_context: bool,
    /// ViewCube transitions and cube/compass drags.
    view_cube: viewcube::ViewCube,
    /// Offset Element window: sketch, pattern, element, along/across (mm).
    offset_edit: Option<(usize, crate::sketch::PatternId, usize, [f64; 2])>,
    /// A sketch-pattern handle being dragged, and the value shown.
    pattern_drag: Option<(sketch_tools::PatGrip, String)>,
    /// A manipulator being dragged: whose, the handle, its current value.
    manip_drag: Option<(ManipOwner, manip::Handle, f64)>,
    /// Edit Form of a Freeform feature (`gui/freeform.rs`).
    ff_edit: Option<freeform::FfEdit>,
    /// What the Hole arrow being dragged moves (`hole_dims`).
    hole_drag: Option<hole_dims::HoleHandle>,
    /// Measure into a field (the `>` menu, Edit Dimension), `measure_pick`.
    measure_pick: Option<measure_pick::MeasurePick>,
    /// Show Dimensions for a field (the `>` menu), `show_dims`.
    show_dims: Option<show_dims::ShowDims>,
    /// What a right-click inside the edited sketch hit.
    sketch_context: Option<SketchCtx>,
    /// Where the last right-click hit the sketch plane (sketch coordinates).
    context_point: Option<Point2>,
    /// Splines showing their curvature comb.
    combs: std::collections::HashSet<EntityId>,
    /// The model face selected in the view (persistent name) and where the
    /// click was (for the contextual toolbar).
    face_sel: Option<(String, egui::Pos2)>,
    /// The value next to the cursor (`cursor_value`).
    cv: cursor_value::CursorValue,
    /// Application Options: the value and its editor next to the cursor.
    cursor_value_enabled: bool,
    /// Keys the next frame sees as pressed (a menu's OK and Cancel).
    inject_keys: Vec<(Key, egui::Modifiers)>,
    /// The view before a sketch's automatic Look At, and the direction that
    /// Look At gave: Finish Sketch returns unless the user turned the view.
    view_before_sketch: Option<(camera::OrbitCamera, crate::kernel::Vector3)>,
    /// Select Other control, and where/since when the cursor rests.
    select_other: Option<SelectOther>,
    /// The control serves an open command: the shared pickers answer with its
    /// current candidate near its place (`other_choice`).
    other_in_command: bool,
    /// A command took a click: the control closes next frame, after the
    /// command's picking has read its candidate.
    other_clear: bool,
    /// A click the next frame sees (Select Other's name in a command).
    inject_click: Option<egui::Pos2>,
    rest: Option<(egui::Pos2, f64)>,
    /// A click was made where the cursor rests: Select Other waits until it moves.
    rest_clicked: bool,
    /// The model edge selected in the view and where the click was.
    edge_sel: Option<(crate::kernel::EdgeId, egui::Pos2)>,
    /// Select Priority, the user filter, box mode and prehighlight (Quick
    /// Access Toolbar, Shift + right-click; persisted in `AppOptions`).
    select: crate::command::selection::SelectSettings,
    /// What may be picked this frame: the active selector's kinds ∩ the
    /// user filter (`update_pick_filter`, start of `viewport`).
    pick_filter: std::cell::Cell<crate::command::selection::Effective>,
    /// The open Shift + right-click selection menu: where, the view and its
    /// content (fixed when it opened).
    sel_menu: Option<(
        egui::Pos2,
        egui::Rect,
        crate::command::selection::MenuContext,
    )>,
    /// It opened this frame (the opening press must not close it).
    sel_menu_fresh: bool,
    /// The right button went down with Shift (the selection menu, never a
    /// pan or the context menu).
    shift_rmb: bool,
    /// The right button went down with Ctrl in a sketch: its constraints.
    ctrl_rmb: bool,
    /// Application Options: those constraints in a ring, not a column.
    constraint_ring: bool,
    /// Application Options › Sketch: open ends marked while sketching (spec 1.9a §3.18).
    show_open_ends: bool,
    /// The ring, open at this point.
    constraint_menu: Option<egui::Pos2>,
    /// It opened this frame (the press that opened it must not close it).
    constraint_menu_fresh: bool,
    /// Where the last right click in the view was (the plain menu's Select
    /// Other asks the candidates there).
    menu_at: Option<(egui::Pos2, egui::Rect)>,
    /// The Motion and Contact window.
    motion: motion::MotionUi,
    /// Tab (false: Demote) or Shift+Tab (true: Promote) waiting for `shortcuts`.
    tab_structure: Option<bool>,
    /// The browser's Files tab.
    files: file_explorer::FilesUi,
    /// The views rested on (F5, Shift+F5).
    view_history: view_nav::ViewHistory,
    /// Zoom Window is waiting: for the drag, then with its first corner.
    zoom_window: Option<Option<egui::Pos2>>,
    /// Shift is held in this frame (Horizontal / Vertical swap at a click).
    click_shift: bool,
    /// The selected set (several faces, edges, features, bodies, sketches).
    sel: Vec<select::SelItem>,
    /// The part browser's search text (spec 0.21 B1): rows whose name or id
    /// holds it stay; empty = every row.
    part_search: String,
    /// Focus the part browser's search field next frame (Ctrl+F in the browser).
    part_search_focus: bool,
    /// The selection the part browser last followed (spec 0.21 B2).
    browser_seen: Vec<select::SelItem>,
    /// The feature row the part browser scrolls into sight this frame.
    browser_scroll: Option<String>,
    /// The set before the last change (Previous Selection).
    prev_sel: Vec<select::SelItem>,
    /// Body signature the set was made on (stale items are dropped).
    sel_key: String,
    /// The selection and the prehighlighted item the scene was built with
    /// (selected faces are drawn in the 3D scene, with depth).
    scene_sel: (Vec<select::SelItem>, Option<select::SelItem>),
    /// Trim's preview: its key and the triangles OK would remove (`gui/trim_preview.rs`).
    trim_preview: Option<(String, Vec<[Point3; 3]>)>,
    /// The Trim tool's side test, made once per tool.
    trim_side: Option<(String, std::rc::Rc<trim_preview::Side>)>,
    /// Sampled visible edges of the body, keyed by a body signature.
    edge_cache: std::cell::RefCell<Option<(String, EdgePolylines)>>,
    /// The last answer of [`CadCraftApp::edge_under`] and what it depended on: a frame with
    /// the pointer, the camera and the body unchanged takes it again (spec 0.20 §3.6; on a
    /// board of 612 bodies the search took 6–9 ms of every still frame).
    edge_hover_memo: std::cell::RefCell<Option<(HoverKey, Option<crate::kernel::EdgeId>)>>,
    /// Which runs of a drawn model polyline are hidden, for the camera, view and body of the
    /// key (`select.rs::draw_visible_polyline`).
    visible_memo: std::cell::RefCell<VisibleMemo>,
    /// The view is moving this frame (a navigation drag, the wheel a moment ago, the View
    /// Cube): nothing is picked or prehighlighted under the cursor until it stops, as in
    /// Inventor (owner 2026-11-20: orbiting over a large model dropped the frame rate).
    view_moving: bool,
    /// The previous frame orbited, panned or zoomed by a drag ([`Self::nav_moving`]).
    nav_dragging: bool,
    /// When the wheel last zoomed (egui time, s).
    last_wheel: f64,
    /// Picking data of the body (see [`PickCache`]).
    pick_cache: std::cell::RefCell<Option<(String, std::rc::Rc<PickCache>)>>,
    /// `body_key` of this frame: (caching on, key). `ui` turns it on and
    /// clears the key when a frame starts (a body rebuilt during the frame
    /// is seen from the next one); off outside frames (tests).
    body_key_frame: std::cell::RefCell<(bool, Option<String>)>,
    /// The open Fillet / Chamfer command.
    blend_draft: Option<blend::BlendDraft>,
    /// The open Shell command.
    shell_draft: Option<shell::ShellDraft>,
    /// The open Sweep command.
    sweep_draft: Option<sweep::SweepDraft>,
    /// The open Loft command.
    loft_draft: Option<sweep::LoftDraft>,
    /// The open Coil command.
    coil_draft: Option<coil_rib::CoilDraft>,
    /// The open Rib command.
    rib_draft: Option<coil_rib::RibDraft>,
    /// Presets of the feature commands (the Preset row).
    presets: presets::PresetUi,
    /// The open Face Draft command.
    draft_draft: Option<draft::DraftDraft>,
    /// The open Thicken/Offset command.
    thicken_draft: Option<thicken::ThickenDraft>,
    /// The open Delete Face command.
    delete_draft: Option<delete_face::DeleteDraft>,
    /// The open Move Bodies command.
    move_draft: Option<move_bodies::MoveDraft>,
    /// View › Visual Style.
    visual_style: view_style::VisualStyle,
    /// View › Section View: the view's cut (stays after its panel closes).
    section: Option<view_style::Section>,
    /// The open panel of a part command whose logic comes later
    /// (`gui/part_planned.rs`, spec 2.0).
    part_planned: Option<part_planned::PartDialog>,
    /// The saved calculations' windows (`gui/calc_records.rs`).
    calc: calc_records::CalcUi,
    /// The open Combine command.
    combine_draft: Option<combine_split::CombineDraft>,
    /// The open Split command.
    split_draft: Option<combine_split::SplitDraft>,
    /// The open Rectangular / Circular Pattern or Mirror command.
    pattern_draft: Option<pattern_feature::PatternDraft>,
    /// The open Hole command.
    hole_draft: Option<hole::HoleDraft>,
    /// The Hole whose sketch was opened from its panel: Finish Sketch
    /// reopens the panel (feature id).
    hole_return: Option<String>,
    /// Project Geometry is active in the open sketch.
    project_geometry: bool,
    /// Replace Reference armed: (sketch, link index); the next Project
    /// Geometry pick replaces that link's source.
    relink: Option<(usize, usize)>,
    /// The open Thread command.
    thread_draft: Option<hole::ThreadDraft>,
    /// The open 3D sketch (`gui/sketch3d.rs`).
    sketch3d: Option<sketch3d::Sk3dEdit>,
    /// The open Work Plane / Axis / Point command.
    work_draft: Option<work::WorkDraft>,
    /// A feature deletion waiting for confirmation, with what it breaks.
    confirm_delete: Option<(usize, Vec<(String, String)>)>,
    /// A rename refused because the name is taken: target, the typed name, why (spec 0.21 B4).
    rename_clash: Option<(browser_edit::RenameTarget, String, String, bool)>,
    /// The options of the Delete Features dialog.
    delete_opts: crate::part::history::DeleteOptions,
    /// The browser row being renamed (F2 / slow double-click).
    rename: Option<browser_edit::RenameTarget>,
    /// The feature under the pointer in the browser (highlighted in the
    /// view), by id.
    browser_hover: Option<String>,
    /// The References row under the pointer: (sketch, its points).
    ref_hover: Option<(usize, Vec<PointId>)>,
    /// Dynamic Input fields.
    hud: Hud,
    /// The last value typed into each HUD field (Up recalls it).
    hud_last: std::collections::HashMap<&'static str, f64>,
    /// The last cursor pick in the edited sketch (for Enter in the HUD).
    last_pick: Option<Pick>,
    /// A spline end handle being dragged: (spline, at the end?).
    handle_drag: Option<(EntityId, usize)>,
    /// Constraint row hovered in the Properties list (highlighted in the window).
    list_hover: Option<ConstraintId>,
    /// Materials, appearances, Physical Properties (`material.rs`).
    mat: material::MaterialUi,
    /// Inspect → Measure window.
    measure: measure::MeasureUi,
    /// Recognize Features' window (spec 7.7b).
    recognize: recognize::RecognizeUi,
    /// Journal, autosave and Restore (`diag.rs`).
    diag: diag::DiagUi,
    /// Panels, floating windows, User Interface toggles (`layout.rs`).
    layout: layout::LayoutUi,
    /// Full Screen to send to the window this frame.
    full_screen_cmd: Option<bool>,
}

/// Target of a right-click inside the edited sketch.
#[derive(Clone, Copy, Debug, PartialEq)]
enum SketchCtx {
    Constraint(ConstraintId),
    Entity(EntityId),
    /// A projected (reference) point.
    Point(PointId),
    /// A point of the sketch itself (Center Point / normal point).
    OwnPoint(PointId),
}

impl CadCraftApp {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        i18n::load();
        theme::apply(&cc.egui_ctx);
        // Format Text runs are measured with the font the sheet is drawn in
        // (screen and PDF), so runs of different styles line up.
        if let Some(font) = egui::FontDefinitions::default()
            .font_data
            .get(theme::SHEET_FONT)
            .map(|f| f.font.to_vec())
        {
            crate::drawing::rich::set_measure(Box::new(move |s, h| {
                let face = ttf_parser::Face::parse(&font, 0).ok()?;
                let em = h * crate::drawing::rich::EM_PER_CAP;
                let upem = f64::from(face.units_per_em());
                Some(
                    s.chars()
                        .map(|c| {
                            face.glyph_index(c)
                                .and_then(|g| face.glyph_hor_advance(g))
                                .map_or(0.6 * h, |a| f64::from(a) / upem * em)
                        })
                        .sum(),
                )
            }));
        }
        let mut project = Project::new("Untitled");
        // A new part starts empty, as in Inventor (sketch on an origin plane).
        let part = PartDocument::default();
        let part_id = project.add_document("Part1", DocumentData::Part(part));
        let mut app = Self {
            project,
            part_id,
            fallback_part: PartDocument::default(),
            history: History::default(),
            tabs: vec![None],
            active_tab: 0,
            tab_group: 0,
            next_tab_group: 1,
            quit_dropped: Vec::new(),
            tab_step: 0,
            editing: None,
            mode: Mode::Normal,
            selection: Selection::Body,
            report: None,
            sketch_opts: SketchOptions::default(),
            show_labels: true,
            thread_texture: true,
            mini_toolbar: true,
            mini_bar: Default::default(),
            fast_cuts: true,
            background_ok: !cfg!(test),
            bg: None,
            ai: Default::default(),
            handbook: Default::default(),
            frame_member_naming: crate::assembly::frame::DEFAULT_NAMING.into(),
            default_projection: Default::default(),
            default_visual_style: Default::default(),
            view_defaults_taken: false,
            internal_names: false,
            alias_input: true,
            alias: Default::default(),
            alias_buf: Default::default(),
            alias_tail: Default::default(),
            keymap: Default::default(),
            customize: Default::default(),
            keymap_tips_dirty: true,
            import_job: None,
            import_ask: None,
            import_last: Default::default(),
            import_stale: Default::default(),
            obj_vis: Default::default(),
            camera: OrbitCamera::default(),
            renderer: cc.wgpu_render_state.as_ref().map(ViewportRenderer::new),
            scene_dirty: true,
            overlay_dirty: true,
            regions_cache: Default::default(),
            open_info_cache: Default::default(),
            dragging: None,
            extrude: None,
            suspended_draft: None,
            prim_draft: None,
            feature_settings: Default::default(),
            last_command: None,
            recent_commands: Vec::new(),
            file_pins: Vec::new(),
            library_standard: None,
            library_detail: String::new(),
            library_manual: false,
            library_recent: Vec::new(),
            library_favorites: Vec::new(),
            bolt_keys: Default::default(),
            cmd_search: Default::default(),
            dim_display: Default::default(),
            viewport_rect: egui::Rect::NOTHING,
            dim_tol_open: false,
            show_params: false,
            param_link: Default::default(),
            param_buf: Default::default(),
            param_filter: 0,
            param_phys_key: String::new(),
            param_font: 1.0,
            param_cols: [80.0, 150.0, 120.0],
            param_search: String::new(),
            param_values_edit: None,
            suppress_if_edit: None,
            target_pick: None,
            extrude_preview: Default::default(),
            preview_job: Default::default(),
            preview_part: Default::default(),
            context_target: None,
            context_edge: None,
            context_face: None,
            file_path: String::new(),
            file_dialog: None,
            saved_sig: 0,
            dirty_cache: (f64::NEG_INFINITY, false),
            dirty_generation: 0,
            unsaved_prompt: None,
            close_run: None,
            rotate_view: None,
            after_save: None,
            close_ok: false,
            dropped: None,
            window_title: String::new(),
            file_status: None,
            asm: Default::default(),
            fa: Default::default(),
            drw: Default::default(),
            cons: Default::default(),
            constrain_current_offset: false,
            doc_opts: Default::default(),
            asm_browser: Default::default(),
            gear_mesh: Default::default(),
            drive_warning: None,
            sketch_toolbar: true,
            in_place_opts: Default::default(),
            thumbnail_source: Default::default(),
            iprops: None,
            bom: None,
            asm_recognize: None,
            drive: None,
            new_file: false,
            home: home::HomeUi::default(),
            projects: Default::default(),
            pack: None,
            docs: documents::DocsUi::default(),
            sm: Default::default(),
            bom_export: None,
            face_export: None,
            tab: Tab::Model,
            tab_before_sketch: Tab::Model,
            mouse: MousePreset::Inventor,
            invert_wheel: false,
            orbit_type: camera::OrbitType::Free,
            orbit_at_cursor: true,
            zoom_to_cursor: true,
            fit_new_geometry: true,
            nav_pivot: None,
            fit_sig: None,
            show_options: false,
            colors: theme::ColorsUi::default(),
            tools: SketchTools::default(),
            text_draft: None,
            dxf_draft: None,
            doctor: None,
            design_doctor: Default::default(),
            doctor_offer: None,
            last_text: None,
            arc_drag: None,
            dragging_entity: None,
            dragging_dim: None,
            dof: None,
            show_dof: false,
            relax: false,
            slice: false,
            home_view: None,
            cube_context: false,
            view_cube: Default::default(),
            manip_drag: None,
            ff_edit: None,
            hole_drag: None,
            measure_pick: None,
            show_dims: None,
            pattern_drag: None,
            context_point: None,
            combs: Default::default(),
            handle_drag: None,
            hud: Hud::default(),
            hud_last: Default::default(),
            face_sel: None,
            edge_sel: None,
            select: Default::default(),
            pick_filter: std::cell::Cell::new(crate::command::selection::effective(
                None,
                crate::command::selection::Filter::all(),
            )),
            sel_menu: None,
            sel_menu_fresh: false,
            shift_rmb: false,
            ctrl_rmb: false,
            constraint_ring: false,
            show_open_ends: true,
            constraint_menu: None,
            constraint_menu_fresh: false,
            menu_at: None,
            motion: Default::default(),
            tab_structure: None,
            files: Default::default(),
            view_history: Default::default(),
            zoom_window: None,
            click_shift: false,
            sel: Vec::new(),
            part_search: String::new(),
            part_search_focus: false,
            browser_seen: Vec::new(),
            browser_scroll: None,
            prev_sel: Vec::new(),
            sel_key: String::new(),
            scene_sel: (Vec::new(), None),
            trim_preview: None,
            trim_side: None,
            cv: Default::default(),
            cursor_value_enabled: true,
            inject_keys: Vec::new(),
            view_before_sketch: None,
            other_in_command: false,
            other_clear: false,
            inject_click: None,
            select_other: None,
            rest: None,
            rest_clicked: false,
            edge_cache: std::cell::RefCell::new(None),
            edge_hover_memo: std::cell::RefCell::new(None),
            visible_memo: Default::default(),
            view_moving: false,
            nav_dragging: false,
            last_wheel: f64::NEG_INFINITY,
            pick_cache: std::cell::RefCell::new(None),
            body_key_frame: std::cell::RefCell::new((false, None)),
            ref_hover: None,
            confirm_delete: None,
            rename_clash: None,
            delete_opts: Default::default(),
            rename: None,
            browser_hover: None,
            work_draft: None,
            blend_draft: None,
            shell_draft: None,
            sweep_draft: None,
            loft_draft: None,
            coil_draft: None,
            rib_draft: None,
            draft_draft: None,
            part_planned: None,
            calc: Default::default(),
            thicken_draft: None,
            delete_draft: None,
            move_draft: None,
            visual_style: Default::default(),
            section: None,
            combine_draft: None,
            split_draft: None,
            pattern_draft: None,
            presets: Default::default(),
            hole_draft: None,
            hole_return: None,
            project_geometry: false,
            relink: None,
            thread_draft: None,
            sketch3d: None,
            last_pick: None,
            box_select: None,
            offset_edit: None,
            sketch_context: None,
            list_hover: None,
            mat: material::MaterialUi::load(),
            measure: Default::default(),
            recognize: Default::default(),
            diag: diag::DiagUi::new(),
            layout: layout::LayoutUi::default(),
            full_screen_cmd: None,
        };
        let (lay, options) = layout::LayoutUi::load(files::settings_path());
        // Full Screen comes back on the first frame: given to the window
        // builder together with the remembered place, Windows kept the
        // place and size and only dropped the frame.
        app.full_screen_cmd = lay.full_screen.then_some(true);
        app.layout = lay;
        app.apply_options(options);
        // Ctrl+0 is Clean Screen (Inventor), not egui's zoom reset.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        // Developer aid: start with a demo sketch, e.g. CADCRAFT3D_DEMO=slot.
        if let Some(demo) = std::env::var("CADCRAFT3D_DEMO")
            .ok()
            .and_then(|n| Demo::from_name(&n))
        {
            app.load_demo(demo);
            app.history.clear();
        } else {
            // Home first (a file given on the command line opens over it).
            app.home.load();
            if app.home.s.show_on_start {
                app.show_home();
            }
        }
        app.fit_view();
        app
    }

    // ---- model access ------------------------------------------------------

    fn part(&self) -> &PartDocument {
        match self.project.document(self.part_id).map(|d| &d.data) {
            Some(DocumentData::Part(p)) => p,
            _ => &self.fallback_part,
        }
    }

    fn part_mut(&mut self) -> &mut PartDocument {
        match self.project.document_mut(self.part_id).map(|d| &mut d.data) {
            Some(DocumentData::Part(p)) => p,
            _ => &mut self.fallback_part,
        }
    }

    /// Records the state before an action named `label` (for Undo).
    fn checkpoint(&mut self, label: &str) {
        self.history.record(label, self.project.clone());
        self.diag.checkpoint(label);
        crate::diagnostics::activity(label);
    }

    /// Re-validates UI state after the project was replaced (undo, open).
    fn after_restore(&mut self) {
        // Undo / Redo may bring other edits of linked files.
        self.asm.libs.forget_linked();
        // Tabs of this file showing a document that is gone close.
        self.prune_group_tabs();
        // Undo of New Assembly / Place from File: the active document may
        // be gone.
        if self.project.document(self.part_id).is_none()
            && let Some(d) = self.project.documents().first()
        {
            self.part_id = d.id;
        }
        if let Some(a) = self.assembly() {
            let ids: Vec<u32> = a.occurrences.iter().map(|o| o.id).collect();
            self.asm.sel.retain(|i| ids.contains(i));
            if self.tab == Tab::Model || self.tab == Tab::Sketch {
                self.tab = Tab::Assemble;
            }
        } else if self.tab == Tab::Assemble {
            self.tab = Tab::Model;
        }
        // An Edit Feature's checkpoint holds the part rolled back to the edited feature; with no
        // command open after Undo nothing would end that rollback (an empty view).
        if self.part().rollback.is_some() && !self.open_state().command_open() {
            self.end_feature_edit();
        }
        let n = self.part().sketches.len();
        if self.editing.is_some_and(|i| i >= n) {
            self.editing = None;
        }
        if self.editing.is_none() && self.tab == Tab::Sketch {
            self.tab = Tab::Model;
        }
        if matches!(self.selection, Selection::Sketch(i) if i >= n) {
            self.selection = Selection::Body;
        }
        self.mode = Mode::Normal;
        self.dragging = None;
        self.scene_dirty = true;
        self.solve();
    }

    /// Undo / Redo: a belt's warning goes with the state that caused it.
    fn drop_drive_warning(&mut self) {
        if let Some(w) = self.drive_warning.take()
            && self
                .file_status
                .as_ref()
                .is_some_and(|s| s.as_ref().unwrap_or_else(|e| e) == &w)
        {
            self.file_status = None;
        }
    }

    fn undo(&mut self) {
        if self.refuse_while_building("Undo") {
            return;
        }
        self.drop_drive_warning();
        let label = self.history.undo_label().map(str::to_owned);
        if let Some(p) = self.history.undo(self.project.clone()) {
            self.diag.undo_redo("undo", label);
            self.project = p;
            self.after_restore();
        }
    }

    fn redo(&mut self) {
        if self.refuse_while_building("Redo") {
            return;
        }
        self.drop_drive_warning();
        let label = self.history.redo_label().map(str::to_owned);
        if let Some(p) = self.history.redo(self.project.clone()) {
            self.diag.undo_redo("redo", label);
            self.project = p;
            self.after_restore();
        }
    }

    // ---- box ---------------------------------------------------------------

    fn box_size(&self) -> [Real; 3] {
        self.part()
            .features
            .iter()
            .find_map(|f| match f {
                crate::part::Feature::Box(b) => Some(b.size),
                _ => None,
            })
            .or_else(|| {
                self.part()
                    .body
                    .bounding_box()
                    .map(|(lo, hi)| (hi - lo).into())
            })
            .unwrap_or([100.0; 3])
    }

    // ---- sketches ----------------------------------------------------------

    /// Applies a picked plane for the current pick purpose.
    fn plane_picked(&mut self, plane: PlaneRef) {
        let purpose = match self.mode {
            Mode::PickPlane(p) => p,
            Mode::Normal => return,
        };
        self.mode = Mode::Normal;
        let opts = self.sketch_opts.clone();
        match purpose {
            PickPurpose::Primitive(kind) => self.primitive_plane(kind, plane),
            PickPurpose::NewSketch => {
                let name = self.part().next_sketch_name();
                self.checkpoint(&format!("Create {name}"));
                let plane = self.take_context_plane(plane);
                let on_other = matches!(&plane, crate::part::PlaneRef::Context(_));
                let placement = SketchPlacement {
                    plane,
                    ..Default::default()
                };
                match self.part_mut().create_sketch(placement, &opts) {
                    Ok(i) => {
                        if on_other {
                            self.sketch_on_other_component(i);
                        }
                        self.edit_sketch(i);
                    }
                    Err(e) => self.file_status = Some(Err(e.to_string())),
                }
            }
            PickPurpose::Redefine(i) => {
                self.checkpoint("Redefine Sketch");
                let plane = self.take_context_plane(plane);
                if let Err(e) = self.part_mut().redefine_sketch(i, plane, &opts) {
                    self.history.cancel();
                    self.file_status = Some(Err(format!("Redefine Sketch: {e}")));
                } else {
                    self.solve();
                    // The features built on the sketch follow its new plane
                    // now (an open sketch updates them on Finish Sketch).
                    if self.editing != Some(i)
                        && let Err(e) = self.part_mut().regenerate()
                    {
                        self.file_status = Some(Err(format!("Redefine Sketch: {e}")));
                    }
                    self.scene_dirty = true;
                }
            }
        }
    }

    /// Enters edit mode for sketch `i` (Edit Sketch / after creation).
    fn edit_sketch(&mut self, i: usize) {
        if i >= self.part().sketches.len() {
            return;
        }
        self.editing = Some(i);
        self.scene_dirty = true;
        self.selection = Selection::Sketch(i);
        // Finish Sketch returns to this tab (Sheet Metal stays Sheet Metal).
        if self.tab != Tab::Sketch {
            self.tab_before_sketch = self.tab;
        }
        self.tab = Tab::Sketch;
        self.tools.set_tool(Tool::Select);
        // A hole's sketch: new points are Center Points (the hole takes
        // them at Finish Sketch, `hole_takes_new_centers`).
        if self.hole_of_sketch(i).is_some() {
            self.tools.center_point = true;
        }
        self.part_mut().sketches[i].visible = true;
        if self.sketch_opts.look_at_on_create {
            let before = self.camera.clone();
            self.look_at_sketch(i);
            if self.view_before_sketch.is_none() {
                self.view_before_sketch = Some((before, self.camera.frame().0));
            }
        }
        self.solve();
    }

    /// Finish Sketch.
    fn finish_sketch(&mut self) {
        self.scene_dirty = true;
        // The sketch's box, for the view correction at the end.
        let sketch_box = self.editing.and_then(|i| self.sketch_box(i));
        // Sketches that project from this one follow it now (Inventor
        // updates projections when the source sketch is finished).
        if let Some(i) = self.editing
            && let Some(id) = self.part().sketches.get(i).map(|s| s.id.clone())
            && !self.part().link_dependents(&id).is_empty()
        {
            let _ = self.part_mut().regenerate();
            self.scene_dirty = true;
        }
        self.project_geometry = false;
        self.relink = None;
        self.slice = false;
        self.doctor = None;
        // The features using the sketch follow it now (Inventor updates the
        // model on Finish Sketch). Without this the body stayed as it was
        // until Rebuild All, and the session journal recorded that stale
        // body after every edit in the sketch (the replay then "differed").
        if let Some(i) = self.editing.take() {
            self.hole_takes_new_centers(i);
            if let Err(e) = self.part_mut().regenerate() {
                self.file_status = Some(Err(e.to_string()));
            }
            self.scene_dirty = true;
        }
        self.dragging = None;
        self.arc_drag = None;
        self.tools.set_tool(Tool::Select);
        self.tools.dim_edit = None;
        self.tools.over_prompt = None;
        self.report = None;
        // Inventor returns to the view direction from before the sketch (a
        // view the user turned meanwhile stays), about the current centre
        // and zoom: the view the user worked in counts (owner 2026-11-06).
        // Then, only if the sketch does not fit, the view zooms out from
        // there just enough to show it.
        let before = self.camera.clone();
        let mut moved = false;
        if let Some((view, look)) = self.view_before_sketch.take()
            && (self.camera.frame().0 - look).norm() < 1e-3
        {
            let (target, distance) = (self.camera.target, self.camera.distance);
            self.camera = view;
            self.camera.target = target;
            self.camera.distance = distance;
            moved = true;
        }
        if self.fit_new_geometry
            && let Some((lo, hi)) = sketch_box
            && self.viewport_rect.width() > 1.0
        {
            moved |= self.camera.zoom_out_to(lo, hi, self.viewport_rect, 8.0);
        }
        if moved {
            self.view_cube.animate(before, &mut self.camera);
        }
        // Back to the tab the sketch was opened from; no sketch open: the
        // ribbon stays where the user put it (it jumped to 3D Model after
        // every sheet metal command, owner 2026-10-26).
        if self.tab == Tab::Sketch {
            self.tab = if self
                .tab_before_sketch
                .shown(self.is_assembly(), self.is_drawing())
                && self.tab_before_sketch != Tab::Sketch
            {
                self.tab_before_sketch
            } else {
                Tab::Model
            };
        }
        // Breadcrumb: back to the command that opened the sketch.
        self.resume_suspended_draft();
        self.resume_hole();
    }

    fn look_at_sketch(&mut self, i: usize) {
        let Some(ps) = self.part().sketches.get(i) else {
            return;
        };
        let plane = ps.sketch.plane.clone();
        let (center, radius) = match self.part().body.bounding_box() {
            Some((lo, hi)) => {
                let c = nalgebra::center(&lo, &hi);
                let uv = plane.project(&c);
                (
                    plane.point_at(uv.x, uv.y),
                    nalgebra::distance(&lo, &hi) / 2.0,
                )
            }
            // No body (an assembly sketch in the tools part): about the
            // sketch's own points (the picked face's projected outline).
            None => {
                let pts: Vec<Point3> = ps
                    .sketch
                    .points()
                    // The projected origin is not on the face.
                    .filter(|(_, p)| p.position.coords.norm() > 1e-9)
                    .map(|(_, p)| ps.sketch.to_world(&p.position))
                    .collect();
                match pts.split_first() {
                    Some((first, rest)) if !rest.is_empty() => {
                        let (lo, hi) = rest
                            .iter()
                            .fold((*first, *first), |(lo, hi), p| (lo.inf(p), hi.sup(p)));
                        (
                            nalgebra::center(&lo, &hi),
                            (nalgebra::distance(&lo, &hi) / 2.0).max(10.0),
                        )
                    }
                    _ => (plane.origin, 50.0),
                }
            }
        };
        self.camera.look_at(&plane, center, radius);
    }

    /// Edit Pattern dialog OK: rebuilds the pattern with the new values.
    fn commit_edit_pattern(&mut self) {
        let (Some(i), Some((id, base))) = (self.editing, self.tools.edit_pattern) else {
            return;
        };
        let kind = self.tools.pattern_kind_from_fields(&base);
        self.checkpoint("Edit Pattern");
        let counts = std::mem::take(&mut self.tools.pattern_count_eq);
        let sk = &mut self.part_mut().sketches[i].sketch;
        match sk
            .edit_pattern(id, kind)
            .and_then(|()| sk.set_pattern_count_exprs(id, counts))
        {
            Ok(()) => {
                self.tools.edit_pattern = None;
                self.file_status = None;
            }
            Err(e) => {
                self.history.cancel();
                self.file_status = Some(Err(format!("Edit Pattern: {e}")));
            }
        }
        self.solve();
    }

    /// The last command, if it can run now (sketch tools need a sketch).
    fn repeatable(&self) -> Option<Action> {
        let env = self.alias_env();
        self.last_command.filter(|a| {
            // A command of another environment waits until it can run again.
            commands::COMMANDS
                .iter()
                .find(|c| c.action == Some(*a))
                .is_none_or(|c| c.valid_in(env))
                && (!matches!(a, Action::Tool(_)) || self.editing.is_some())
        })
    }

    /// F1: opens the specification of what the user is doing
    /// (`docs/spec/…`), as Inventor's F1 opens the help of the command.
    fn open_help(&mut self) {
        let file = if self.measure.open {
            "0.10-physical.md"
        } else if let Some(f) = self.mat.help_file() {
            f
        } else if self.work_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Work(_))))
        {
            "2.10-work-features.md"
        } else if self.sweep_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Sweep(_))))
        {
            "5.1-sweep.md"
        } else if self.loft_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Loft(_))))
        {
            "5.2-loft.md"
        } else if self.coil_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Coil(_))))
        {
            "5.3-coil.md"
        } else if self.rib_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Rib(_))))
        {
            "2.7-rib.md"
        } else if self.shell_draft.is_some() {
            "2.6-shell.md"
        } else if self.draft_draft.is_some() {
            "2.8-draft.md"
        } else if self.combine_draft.is_some()
            || self.split_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k),
                    Some(crate::part::Feature::Combine(_) | crate::part::Feature::Split(_))))
        {
            "2.13-combine-split.md"
        } else if self.sketch3d.is_some() {
            "1.10-3d-sketch.md"
        } else if let Some(d) = &self.pattern_draft {
            match d.def.kind {
                crate::part::PatternKind::Mirror { .. } => "2.12-mirror.md",
                _ => "2.11-patterns.md",
            }
        } else if self.hole_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Hole(_))))
        {
            "2.3-hole.md"
        } else if self.thread_draft.is_some()
            || matches!(self.selection, Selection::Feature(k)
                if matches!(self.part().features.get(k), Some(crate::part::Feature::Thread(_))))
        {
            "2.9-thread.md"
        } else if let Some(d) = &self.blend_draft {
            if d.def.command() == "Chamfer" {
                "2.5-chamfer.md"
            } else {
                "2.4-fillet.md"
            }
        } else if let Some(d) = &self.extrude {
            match d.def {
                DraftDef::Extrude(_) => "2.1-extrude.md",
                DraftDef::Revolve(_) => "2.2-revolve.md",
            }
        } else if self.editing.is_some() && self.project_geometry {
            "1.8-project-geometry.md"
        } else if self.editing.is_some() {
            // The tool's spec, from the command registry.
            commands::by_action(Action::Tool(self.tools.tool))
                .and_then(|c| c.spec)
                .unwrap_or("1.2-sketch-geometry.md")
        } else if matches!(self.mode, Mode::PickPlane(_)) {
            "1.1-sketch.md"
        } else {
            "0-ui.md"
        };
        // Native separators: Explorer does not open `C:\x/docs/spec/a.md`.
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("docs")
            .join("spec")
            .join(file);
        let opener = if cfg!(target_os = "windows") {
            "explorer"
        } else if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        if let Err(e) = std::process::Command::new(opener).arg(&path).spawn() {
            self.file_status = Some(Err(format!("Help: cannot open {}: {e}", path.display())));
        }
    }

    // ---- features ----------------------------------------------------------

    /// **Extrude**: opens the dialog on the edited / selected / last sketch
    /// with closed regions that is free or visible (a consumed sketch is
    /// offered only when shown, as in Inventor); a single region is
    /// pre-selected.
    fn start_extrude(&mut self) {
        self.start_feature(false);
    }

    /// **Revolve**: like Extrude; the axis is the sketch's only centerline,
    /// else it is picked next.
    fn start_revolve(&mut self) {
        self.start_feature(true);
    }

    fn start_feature(&mut self, revolve: bool) {
        let cmd = if revolve { "Revolve" } else { "Extrude" };
        let preferred = self.editing.or(match self.selection {
            Selection::Sketch(i) => Some(i),
            _ => None,
        });
        self.finish_sketch();
        self.mode = Mode::Normal;
        let n = self.part().sketches.len();
        let usable = |app: &Self, i: usize| {
            let part = app.part();
            let ps = &part.sketches[i];
            (ps.visible || part.consumers(&ps.id).is_empty())
                && !app.sketch_regions(&ps.sketch).is_empty()
        };
        // The chosen sketch with open curves only: a surface of them
        // (Inventor switches to Output Surface for an open profile).
        let open_only = preferred.filter(|&i| {
            i < n && !usable(self, i) && {
                let ps = &self.part().sketches[i];
                ps.sketch.entities().any(|(e, x)| {
                    !ps.is_reference(e)
                        && ps.sketch.style(e) == crate::sketch::Style::Normal
                        && match x {
                            crate::sketch::Entity::Line { .. }
                            | crate::sketch::Entity::Arc { .. } => true,
                            crate::sketch::Entity::Spline { points } => {
                                points.first() != points.last()
                            }
                            _ => false,
                        }
                })
            }
        });
        let Some(sketch) = open_only.or_else(|| {
            preferred
                .filter(|&i| i < n && usable(self, i))
                .or_else(|| (0..n).rev().find(|&i| usable(self, i)))
        }) else {
            // Say why, and offer Sketch Doctor on the sketch meant (spec 1.9a §3.20).
            let meant = preferred
                .filter(|&i| i < n)
                .or_else(|| (0..n).rev().find(|&i| self.why_no_profile(i).is_some()));
            let why = meant.and_then(|i| self.why_no_profile(i));
            let msg = match (&why, meant) {
                (Some(w), Some(_)) => format!("{cmd}: {w} - Sketch Doctor can repair it"),
                _ => format!("{cmd}: no free or visible sketch has a closed profile"),
            };
            self.doctor_offer = meant.filter(|_| why.is_some()).map(|i| (i, msg.clone()));
            self.file_status = Some(Err(msg));
            return;
        };
        if open_only == Some(sketch)
            && let Some(w) = self.why_no_profile(sketch)
        {
            // An open outline gives a surface (Inventor); say so, Sketch Doctor can close it.
            let msg = format!("{cmd}: {w} - a surface is made; Sketch Doctor can close it");
            self.doctor_offer = Some((sketch, msg.clone()));
            self.file_status = Some(Ok(msg));
        }
        let regions = self.sketch_regions(&self.part().sketches[sketch].sketch);
        let profiles =
            crate::part::extrude::default_profiles(&self.part().sketches[sketch], &regions);
        let operation = crate::part::Operation::default_for(&self.part().body);
        let mut draft = if revolve {
            let auto = crate::part::revolve::auto_axis(&self.part().sketches[sketch].sketch);
            let axis_set = auto.is_some();
            let mut def = crate::part::RevolveFeature::new(
                profiles,
                auto.unwrap_or(crate::part::AxisRef::Origin(0)),
            );
            def.operation = operation;
            if open_only.is_some() {
                def.output = crate::part::Output::Surface;
            }
            let mut d = ExtrudeDraft::new(sketch, DraftDef::Revolve(def));
            d.axis_pick = !axis_set;
            d.axis_set = axis_set;
            d
        } else {
            let mut def = crate::part::ExtrudeFeature::new(profiles, 10.0);
            def.extend_face = false; // Inventor: off, on by itself when needed
            def.operation = operation;
            if open_only.is_some() {
                def.output = crate::part::Output::Surface;
            }
            ExtrudeDraft::new(sketch, DraftDef::Extrude(def))
        };
        self.draft_preset_start(&mut draft.def);
        self.extrude = Some(draft);
    }

    /// **Extrude from a face** (Press/Pull): a sketch on the face with its
    /// edges projected, the face's region (under `at`) as the profile, Join.
    fn press_pull(&mut self, face: String, at: egui::Pos2) {
        self.checkpoint("Extrude Face");
        let opts = SketchOptions {
            auto_reference_edges: true,
            ..self.sketch_opts.clone()
        };
        let placement = SketchPlacement {
            plane: PlaneRef::Face(face),
            ..Default::default()
        };
        let i = match self.part_mut().create_sketch(placement, &opts) {
            Ok(i) => i,
            Err(e) => {
                self.history.cancel();
                self.file_status = Some(Err(format!("Extrude: {e}")));
                return;
            }
        };
        let sk = &self.part().sketches[i].sketch;
        let regions = self.sketch_regions(sk);
        let rect = self.viewport_rect;
        let under = self
            .camera
            .ray_plane(at, rect, &sk.plane)
            .map(|w| sk.plane.project(&w));
        let region = under
            .and_then(|q| regions.iter().find(|r| r.contains(q)))
            .or_else(|| regions.iter().max_by(|a, b| a.area().total_cmp(&b.area())));
        let Some(r) = region else {
            let _ = self.part_mut().delete_sketch(i);
            self.history.cancel();
            self.file_status = Some(Err("Extrude: the face has no closed boundary".into()));
            return;
        };
        let mut def = crate::part::ExtrudeFeature::new(
            vec![crate::part::ProfileRef::of(r, r.interior_point())],
            10.0,
        );
        def.operation = crate::part::Operation::default_for(&self.part().body);
        let mut def = DraftDef::Extrude(def);
        self.draft_preset_start(&mut def);
        self.part_mut().sketches[i].visible = false;
        self.face_sel = None;
        let mut d = ExtrudeDraft::new(i, def);
        d.temp_sketch = true;
        self.extrude = Some(d);
        self.scene_dirty = true;
    }

    /// Closes the Extrude/Revolve dialog without a feature; a sketch made
    /// for it (Press/Pull) goes too.
    fn cancel_extrude(&mut self) {
        self.cancel_primitive();
        self.shell_draft = None;
        self.sweep_draft = None;
        self.loft_draft = None;
        self.coil_draft = None;
        self.rib_draft = None;
        self.draft_draft = None;
        self.close_body_cmds();
        self.pattern_draft = None;
        self.hole_draft = None;
        self.thread_draft = None;
        self.finish_sketch3d();
        if let Some(d) = self.extrude.take()
            && d.temp_sketch
        {
            let _ = self.part_mut().delete_sketch(d.sketch);
            self.history.cancel();
            self.scene_dirty = true;
        }
        self.target_pick = None;
        self.end_feature_edit();
    }

    /// **Edit Feature** (browser, context menus): opens feature `k`'s
    /// dialog with its inputs; the part is rolled back to it (shows the
    /// body before it, so its edges / profiles can be picked again).
    pub(super) fn edit_feature_dialog(&mut self, k: usize) {
        use crate::part::Feature;
        let Some(f) = self.part().features.get(k).cloned() else {
            return;
        };
        self.finish_sketch();
        self.mode = Mode::Normal;
        self.cancel_extrude();
        self.blend_draft = None;
        self.work_draft = None;
        self.face_sel = None;
        self.edge_sel = None;
        self.selection = Selection::Feature(k);
        let sketch_of = |app: &Self, id: &str| app.part().sketches.iter().position(|s| s.id == id);
        match f {
            // Sheet metal: the Face follows its sketch, the Flange is edited
            // in Properties (height, angle).
            Feature::SheetFace(_)
            | Feature::SheetFlange(_)
            | Feature::SheetConvert(_)
            | Feature::SheetOp(_) => self.sm_edit(k),
            Feature::BodyOp(b) => match b.op {
                crate::part::BodyOp::Thicken(_) => self.thicken_edit(k),
                crate::part::BodyOp::DeleteFace(_) => self.delete_face_edit(k),
                crate::part::BodyOp::MoveBodies(_) => self.move_bodies_edit(k),
                crate::part::BodyOp::Axial(_) => {
                    self.file_status = Some(Err(
                        "Edit Feature: a library component's size comes from its table".into(),
                    ));
                }
                crate::part::BodyOp::BoltHole(_) => {
                    self.file_status = Some(Err(
                        "Edit Feature: a bolt hole follows its Bolted Connection (edit the connection)".into(),
                    ));
                }
                _ => self.surface_op_edit(k),
            },
            Feature::Extrude(e) => {
                let Some(sketch) = sketch_of(self, &e.sketch) else {
                    self.file_status =
                        Some(Err("Edit Feature: the sketch no longer exists".into()));
                    return;
                };
                self.roll_back_to(k);
                let mut d = ExtrudeDraft::new(sketch, DraftDef::Extrude(e));
                (d.edit, d.op_auto) = (Some(k), false);
                self.extrude = Some(d);
            }
            Feature::Revolve(r) => {
                let Some(sketch) = sketch_of(self, &r.sketch) else {
                    self.file_status =
                        Some(Err("Edit Feature: the sketch no longer exists".into()));
                    return;
                };
                self.roll_back_to(k);
                let mut d = ExtrudeDraft::new(sketch, DraftDef::Revolve(r));
                (d.edit, d.op_auto, d.axis_set) = (Some(k), false, true);
                self.extrude = Some(d);
            }
            Feature::Blend(b) => {
                self.roll_back_to(k);
                self.preset_edit(b.command(), &b);
                self.blend_draft = Some(blend::BlendDraft::editing(b, k));
            }
            Feature::Shell(sh) => {
                self.roll_back_to(k);
                self.preset_edit("Shell", &sh);
                self.shell_draft = Some(shell::ShellDraft::editing(sh, k));
            }
            Feature::Draft(dr) => {
                self.roll_back_to(k);
                self.preset_edit("Face Draft", &dr);
                self.draft_draft = Some(draft::DraftDraft::editing(dr, k));
            }
            Feature::Pattern(p) => {
                self.roll_back_to(k);
                self.pattern_draft = Some(pattern_feature::PatternDraft::editing(p, k));
            }
            Feature::Hole(h) => {
                self.roll_back_to(k);
                self.hole_draft = Some(hole::HoleDraft::editing(h, k));
                self.hole_load_sketch();
            }
            Feature::Thread(t) => {
                self.roll_back_to(k);
                self.thread_draft = Some(hole::ThreadDraft::editing(t, k));
            }
            Feature::Combine(c) => {
                self.roll_back_to(k);
                self.combine_draft = Some(combine_split::CombineDraft::editing(c, k));
            }
            Feature::Split(sp) => {
                self.roll_back_to(k);
                self.split_draft = Some(combine_split::SplitDraft::editing(sp, k));
            }
            Feature::Sweep(s) => self.edit_sweep(s, k),
            Feature::Loft(l) => self.edit_loft(l, k),
            Feature::Coil(c) => self.edit_coil(c, k),
            Feature::Rib(r) => self.edit_rib(r, k),
            Feature::Work(_) => self.redefine_work(k),
            // The base box is edited in Properties, which shows it as the
            // body (its sizes); `Selection::Feature` of a box showed nothing.
            Feature::Box(_) => {
                self.selection = Selection::Body;
                self.file_status = Some(Ok("Edit Feature: the Box sizes are in Properties".into()));
            }
        }
        if let Some(def) = self.extrude.as_ref().map(|d| d.def.clone()) {
            self.draft_preset_edit(&def);
        }
    }

    /// Extrude dialog: when the operation becomes Cut or Intersect and the
    /// direction is Default although the material is on the other side of
    /// the profile, the direction turns into it (Inventor points a cut into
    /// the part); back to Join / New Solid it turns back.
    pub(super) fn sync_extrude_direction(&mut self) {
        use crate::part::{ExtentDirection, Operation};
        let Some(d) = self.extrude.as_ref() else {
            return;
        };
        let DraftDef::Extrude(e) = &d.def else { return };
        let (op, last, dir, auto) = (e.operation, d.last_op, e.direction, d.auto_flipped);
        if last == Some(op) {
            return;
        }
        let removing = matches!(op, Operation::Cut | Operation::Intersect);
        let flip_to = match (last, removing) {
            // First frame: keep what the feature (or an edit) has.
            (None, _) => None,
            (Some(_), true) if dir == ExtentDirection::Default => {
                let part = self.part();
                part.sketches
                    .get(d.sketch)
                    .and_then(|ps| e.material_below(&part.body, &ps.sketch))
                    .filter(|&below| below)
                    .map(|_| ExtentDirection::Flipped)
            }
            (Some(_), false) if auto && dir == ExtentDirection::Flipped => {
                Some(ExtentDirection::Default)
            }
            _ => None,
        };
        if let Some(d) = self.extrude.as_mut() {
            d.last_op = Some(op);
            if let Some(nd) = flip_to {
                if let DraftDef::Extrude(e) = &mut d.def {
                    e.direction = nd;
                }
                d.auto_flipped = nd == ExtentDirection::Flipped;
            }
        }
    }

    /// Rebuild All (Inventor: Manage > Update): every feature of the part is
    /// recomputed from scratch, without the build cache; the status bar
    /// tells how long it took and how many features failed.
    pub(super) fn rebuild_all(&mut self) {
        // An assembly: its bolted connections are made again from their inputs.
        if self.is_assembly() {
            let n = self.bolts_follow(true);
            self.file_status = Some(Ok(format!(
                "Rebuild All: {n} bolted connection(s) made again"
            )));
            self.scene_dirty = true;
            return;
        }
        let t = std::time::Instant::now();
        // On a copy, on a worker when the option is on (spec 0.19 §3.3); no Undo step: the data
        // does not change.
        self.part_job(
            "Rebuild All",
            None,
            |part| {
                part.build_cache = Default::default();
                part.regenerate()
                    .map(|_| String::new())
                    .map_err(|e| e.to_string())
            },
            move |app, result| {
                let failed = app.part().feature_health.len();
                let n = app.part().features.len();
                app.file_status = Some(match result {
                    Err(e) => Err(background::with_cmd("Rebuild All", e)),
                    Ok(_) if failed > 0 => Err(format!(
                        "Rebuild All: {failed} of {n} features failed ({:.2} s)",
                        t.elapsed().as_secs_f64()
                    )),
                    Ok(_) => Ok(format!(
                        "Rebuild All: {n} features in {:.2} s",
                        t.elapsed().as_secs_f64()
                    )),
                });
                app.edge_cache.replace(None);
                app.scene_dirty = true;
            },
        );
    }

    /// Builds only the features before `k` (Edit Feature).
    fn roll_back_to(&mut self, k: usize) {
        self.part_mut().rollback = Some(k);
        if let Err(e) = self.part_mut().regenerate() {
            self.file_status = Some(Err(e.to_string()));
        }
        self.scene_dirty = true;
    }

    /// Ends a rollback (the edit dialog closed): the whole part again.
    pub(super) fn end_feature_edit(&mut self) {
        if self.part().rollback.is_some() {
            self.part_mut().rollback = None;
            if let Err(e) = self.part_mut().regenerate() {
                self.file_status = Some(Err(e.to_string()));
            }
            self.scene_dirty = true;
        }
    }

    /// Revolve: picks the sketch line under the cursor as the axis.
    fn axis_pick(&mut self, pos: egui::Pos2, rect: egui::Rect) {
        let Some(d) = self.extrude.as_ref() else {
            return;
        };
        let ps = &self.part().sketches[d.sketch];
        let sk = &ps.sketch;
        let screen = |id| {
            sk.point(id).and_then(|p| {
                self.camera
                    .project(&sk.plane.point_at(p.position.x, p.position.y), rect)
            })
        };
        let best = sk
            .entities()
            .filter_map(|(id, e)| match e {
                crate::sketch::Entity::Line { start, end } => {
                    let (a, b) = (screen(*start)?, screen(*end)?);
                    let ab = b - a;
                    let t = ((pos - a).dot(ab) / ab.length_sq().max(1e-9)).clamp(0.0, 1.0);
                    Some(((a + ab * t).distance(pos), id))
                }
                _ => None,
            })
            .filter(|(dist, _)| *dist <= overlay::CURVE_SNAP_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let axis = match best {
            Some((_, line)) => crate::part::AxisRef::SketchLine(line),
            None => match self.model_axis_under(pos, rect) {
                Ok(Some(a)) => a,
                Ok(None) => {
                    self.file_status = Some(Err(
                        "Revolve: pick a sketch line, a work axis or a straight edge as the axis"
                            .into(),
                    ));
                    return;
                }
                Err(e) => {
                    self.file_status = Some(Err(format!("Revolve: {e}")));
                    return;
                }
            },
        };
        if let Some(d) = self.extrude.as_mut()
            && let DraftDef::Revolve(r) = &mut d.def
        {
            r.axis = axis;
            d.axis_set = true;
            d.axis_pick = false;
            self.file_status = None;
        }
    }

    /// Revolve: a work axis or a straight model edge under the cursor as the
    /// axis, checked against the profile sketch's plane. An edge's line is
    /// put into the part's runtime work geometry for the draft (the
    /// regeneration records it again from the body before the feature).
    fn model_axis_under(
        &mut self,
        pos: egui::Pos2,
        rect: egui::Rect,
    ) -> Result<Option<crate::part::AxisRef>, String> {
        use crate::part::work::LineRef;
        let Some(sketch) = self.extrude.as_ref().map(|d| d.sketch) else {
            return Ok(None);
        };
        let axis = if let Some(work::WpInput::Line(LineRef::Work(id))) =
            self.work_axis_or_point_under(pos, rect)
        {
            crate::part::AxisRef::Work(id)
        } else if let Some(e) = self.edge_under(pos, rect) {
            let body = &self.part().body;
            if body.edge_direction(e).is_none() {
                return Err("a curved edge cannot be the axis".into());
            }
            let Some(name) = body.edge(e).and_then(|x| x.name.clone()) else {
                return Err("the edge has no name".into());
            };
            let line = LineRef::Edge(name.clone()).resolve(body, &self.part().work)?;
            self.part_mut().work.edge_lines.insert(name.clone(), line);
            crate::part::AxisRef::Edge(name)
        } else {
            return Ok(None);
        };
        let part = self.part();
        let ps = part
            .sketches
            .get(sketch)
            .ok_or("the profile sketch is gone")?;
        crate::part::revolve::resolve_axis_in(&axis, &ps.sketch, &part.work)?;
        Ok(Some(axis))
    }

    /// Extrude: a click in the graphics window toggles the region under it
    /// (in the current profile sketch, else in another visible sketch).
    fn extrude_pick(&mut self, pos: egui::Pos2, rect: egui::Rect) {
        if self.open_curve_pick(pos, rect) {
            return; // an open curve (Match Shape)
        }
        let Some(d) = self.extrude.as_ref() else {
            return;
        };
        let current = d.sketch;
        let sketches = &self.part().sketches;
        let order: Vec<usize> = std::iter::once(current)
            .chain((0..sketches.len()).filter(|&i| i != current && sketches[i].visible))
            .collect();
        for i in order {
            let sk = &self.part().sketches[i].sketch;
            let Some(world) = self.camera.ray_plane(pos, rect, &sk.plane) else {
                continue;
            };
            let uv = sk.plane.project(&world);
            let regions = self.sketch_regions(sk);
            let Some(r) = regions
                .iter()
                .filter(|r| r.contains(uv))
                .min_by(|a, b| a.area().total_cmp(&b.area()))
            else {
                continue;
            };
            let pr = crate::part::ProfileRef::of(r, r.interior_point());
            let auto = crate::part::revolve::auto_axis(sk);
            let Some(draft) = self.extrude.as_mut() else {
                return;
            };
            let switched = i != draft.sketch;
            let profiles = draft.def.profiles_mut();
            if switched {
                *profiles = vec![pr];
            } else if let Some(k) = profiles.iter().position(|p| p.sources == pr.sources) {
                profiles.remove(k);
            } else {
                profiles.push(pr);
            }
            if switched {
                draft.sketch = i;
                if let DraftDef::Revolve(r) = &mut draft.def {
                    draft.axis_set = auto.is_some();
                    draft.axis_pick = auto.is_none();
                    if let Some(a) = auto {
                        r.axis = a;
                    }
                }
            }
            return;
        }
    }

    /// Extrude / Revolve: the profiles of the dialog's sketch taken by a
    /// selection box from `a` to `b` (screen): window (left → right) takes
    /// the regions fully inside, crossing (right → left) also those it
    /// touches. No modifier replaces the profiles, Shift adds, Ctrl toggles.
    fn extrude_box_pick(
        &mut self,
        rect: egui::Rect,
        a: egui::Pos2,
        b: egui::Pos2,
        add: bool,
        toggle: bool,
    ) {
        let Some(d) = self.extrude.as_ref() else {
            return;
        };
        let Some(ps) = self.part().sketches.get(d.sketch) else {
            return;
        };
        let sk = &ps.sketch;
        let r = egui::Rect::from_two_pos(a, b);
        if r.width() < 3.0 && r.height() < 3.0 {
            return;
        }
        let window = self.select.box_mode.is_window(a.x, b.x);
        let regions = self.sketch_regions(sk);
        let screen =
            |q: crate::sketch::Point2| self.camera.project(&sk.plane.point_at(q.x, q.y), rect);
        let hits: Vec<crate::part::ProfileRef> = regions
            .iter()
            .filter(|reg| {
                let pts: Vec<egui::Pos2> = reg
                    .outer
                    .polygon(0.05)
                    .into_iter()
                    .filter_map(screen)
                    .collect();
                if pts.is_empty() {
                    return false;
                }
                if window {
                    pts.iter().all(|p| r.contains(*p))
                } else {
                    pts.iter().any(|p| r.contains(*p))
                        || screen(reg.interior_point()).is_some_and(|p| r.contains(p))
                        || {
                            // The box inside the region (no corner of the
                            // outline in the box): its centre is in the region.
                            let c = r.center();
                            self.camera
                                .ray_plane(c, rect, &sk.plane)
                                .is_some_and(|w| reg.contains(sk.plane.project(&w)))
                        }
                }
            })
            .map(|reg| crate::part::ProfileRef::of(reg, reg.interior_point()))
            .collect();
        let Some(draft) = self.extrude.as_mut() else {
            return;
        };
        let profiles = draft.def.profiles_mut();
        if !add && !toggle {
            profiles.clear();
        }
        for pr in hits {
            match profiles.iter().position(|p| p.sources == pr.sources) {
                Some(k) if toggle => {
                    profiles.remove(k);
                }
                Some(_) => {}
                None => profiles.push(pr),
            }
        }
    }

    /// A face or vertex under the cursor as an extent target: a vertex
    /// within the snap radius wins, else the face hit by the ray.
    fn target_under(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<crate::part::TargetRef> {
        let body = &self.part().body;
        let vertex = body
            .solids()
            .flat_map(|(s, _)| {
                body.solid(s)
                    .into_iter()
                    .flat_map(|sol| sol.shells.iter())
                    .flat_map(|sh| sh.faces.iter())
                    .flat_map(|&f| body.face_vertices(f))
            })
            .filter_map(|v| {
                let vx = body.vertex(v)?;
                let d = self.camera.project(&vx.point, rect)?.distance(pos);
                Some((d, vx.name.clone()?))
            })
            .filter(|(d, _)| *d <= overlay::POINT_SNAP_PX)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((_, name)) = vertex {
            return Some(crate::part::TargetRef::Vertex(name));
        }
        // A work point (To a point: the plane through it).
        if let Some(work::WpInput::Point(p @ crate::part::PointRef::Work(_))) =
            self.work_axis_or_point_under(pos, rect)
        {
            return Some(crate::part::TargetRef::Point(p));
        }
        let (origin, dir) = self.camera.ray(pos, rect)?;
        if let Some((f, _)) = self.face_hit(&origin, &dir) {
            return Some(crate::part::TargetRef::Face(body.face(f)?.name.clone()?));
        }
        // Work and origin planes.
        match self.plane_under(pos, rect, true)? {
            PlaneRef::Face(n) => Some(crate::part::TargetRef::Face(n)),
            p => Some(crate::part::TargetRef::Plane(p)),
        }
    }

    /// Applies a picked target to the dialog or to an existing feature.
    fn target_picked(&mut self, pos: egui::Pos2, rect: egui::Rect) {
        let Some((owner, slot)) = self.target_pick.take() else {
            return;
        };
        // A face of another component (edited in place): a cross-part
        // reference, added as its own Undo step (the preview needs it).
        let context = self.context_target_under(pos, rect).map(|(c, _)| {
            self.checkpoint("Reference Another Component");
            PlaneRef::Context(self.part_mut().add_context(c))
        });
        let Some(t) = context
            .map(crate::part::TargetRef::Plane)
            .or_else(|| self.target_under(pos, rect))
        else {
            self.file_status = Some(Err("Pick a face or a vertex of the model".into()));
            self.target_pick = Some((owner, slot));
            return;
        };
        // Sets the target; Inventor: Extend face to end feature turns on by
        // itself when the face does not cover the profile.
        let set = |def: &mut crate::part::ExtrudeFeature, part: &PartDocument, sketch: usize| {
            match slot {
                TargetSlot::From => def.from = Some(t.clone()),
                TargetSlot::To => def.extent = crate::part::Extent::To(t.clone()),
            }
            if let Some(ps) = part.sketches.get(sketch)
                && def.needs_extended_face(&part.body, &part.work, &ps.sketch)
            {
                def.extend_face = true;
            }
        };
        match owner {
            TargetOwner::Draft => {
                let Some(mut d) = self.extrude.take() else {
                    return;
                };
                match &mut d.def {
                    DraftDef::Extrude(e) => set(e, self.part(), d.sketch),
                    DraftDef::Revolve(r) => {
                        r.extent = crate::part::RevolveExtent::To;
                        r.to = Some(t.clone());
                    }
                }
                self.extrude = Some(d);
            }
            TargetOwner::Feature(k) => {
                if let Some(crate::part::Feature::Extrude(e)) = self.part().features.get(k).cloned()
                {
                    let mut e = e;
                    let sketch = self.part().sketches.iter().position(|s| s.id == e.sketch);
                    set(&mut e, self.part(), sketch.unwrap_or(usize::MAX));
                    self.edit_extrude(k, e);
                } else if let Some(crate::part::Feature::Revolve(mut r)) =
                    self.part().features.get(k).cloned()
                {
                    r.extent = crate::part::RevolveExtent::To;
                    r.to = Some(t.clone());
                    self.edit_feature(k, crate::part::Feature::Revolve(r));
                }
            }
        }
    }

    /// A preview by `key`: cached, or computed by `work` on a worker
    /// thread ([`PREVIEW_PENDING`] until it is done). A newer key replaces
    /// the job; the old thread's result is dropped.
    /// The preview for `key` if it needs no new work: the cached result, or
    /// "computing" while a job runs — for this key, or for an older one
    /// (one job at a time: changing a value quickly must not start a full
    /// regeneration per step; the newest key starts when the old job ends).
    /// `None`: start a job. Callers check this before copying the part, so
    /// an idle frame copies nothing.
    pub(super) fn preview_ready(&self, key: &str) -> Option<PreviewResult> {
        if let Some((k, r)) = &*self.extrude_preview.borrow()
            && k == key
        {
            return Some(r.clone());
        }
        let mut job = self.preview_job.borrow_mut();
        let (k, rx) = job.as_ref()?;
        let same = k == key;
        let done = match rx.try_recv() {
            Ok(r) => r,
            Err(std::sync::mpsc::TryRecvError::Empty) => return Some(Err(PREVIEW_PENDING.into())),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                Err("the preview could not be computed".into())
            }
        };
        let k = k.clone();
        *job = None;
        *self.extrude_preview.borrow_mut() = Some((k, done.clone()));
        // A finished job for an older key: start the current one.
        same.then_some(done)
    }

    /// A cheap signature of what the part is built from (features,
    /// sketches, End of Part, suppressions): equal means a preview's result
    /// is still the part OK would build.
    pub(super) fn part_signature(&self) -> u64 {
        use std::hash::{Hash, Hasher};
        let p = self.part();
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_vec(&p.features)
            .unwrap_or_default()
            .hash(&mut h);
        serde_json::to_vec(&p.sketches)
            .unwrap_or_default()
            .hash(&mut h);
        serde_json::to_vec(&p.user_params)
            .unwrap_or_default()
            .hash(&mut h);
        p.eop.hash(&mut h);
        let mut sup: Vec<&String> = p.suppressed.iter().collect();
        sup.sort();
        sup.hash(&mut h);
        h.finish()
    }

    /// The part the preview for `key` built from the part as it is now, if
    /// there is one (taken: it is used once).
    pub(super) fn take_preview_part(&self, key: &str) -> Option<PartDocument> {
        let sig = self.part_signature();
        let mut slot = self.preview_part.lock().ok()?;
        match slot.take() {
            Some((k, s, p)) if k == key && s == sig => Some(p),
            _ => None,
        }
    }

    pub(super) fn preview_async(
        &self,
        key: String,
        work: impl FnOnce() -> PreviewResult + Send + 'static,
    ) -> PreviewResult {
        if let Some(r) = self.preview_ready(&key) {
            return r;
        }
        let mut job = self.preview_job.borrow_mut();
        crate::diagnostics::activity(&format!(
            "preview {}",
            key.chars().take(60).collect::<String>()
        ));
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("preview".into())
            // The kernel recurses deeply on large bodies.
            .stack_size(64 << 20)
            .spawn(move || {
                let _progress = crate::part::progress::Reporter::install("Preview");
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                    .unwrap_or_else(|_| Err("internal error while computing the preview".into()));
                let _ = tx.send(r);
            });
        if spawned.is_err() {
            return Err("the preview could not be started".into());
        }
        *job = Some((key, rx));
        Err(PREVIEW_PENDING.into())
    }

    /// The edge polylines of feature `id` of `part` (a preview).
    pub(super) fn feature_polylines(part: &PartDocument, id: &str) -> Vec<Vec<Point3>> {
        let body = &part.body;
        let opts = TessellationOptions::default();
        body.feature_edges(id)
            .into_iter()
            .filter_map(|e| body.sample_edge(e, &opts).ok())
            .collect()
    }

    /// The Extrude dialog's result as edge polylines (cached by its
    /// options, computed off the frame), or why it cannot be built.
    fn extrude_preview(&self) -> Result<Vec<Vec<Point3>>, String> {
        let Some(d) = &self.extrude else {
            return Ok(Vec::new());
        };
        let open = match &d.def {
            DraftDef::Extrude(e) => e.open.is_some(),
            DraftDef::Revolve(r) => !r.open.is_empty(),
        };
        if d.def.profiles().is_empty() && !open {
            return Err("Select a profile".to_owned());
        }
        if matches!(d.def, DraftDef::Revolve(_)) && !d.axis_set {
            return Err("Pick the axis".to_owned());
        }
        // Inventor: in a part with several bodies the preview waits for the
        // Solids choice (or New Solid).
        let (op, output, chosen) = match &d.def {
            DraftDef::Extrude(e) => (e.operation, e.output, e.solids.is_empty()),
            DraftDef::Revolve(r) => (r.operation, r.output, r.solids.is_empty()),
        };
        if chosen
            && output == crate::part::Output::Solid
            && op != crate::part::Operation::NewSolid
            && self
                .part()
                .bodies_before(d.edit.unwrap_or(usize::MAX))
                .len()
                > 1
        {
            return Err(format!(
                "{}: choose the Solids to {} (or New Solid)",
                d.def.command(),
                op.label()
            ));
        }
        // The sketch's geometry too: its dimensions can be edited meanwhile.
        let sig = self
            .part()
            .sketches
            .get(d.sketch)
            .map_or(0, |ps| feature_cmd::sketch_sig(&ps.sketch));
        let key = format!("{}|{sig}|{:?}|{:?}", d.sketch, d.edit, d.def);
        // Cached or still computing: no copy of the part this frame.
        if let Some(r) = self.preview_ready(&key) {
            return r;
        }
        let mut trial = self.part().clone();
        let (sketch, def, edit) = (d.sketch, d.def.clone(), d.edit);
        self.preview_async(key, move || {
            use crate::part::Feature;
            let added = match (edit, &def) {
                (Some(k), DraftDef::Extrude(e)) => {
                    trial.replace_feature(k, Feature::Extrude(e.clone()))
                }
                (Some(k), DraftDef::Revolve(r)) => {
                    trial.replace_feature(k, Feature::Revolve(r.clone()))
                }
                (None, DraftDef::Extrude(e)) => trial.add_extrude(sketch, e.clone()),
                (None, DraftDef::Revolve(r)) => trial.add_revolve(sketch, r.clone()),
            };
            added
                .map(|id| Self::feature_polylines(&trial, &id))
                .map_err(|e| e.to_string())
        })
    }

    /// Extrude / Revolve dialog OK: adds the feature (or reports why it
    /// cannot).
    fn commit_extrude(&mut self) {
        let Some(mut d) = self.extrude.clone() else {
            return;
        };
        let cmd = if d.edit.is_some() {
            "Edit Feature"
        } else {
            d.def.command()
        };
        self.draft_preset_stamp(&mut d.def);
        let used = d.def.clone();
        let (edit, sketch, def) = (d.edit, d.sketch, d.def);
        // Built on a copy, on a worker when the option is on (spec 0.19 §3.3); a failed edit
        // leaves the part as it is, still rolled back to the edited feature.
        self.part_job(
            cmd,
            Some(cmd),
            move |part| {
                match (edit, def) {
                    (Some(k), DraftDef::Extrude(e)) => {
                        part.replace_feature(k, crate::part::Feature::Extrude(e))
                    }
                    (Some(k), DraftDef::Revolve(r)) => {
                        part.replace_feature(k, crate::part::Feature::Revolve(r))
                    }
                    (None, DraftDef::Extrude(e)) => part.add_extrude(sketch, e),
                    (None, DraftDef::Revolve(r)) => part.add_revolve(sketch, r),
                }
                .map_err(|e| e.to_string())
            },
            move |app, result| match result {
                Ok(_) => {
                    app.selection = Selection::Body;
                    app.extrude = None;
                    app.target_pick = None;
                    app.file_status = None;
                    app.draft_preset_used(&used, edit.is_none());
                    app.scene_dirty = true;
                }
                Err(e) if e.starts_with(cmd) => app.file_status = Some(Err(e)),
                Err(e) => app.file_status = Some(Err(format!("{cmd}: {e}"))),
            },
        );
    }

    /// The manipulators shown now: the open dialog's, else the selected
    /// feature's (not while a sketch is edited).
    fn handles(&self) -> Option<(ManipOwner, Vec<manip::Handle>)> {
        use crate::part::Feature;
        let part = self.part();
        // Offset work planes: the distance arrow from the base plane.
        let offset = |base: &PlaneRef, d: f64| {
            let p = crate::part::placement::plane_of(base, &part.body, &part.work).ok()?;
            let (c, _) = self.work_plane_frame(&p);
            Some(vec![manip::plane_offset_handle(
                c,
                p.normal.into_inner(),
                d,
            )])
        };
        use crate::part::{WorkDef, WorkPlaneDef};
        if self.hole_draft.is_some() {
            let hs: Vec<_> = self.hole_handles().into_iter().map(|(_, h)| h).collect();
            return (!hs.is_empty()).then_some((ManipOwner::Hole, hs));
        }
        if self.blend_draft.is_some() {
            let hs = self.blend_handles();
            return (!hs.is_empty()).then_some((ManipOwner::Blend, hs));
        }
        if self.sm.draft.is_some() {
            let hs = self.sm_handles();
            return (!hs.is_empty()).then_some((ManipOwner::SheetMetal, hs));
        }
        if self
            .part_planned
            .as_ref()
            .is_some_and(direct_edit::is_direct)
        {
            let hs = self.direct_handles();
            return (!hs.is_empty()).then_some((ManipOwner::Direct, hs));
        }
        if let Some(d) = &self.work_draft {
            return match d.def() {
                Ok(WorkDef::Plane(WorkPlaneDef::Offset { base, distance })) => {
                    Some((ManipOwner::Work, offset(&base, distance)?))
                }
                Ok(def) => Some((ManipOwner::Work, self.work_angle_handle(&def)?)),
                _ => None,
            };
        }
        if let Selection::Feature(k) = self.selection
            && self.editing.is_none()
            && let Some(Feature::Work(_)) = part.features.get(k)
        {
            // While its handle is dragged the arrow follows the pending value
            // (the feature itself changes on release).
            let Some(Feature::Work(w)) = self.pending_work(k) else {
                return None;
            };
            return match &w.def {
                WorkDef::Plane(WorkPlaneDef::Offset { base, distance }) => {
                    Some((ManipOwner::Feature(k), offset(base, *distance)?))
                }
                def => Some((ManipOwner::Feature(k), self.work_angle_handle(def)?)),
            };
        }
        if let Some(d) = &self.extrude {
            let sk = &part.sketches.get(d.sketch)?.sketch;
            let h = match &d.def {
                DraftDef::Extrude(e) => manip::extrude_handles(e, sk),
                DraftDef::Revolve(_) if !d.axis_set => Vec::new(),
                DraftDef::Revolve(r) => manip::revolve_handles(r, sk, &part.work),
            };
            return Some((ManipOwner::Draft, h));
        }
        if self.shell_draft.is_some() {
            return Some((ManipOwner::Shell, self.shell_handles()));
        }
        let Selection::Feature(k) = self.selection else {
            return None;
        };
        if self.editing.is_some() || part.feature_health.contains_key(part.features.get(k)?.id()) {
            return None;
        }
        let f = part.features.get(k)?;
        let sk = &part
            .sketches
            .iter()
            .find(|s| Some(s.id.as_str()) == f.sketch())?
            .sketch;
        let h = match f {
            Feature::Extrude(e) => manip::extrude_handles(e, sk),
            Feature::Revolve(r) => manip::revolve_handles(r, sk, &part.work),
            _ => Vec::new(),
        };
        Some((ManipOwner::Feature(k), h))
    }

    /// Work feature `k` as it would be with the value of its dragged handle
    /// (unchanged when nothing is dragged).
    pub(super) fn pending_work(&self, k: usize) -> Option<crate::part::Feature> {
        let mut f = self.part().features.get(k).cloned()?;
        if let Some((ManipOwner::Feature(kk), h, v)) = &self.manip_drag
            && *kk == k
            && v.is_finite()
        {
            crate::part::params::set_feature_field_value(&mut f, h.field, *v);
        }
        Some(f)
    }

    /// Handles of the interpolation splines of sketch `i` (not projected
    /// ones): the set ones, and on a selected spline one per fit point (grey
    /// = free: dragging it activates the handle).
    fn spline_grips(&self, i: usize) -> Vec<SplineGrip> {
        let ps = &self.part().sketches[i];
        let sk = &ps.sketch;
        let mut out = Vec::new();
        for (e, ent) in sk.entities() {
            let crate::sketch::Entity::Spline { points } = ent else {
                continue;
            };
            // A projected spline follows its model edge: no handles.
            if ps.is_reference(e) {
                continue;
            }
            let Some(fit) = sk.spline_fit(e) else {
                continue;
            };
            let selected = self.tools.selected.contains(&e);
            let n = points.len();
            // A closed curve's last point is its first.
            let count = if fit.closed { n - 1 } else { n };
            for k in 0..count {
                let set = fit.handle(k, n).is_some();
                if !set && !selected {
                    continue;
                }
                let Some((base, grip)) = sk.spline_handle_grip_at(e, k) else {
                    continue;
                };
                out.push(SplineGrip {
                    spline: e,
                    k,
                    base,
                    grip,
                    set,
                });
            }
        }
        out
    }

    /// The spline handle grip under `pos` (screen).
    fn spline_grip_at(
        &self,
        i: usize,
        rect: egui::Rect,
        pos: egui::Pos2,
    ) -> Option<(EntityId, usize)> {
        let sk = &self.part().sketches[i].sketch;
        self.spline_grips(i)
            .into_iter()
            .filter_map(|g| {
                let s = self
                    .camera
                    .project(&sk.plane.point_at(g.grip.x, g.grip.y), rect)?;
                Some(((g.spline, g.k), s.distance(pos)))
            })
            .filter(|(_, d)| *d <= 8.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(g, _)| g)
    }

    /// Curves of sketch `i` taken by a selection box from `a` to `b`
    /// (screen): window = fully inside, crossing (b left of a) = touching.
    fn box_hits(&self, i: usize, rect: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> Vec<EntityId> {
        let sk = &self.part().sketches[i].sketch;
        let r = egui::Rect::from_two_pos(a, b);
        let window = self.select.box_mode.is_window(a.x, b.x);
        let seg_hits = |p: egui::Pos2, q: egui::Pos2| {
            if r.contains(p) || r.contains(q) {
                return true;
            }
            // Segment against the 4 box edges.
            let cross = |a: egui::Pos2, b: egui::Pos2, c: egui::Pos2, d: egui::Pos2| {
                let o = |p: egui::Pos2, q: egui::Pos2, r: egui::Pos2| {
                    (q - p).x * (r - p).y - (q - p).y * (r - p).x
                };
                o(a, b, c) * o(a, b, d) < 0.0 && o(c, d, a) * o(c, d, b) < 0.0
            };
            let c = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
            ];
            (0..4).any(|k| cross(p, q, c[k], c[(k + 1) % 4]))
        };
        sk.entities()
            .filter_map(|(id, _)| {
                let pts: Vec<egui::Pos2> = overlay::polyline(sk, id)
                    .iter()
                    .filter_map(|q| self.camera.project(&sk.plane.point_at(q.x, q.y), rect))
                    .collect();
                if pts.is_empty() {
                    return None;
                }
                let taken = if window {
                    pts.iter().all(|p| r.contains(*p))
                } else {
                    pts.windows(2).any(|w| seg_hits(w[0], w[1]))
                        || pts.iter().any(|p| r.contains(*p))
                };
                taken.then_some(id)
            })
            .collect()
    }

    /// Points of sketch `i` on no curve (a Center Point of a hole, a sketch
    /// point) inside a selection box.
    fn box_points(&self, i: usize, rect: egui::Rect, a: egui::Pos2, b: egui::Pos2) -> Vec<PointId> {
        let sk = &self.part().sketches[i].sketch;
        let r = egui::Rect::from_two_pos(a, b);
        sk.points()
            .filter(|(id, _)| !sk.entities().any(|(_, e)| e.points().contains(id)))
            .filter(|(_, p)| {
                self.camera
                    .project(&sk.plane.point_at(p.position.x, p.position.y), rect)
                    .is_some_and(|q| r.contains(q))
            })
            .map(|(id, _)| id)
            .collect()
    }

    /// The visible edges of the body as polylines (cached per body).
    /// A cheap signature of the body: changes when it is rebuilt.
    pub(super) fn body_key(&self) -> String {
        if let (true, Some(k)) = &*self.body_key_frame.borrow() {
            return k.clone();
        }
        let _t = frame_trace::span("body key");
        let k = self.compute_body_key();
        let mut c = self.body_key_frame.borrow_mut();
        if c.0 {
            c.1 = Some(k.clone());
        }
        k
    }

    fn compute_body_key(&self) -> String {
        // Called many times a frame (every `picker()`, every hidden-line
        // test): no walk over the face meshes. `bounding_box` reads every
        // mesh position — on a 2500-hole pattern a selected face made frames
        // take 80 ms. The vertices' box plus the mesh sizes catch a rebuild.
        self.part().body_signature()
    }

    /// The picking data of the current body.
    pub(super) fn picker(&self) -> std::rc::Rc<PickCache> {
        let key = self.body_key();
        if let Some((k, v)) = &*self.pick_cache.borrow()
            && *k == key
        {
            return v.clone();
        }
        let _t = frame_trace::span("pick cache build");
        let v = std::rc::Rc::new(PickCache::build(&self.part().body, &self.hidden_faces()));
        *self.pick_cache.borrow_mut() = Some((key, v.clone()));
        v
    }

    fn edge_polylines(&self) -> EdgePolylines {
        let body = &self.part().body;
        let key = self.body_key();
        if let Some((k, v)) = &*self.edge_cache.borrow()
            && *k == key
        {
            return v.clone();
        }
        let _t = frame_trace::span("edge polylines build");
        let opts = TessellationOptions::default();
        let shown = self.shown_edges();
        let v: EdgePolylines = std::rc::Rc::new(EdgeSet::new(
            body.visible_edges()
                .into_iter()
                .filter(|e| shown.as_ref().is_none_or(|s| s.contains(e)))
                .filter(|&e| body.solids().any(|(_, s)| !s.open) || body.edge(e).is_some())
                .filter_map(|e| Some((e, body.sample_edge(e, &opts).ok()?)))
                .collect(),
        ));
        *self.edge_cache.borrow_mut() = Some((key, v.clone()));
        v
    }

    /// The visible model edge under `pos` (within `POINT_PICK_PX`); edges
    /// hidden behind a face do not count.
    fn edge_under(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<crate::kernel::EdgeId> {
        match self.other_choice(pos) {
            Some(select::SelItem::Edge(e)) => return Some(*e),
            Some(_) => return None,
            None => {}
        }
        if !self.cat_on(crate::command::selection::Category::Edge) {
            return None;
        }
        let key = HoverKey::new(pos, rect, &self.camera, self.body_key());
        if let Some((k, e)) = &*self.edge_hover_memo.borrow()
            && *k == key
        {
            return *e;
        }
        let (origin, dir) = self.camera.ray(pos, rect)?;
        // Unit direction: ray parameters are then mm, which the occlusion
        // tolerance below assumes (an unscaled ray let hidden edges through).
        let dir = dir.try_normalize(1e-12)?;
        let _t = frame_trace::span("edge under");
        let picker = self.picker();
        let edges = self.edge_polylines();
        let e = hover_edge(
            &picker,
            &edges,
            &self.camera.screen(rect),
            pos,
            &origin,
            &dir,
        );
        *self.edge_hover_memo.borrow_mut() = Some((key, e));
        e
    }

    /// Draws the Select Other control and handles its arrows; returns
    /// whether the current candidate was accepted (click on its name).
    fn select_other_ui(&mut self, ui: &mut egui::Ui, rect: egui::Rect) -> bool {
        let Some(so) = self.select_other.clone() else {
            return false;
        };
        let n = so.items.len();
        let label = self.item_label(&so.items[so.index]);
        let (step, accept) = select_other_chip(ui.ctx(), rect, so.at, so.index, n, &label);
        if step != 0
            && let Some(so) = &mut self.select_other
        {
            so.index = (so.index as i32 + step).rem_euclid(n as i32) as usize;
        }
        accept
    }

    /// "Edge · Extrusion1 · L 40.00 mm"; with Application Options →
    /// Internal names "Edge Extrusion1:… · L 40.00 mm" (unnamed edges: by
    /// their faces).
    fn edge_description(&self, e: crate::kernel::EdgeId) -> String {
        let body = &self.part().body;
        let len: f64 = self
            .edge_polylines()
            .iter()
            .find(|(id, _)| *id == e)
            .map_or(0.0, |(_, p)| {
                p.windows(2).map(|w| (w[1] - w[0]).norm()).sum()
            });
        let name = body
            .edge(e)
            .and_then(|x| x.name.clone())
            .unwrap_or_else(|| {
                self.picker()
                    .faces_of(e)
                    .into_iter()
                    .filter_map(|f| body.face(f).and_then(|f| f.name.clone()))
                    .collect::<Vec<_>>()
                    .join(" | ")
            });
        if !self.internal_names {
            let feature = self
                .edge_feature(e)
                .map(|k| format!("  ·  {}", self.part().features[k].name()))
                .unwrap_or_default();
            return format!("Edge{feature}  ·  L {len:.2} mm");
        }
        format!("Edge {name}  ·  L {len:.2} mm")
    }

    /// The feature behind an edge: that of its first named face.
    fn edge_feature(&self, e: crate::kernel::EdgeId) -> Option<usize> {
        let body = &self.part().body;
        self.picker()
            .faces_of(e)
            .into_iter()
            .filter_map(|f| body.face(f).and_then(|f| f.name.clone()))
            .find_map(|n: String| self.face_feature(&n))
    }

    /// Suggestions next to a selected edge: Fillet, Chamfer and Edit Feature.
    fn edge_toolbar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        use icons::Icon;
        let Some((e, at)) = self.edge_sel else {
            return;
        };
        let feature = self.edge_feature(e);
        let pos = egui::pos2(
            (at.x + 14.0).min(rect.right() - 100.0),
            (at.y - 44.0).max(rect.top() + 4.0),
        );
        let mut edit = false;
        let mut start = None;
        egui::Area::new(egui::Id::new("edge_toolbar"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(3.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let b = |ui: &mut egui::Ui, icon, tip: &str, on: bool| {
                                ribbon::icon_button(
                                    ui,
                                    icon,
                                    "",
                                    ribbon::Size::Mini,
                                    on,
                                    false,
                                    false,
                                )
                                .on_hover_text(tip)
                                .clicked()
                            };
                            if b(ui, Icon::FilletEdge, "Fillet this edge", true) {
                                start = Some(false);
                            }
                            if b(ui, Icon::ChamferEdge, "Chamfer this edge", true) {
                                start = Some(true);
                            }
                            if b(ui, Icon::Extrude, "Edit Feature", feature.is_some()) {
                                edit = true;
                            }
                        });
                    });
            });
        if edit && let Some(k) = feature {
            self.edge_sel = None;
            self.edit_feature_dialog(k);
        }
        if let Some(chamfer) = start {
            self.start_blend(chamfer, Some(e));
        }
    }

    /// The feature that made the face `name` (its topology-name prefix).
    fn face_feature(&self, name: &str) -> Option<usize> {
        let prefix = name.split(':').next()?;
        let id = prefix.split('#').next()?;
        self.part().features.iter().position(|f| f.id() == id)
    }

    /// "Face Extrusion1:End · Extrusion1 · Solid2" for the tooltip.
    fn face_description(&self, name: &str) -> String {
        let part = self.part();
        let mut text = if self.internal_names {
            format!("Face {name}")
        } else {
            "Face".to_owned()
        };
        if let Some(k) = self.face_feature(name) {
            text.push_str(&format!("  ·  {}", part.features[k].name()));
        }
        let body = &part.body;
        let solid = body.find_face(name).and_then(|f| {
            body.solids()
                .find(|(_, s)| s.shells.iter().any(|sh| sh.faces.contains(&f)))
                .and_then(|(_, s)| s.name.clone())
        });
        if let Some(s) = solid
            && let Some((_, label)) = part
                .bodies_before(usize::MAX)
                .into_iter()
                .find(|(n, _)| *n == s)
        {
            text.push_str(&format!("  ·  {label}"));
        }
        text
    }

    /// Suggestions next to a selected face (0.9 §6): New Sketch, Edit
    /// Feature, Edit Sketch, Look At.
    fn face_toolbar(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        use icons::Icon;
        let Some((name, at)) = self.face_sel.clone() else {
            return;
        };
        let feature = self.face_feature(&name);
        let sketch = feature.and_then(|k| {
            let id = self.part().features[k].sketch()?.to_owned();
            self.part().sketches.iter().position(|s| s.id == id)
        });
        let pos = egui::pos2(
            (at.x + 14.0).min(rect.right() - 130.0),
            (at.y - 44.0).max(rect.top() + 4.0),
        );
        let mut act: Option<u8> = None;
        egui::Area::new(egui::Id::new("face_toolbar"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style())
                    .inner_margin(3.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            let b = |ui: &mut egui::Ui, icon, tip: &str, on: bool| {
                                ribbon::icon_button(
                                    ui,
                                    icon,
                                    "",
                                    ribbon::Size::Mini,
                                    on,
                                    false,
                                    false,
                                )
                                .on_hover_text(tip)
                                .clicked()
                            };
                            if b(ui, Icon::StartSketch, "New Sketch on this face", true) {
                                act = Some(0);
                            }
                            if b(
                                ui,
                                Icon::Extrude,
                                "Extrude this face (Press/Pull: Join outwards; Cut + Flipped inwards)",
                                true,
                            ) {
                                act = Some(4);
                            }
                            if b(ui, Icon::Part, "Edit Feature", feature.is_some()) {
                                act = Some(1);
                            }
                            if b(ui, Icon::Line, "Edit Sketch", sketch.is_some()) {
                                act = Some(2);
                            }
                            if b(ui, Icon::LookAt, "Look At this face", true) {
                                act = Some(3);
                            }
                        });
                    });
            });
        match act {
            Some(0) => {
                self.face_sel = None;
                self.mode = Mode::PickPlane(PickPurpose::NewSketch);
                self.plane_picked(PlaneRef::Face(name));
            }
            Some(4) => self.press_pull(name, at),
            Some(1) => {
                self.face_sel = None;
                if let Some(k) = feature {
                    self.edit_feature_dialog(k);
                }
            }
            Some(2) => {
                self.face_sel = None;
                if let Some(i) = sketch {
                    self.edit_sketch(i);
                }
            }
            Some(3) => self.look_at_face(name),
            _ => {}
        }
    }

    /// Look At face `name`: the view square to it, the body fitted.
    pub(super) fn look_at_face(&mut self, name: String) {
        let placement = crate::part::SketchPlacement {
            plane: PlaneRef::Face(name),
            ..Default::default()
        };
        let body = &self.part().body;
        if let Ok(plane) = placement.resolve(body, &crate::kernel::Plane::xy()) {
            let (center, radius) = match body.bounding_box() {
                Some((lo, hi)) => {
                    let uv = plane.project(&nalgebra::center(&lo, &hi));
                    (
                        plane.point_at(uv.x, uv.y),
                        nalgebra::distance(&lo, &hi) / 2.0,
                    )
                }
                None => (plane.origin, 50.0),
            };
            self.camera.look_at(&plane, center, radius);
        }
    }

    /// Dynamic Input fields of the current tool and step.
    pub(super) fn hud_fields(&self) -> &'static [&'static str] {
        if self.editing.is_none() {
            return &[];
        }
        match (self.tools.tool, self.tools.pick_count()) {
            // The first point by coordinates (sketch X/Y).
            (
                Tool::Line
                | Tool::CircleCenter
                | Tool::RectTwoPoint
                | Tool::RectCenter
                | Tool::Point
                | Tool::Move
                | Tool::Copy
                | Tool::Rotate,
                0,
            ) => &["X", "Y"],
            (Tool::Line, 1) => &["Length", "Angle"],
            (Tool::CircleCenter, 1) => &["Diameter"],
            (Tool::RectTwoPoint | Tool::RectCenter, 1) => &["Width", "Height"],
            (Tool::Move | Tool::Copy, 1) => &["Delta X", "Delta Y"],
            (Tool::Rotate, 2) => &["Angle"],
            (Tool::Offset, 1) => &["Distance"],
            _ => &[],
        }
    }

    /// The curve the Offset tool offsets (its first click).
    fn offset_source(&self) -> Option<EntityId> {
        match self.tools.first_snap() {
            Some(Snap::OnEntity(e)) if self.tools.tool == Tool::Offset => Some(e),
            _ => None,
        }
    }

    /// The offset distance at `at` (signed, left of the curve positive).
    fn offset_at(&self, at: Point2) -> Option<f64> {
        let i = self.editing?;
        let e = self.offset_source()?;
        self.part().sketches[i].sketch.offset_side(e, at).ok()
    }

    /// The values the cursor gives now (mm; angles in degrees).
    pub(super) fn hud_live(&self, pick: &Pick) -> [f64; 2] {
        let Some(a) = self.tools.first_pick() else {
            return [pick.pos.x, pick.pos.y];
        };
        let d = pick.pos - a;
        match self.tools.tool {
            Tool::Move | Tool::Copy => [d.x, d.y],
            Tool::Rotate => {
                let r = self.tools.pick_pos(1).map_or(d, |p| p - a);
                [(r.x * d.y - r.y * d.x).atan2(r.dot(&d)).to_degrees(), 0.0]
            }
            Tool::Line => [d.norm(), d.y.atan2(d.x).to_degrees()],
            Tool::CircleCenter => [2.0 * d.norm(), 0.0],
            Tool::RectTwoPoint => [d.x.abs(), d.y.abs()],
            Tool::RectCenter => [2.0 * d.x.abs(), 2.0 * d.y.abs()],
            Tool::Offset => [self.offset_at(pick.pos).map_or(0.0, f64::abs), 0.0],
            _ => [0.0, 0.0],
        }
    }

    /// The cursor pick moved to honour the locked values.
    fn hud_apply(&self, mut pick: Pick) -> Pick {
        let v = self.hud.vals;
        if self.hud_fields().is_empty() || (v[0].is_none() && v[1].is_none()) {
            return pick;
        }
        let Some(a) = self.tools.first_pick() else {
            // First point: absolute coordinates.
            pick.pos = Point2::new(v[0].unwrap_or(pick.pos.x), v[1].unwrap_or(pick.pos.y));
            pick.snap = Snap::None;
            pick.infer = None;
            pick.align = Align::default();
            return pick;
        };
        let d = pick.pos - a;
        let sign = |x: f64| if x < 0.0 { -1.0 } else { 1.0 };
        pick.pos = match self.tools.tool {
            Tool::Move | Tool::Copy => {
                a + crate::sketch::Vector2::new(v[0].unwrap_or(d.x), v[1].unwrap_or(d.y))
            }
            Tool::Rotate => {
                let r = self.tools.pick_pos(1).map_or(d, |p| p - a);
                let Some(ang) = v[0] else { return pick };
                let (s, c) = ang.to_radians().sin_cos();
                a + crate::sketch::Vector2::new(c * r.x - s * r.y, s * r.x + c * r.y)
            }
            Tool::Line => {
                let ang = v[1].map_or(d.y.atan2(d.x), f64::to_radians);
                let dir = crate::sketch::Vector2::new(ang.cos(), ang.sin());
                let len = v[0].unwrap_or_else(|| d.dot(&dir).max(0.0));
                a + dir * len
            }
            Tool::CircleCenter => {
                let dir = d
                    .try_normalize(1e-12)
                    .unwrap_or(crate::sketch::Vector2::x());
                a + dir * (v[0].unwrap_or(2.0 * d.norm()) / 2.0)
            }
            Tool::RectTwoPoint => {
                let w = v[0].map_or(d.x, |w| w * sign(d.x));
                let h = v[1].map_or(d.y, |h| h * sign(d.y));
                a + crate::sketch::Vector2::new(w, h)
            }
            Tool::RectCenter => {
                let w = v[0].map_or(d.x, |w| w / 2.0 * sign(d.x));
                let h = v[1].map_or(d.y, |h| h / 2.0 * sign(d.y));
                a + crate::sketch::Vector2::new(w, h)
            }
            Tool::Offset => {
                // On the cursor's side, at the typed distance: Newton steps
                // along the distance's gradient (exact for lines and arcs).
                let Some(want) = v[0] else { return pick };
                let Some(d0) = self.offset_at(pick.pos) else {
                    return pick;
                };
                let target = if d0 < 0.0 { -want } else { want };
                let mut q = pick.pos;
                for _ in 0..8 {
                    let Some(d) = self.offset_at(q) else { break };
                    let h = 1e-4 * (1.0 + want.abs());
                    let (Some(dx), Some(dy)) = (
                        self.offset_at(q + crate::sketch::Vector2::new(h, 0.0)),
                        self.offset_at(q + crate::sketch::Vector2::new(0.0, h)),
                    ) else {
                        break;
                    };
                    let g = crate::sketch::Vector2::new(dx - d, dy - d) / h;
                    if g.norm_squared() < 1e-12 || (d - target).abs() < 1e-10 {
                        break;
                    }
                    q += g * ((target - d) / g.norm_squared());
                }
                q
            }
            _ => pick.pos,
        };
        pick.snap = Snap::None;
        pick.infer = None;
        pick.align = Align::default();
        pick
    }

    /// Keys for the HUD: digits / . / - / Backspace type into the focused
    /// field, Tab moves on (locking the typed value), Enter places the point,
    /// Esc clears. Returns true when the keys were taken.
    fn hud_keys(&mut self, ctx: &egui::Context) -> bool {
        let n = self.hud_fields().len();
        if n == 0 {
            return false;
        }
        let mut typed = String::new();
        // A value starts with a digit, a sign, a point or a bracket; after
        // that the field takes an expression too (`10+5`, `d0*2`, `1 in`):
        // letters then belong to the field, not to the shortcuts.
        let started = !self.hud.text.is_empty();
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Text(t)
                    if t.chars().all(|c| {
                        c.is_ascii_digit()
                            || ".,-(".contains(c)
                            || (started || !typed.is_empty())
                                && (c.is_ascii_alphanumeric() || "_+*/^() ".contains(c))
                    }) =>
                {
                    typed.push_str(t);
                    false
                }
                _ => true,
            })
        });
        let mut took = !typed.is_empty();
        self.hud.text.push_str(&typed.replace(',', "."));
        let tab = std::mem::take(&mut self.hud.tab);
        // Up: the value typed last time into this field.
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::ArrowUp))
            && let Some(name) = self.hud_fields().get(self.hud.focus)
            && let Some(v) = self.hud_last.get(name)
        {
            self.hud.text = format!("{v}");
            took = true;
        }
        let (bs, enter, esc) = ctx.input_mut(|i| {
            (
                i.consume_key(egui::Modifiers::NONE, Key::Backspace),
                !self.hud.text.is_empty() || self.hud.vals.iter().any(Option::is_some),
                i.key_pressed(Key::Escape),
            )
        });
        if bs {
            self.hud.text.pop();
            took = true;
        }
        // The field's value: an expression with the part's parameters (the
        // field's unit for bare numbers: degrees for angles, mm otherwise).
        let params: std::collections::HashMap<String, crate::part::expr::Value> = self
            .part()
            .parameter_table()
            .into_iter()
            .map(|r| (r.name.clone(), r.as_value()))
            .collect();
        let angle = |hud: &Hud, names: &[&str]| {
            names.get(hud.focus).is_some_and(|n| n.starts_with("Angle"))
        };
        let names = self.hud_fields();
        let lock = |hud: &mut Hud| {
            let unit = if angle(hud, names) {
                crate::part::expr::Unit::Deg
            } else {
                crate::part::expr::Unit::Mm
            };
            if let Ok((v, _)) =
                crate::part::expr::eval(hud.text.trim(), unit, &|n| params.get(n).cloned())
            {
                hud.vals[hud.focus] = Some(unit.to_display(v));
            }
            hud.text.clear();
        };
        if tab != 0 {
            lock(&mut self.hud);
            self.hud.focus = (self.hud.focus as i32 + tab).rem_euclid(n as i32) as usize;
            took = true;
        }
        if enter && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter)) {
            lock(&mut self.hud);
            if let Some(p) = self.last_pick {
                let p = self.hud_apply(p);
                self.hud_click(p);
            }
            took = true;
        }
        if esc && (!self.hud.text.is_empty() || self.hud.vals.iter().any(Option::is_some)) {
            self.hud.vals = [None, None];
            self.hud.text.clear();
            took = true;
        }
        took
    }

    /// A click of a drawing tool; values locked in the HUD become
    /// dimensions of the new geometry.
    fn hud_click(&mut self, pick: Pick) {
        let Some(i) = self.editing else { return };
        // Remember typed values per field (Up recalls them).
        for (k, name) in self.hud_fields().iter().enumerate() {
            if let Some(v) = self.hud.vals[k] {
                self.hud_last.insert(name, v);
            }
        }
        // Coordinates of a first point only place it.
        let vals = if self.hud_fields().is_empty() || self.tools.pick_count() == 0 {
            [None, None]
        } else {
            self.hud.vals
        };
        let tool = self.tools.tool;
        let sk = &self.part().sketches[i].sketch;
        let before: std::collections::HashSet<EntityId> = sk.entities().map(|(e, _)| e).collect();
        // The line the chain continues from (for an angle dimension).
        let prev_line = match self.tools.first_snap() {
            Some(Snap::Point(p)) => sk
                .entities()
                .find(|(_, e)| e.is_line() && e.endpoints().contains(&p))
                .map(|(e, _)| e),
            _ => None,
        };
        let offset_of = self.offset_source();
        let offset_loop = self.tools.offset_loop;
        self.tools.swap_direction = self.click_shift;
        // A click this near the first point closes a spline (the snap radius).
        self.tools.close_reach = {
            let per_px = 2.0 * self.camera.distance * (self.camera.fov_y / 2.0).tan()
                / f64::from(self.viewport_rect.height().max(1.0));
            per_px * f64::from(overlay::POINT_SNAP_PX)
        };
        self.tool_op(|t, ps| t.click(ps, pick));
        if vals.iter().all(Option::is_none) {
            return;
        }
        let sk = &mut self.part_mut().sketches[i].sketch;
        let new: Vec<EntityId> = sk
            .entities()
            .map(|(e, _)| e)
            .filter(|e| !before.contains(e))
            .collect();
        let mut extra: Vec<crate::sketch::Constraint> = Vec::new();
        use crate::sketch::Constraint as C;
        match tool {
            Tool::Line => {
                if let Some(&l) = new
                    .iter()
                    .find(|e| sk.entity(**e).is_some_and(|x| x.is_line()))
                {
                    let (a, b) = sk.line_points(l).unwrap_or_default();
                    if let Some(len) = vals[0] {
                        extra.push(C::Distance { a, b, value: len });
                    }
                    if let Some(ang) = vals[1] {
                        let q = (ang / 90.0).round();
                        if (ang - q * 90.0).abs() < 1e-9 {
                            extra.push(if (q as i64).rem_euclid(2) == 0 {
                                C::Horizontal { line: l }
                            } else {
                                C::Vertical { line: l }
                            });
                        } else if let Some(pl) = prev_line
                            && let (Some((p0, p1)), Some((q0, q1))) =
                                (sk.line_geometry(pl), sk.line_geometry(l))
                        {
                            // Angle to the previous line of the chain, as now drawn.
                            let (u, w) = (p1 - p0, q1 - q0);
                            let v = (u.x * w.y - u.y * w.x).atan2(u.dot(&w));
                            extra.push(C::Angle {
                                a: pl,
                                b: l,
                                value: v,
                                supplement: false,
                            });
                        } else {
                            // First line: angle to the sketch X axis via a
                            // horizontal construction reference is not
                            // created; the typed angle only places the point.
                        }
                    }
                }
            }
            Tool::CircleCenter => {
                if let (Some(&c), Some(d)) = (new.first(), vals[0]) {
                    extra.push(C::Diameter {
                        circle: c,
                        value: d,
                    });
                }
            }
            Tool::RectTwoPoint | Tool::RectCenter => {
                let horiz = |sk: &crate::sketch::Sketch, e: EntityId| {
                    sk.line_geometry(e)
                        .map(|(a, b)| (b - a).x.abs() > (b - a).y.abs())
                };
                let h = new.iter().copied().find(|&e| horiz(sk, e) == Some(true));
                let v = new.iter().copied().find(|&e| horiz(sk, e) == Some(false));
                for (line, val) in [(h, vals[0]), (v, vals[1])] {
                    if let (Some(l), Some(val)) = (line, val)
                        && let Ok((a, b)) = sk.line_points(l)
                    {
                        extra.push(C::Distance { a, b, value: val });
                    }
                }
            }
            // The typed offset: a distance from a straight source curve to
            // its copy (the offset constraints carry it round the loop).
            Tool::Offset => {
                if let (Some(e), Some(val)) = (offset_of, vals[0]) {
                    let sources: Vec<EntityId> = if offset_loop {
                        sk.chain(e).0.into_iter().map(|(id, _)| id).collect()
                    } else {
                        vec![e]
                    };
                    let tol = 1e-6 * (1.0 + val.abs());
                    let pair = new.iter().find_map(|&n| {
                        let (p, _) = sk.line_points(n).ok()?;
                        let at = sk.point(p)?.position;
                        sources.iter().find_map(|&src| {
                            let (a, b) = sk.line_geometry(src)?;
                            let dir = (b - a).try_normalize(1e-12)?;
                            let d = (dir.x * (at - a).y - dir.y * (at - a).x).abs();
                            let (q0, q1) = sk.line_geometry(n)?;
                            let par = (dir.x * (q1 - q0).y - dir.y * (q1 - q0).x).abs()
                                <= 1e-9 * (q1 - q0).norm();
                            ((d - val).abs() <= tol && par).then_some((p, src))
                        })
                    });
                    if let Some((point, line)) = pair {
                        extra.push(C::PointLineDistance {
                            point,
                            line,
                            value: val,
                        });
                    }
                }
            }
            _ => {}
        }
        for c in extra {
            let _ = sk.add_constraint(c);
        }
        self.solve();
    }

    /// The pattern handle whose grip is under `pos`.
    fn pattern_handle_at(
        &self,
        hs: &[sketch_tools::PatHandle],
        sk: &crate::sketch::Sketch,
        rect: egui::Rect,
        pos: egui::Pos2,
    ) -> Option<sketch_tools::PatGrip> {
        hs.iter()
            .filter_map(|h| {
                let s = self
                    .camera
                    .project(&sk.plane.point_at(h.pos.x, h.pos.y), rect)?;
                Some((h.grip, s.distance(pos)))
            })
            .filter(|(_, d)| *d <= 11.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(g, _)| g)
    }

    /// The current value of the field a handle edits.
    fn handle_value(&self, h: &manip::Handle) -> Option<f64> {
        use crate::part::params::feature_value;
        if self.sm.draft.is_some() {
            return self.sm_handle_value(h.field);
        }
        if let Some(d) = self
            .part_planned
            .as_ref()
            .filter(|d| direct_edit::is_direct(d))
        {
            return match h.field {
                "distance" => d.num(0, "Distance"),
                "value" => d.num(0, "Value"),
                "angle" => d.num(0, "Angle").map(f64::to_radians),
                _ => None,
            };
        }
        if let Some(d) = &self.work_draft {
            return match h.field {
                "distance" => Some(d.distance),
                "angle" => Some(d.angle),
                _ => None,
            };
        }
        let f = match (&self.extrude, self.selection) {
            (Some(d), _) => match d.def.clone() {
                DraftDef::Extrude(e) => crate::part::Feature::Extrude(e),
                DraftDef::Revolve(r) => crate::part::Feature::Revolve(r),
            },
            (None, Selection::Feature(k)) => self.part().features.get(k)?.clone(),
            _ => return None,
        };
        feature_value(&f, h.field)
    }

    /// Applies a manipulator value: live to the dialog, on release to a
    /// feature (one Undo step).
    fn manip_apply(&mut self, owner: ManipOwner, field: &str, v: f64) {
        use crate::part::params::set_feature_field_value;
        // A one-sided Extrude dragged through its profile flips direction
        // and keeps a positive distance (Inventor); zero is not a distance.
        let flip_extrude = |f: &mut crate::part::Feature, v: f64| -> Option<f64> {
            if let crate::part::Feature::Extrude(e) = f
                && field == "distance"
            {
                if v.abs() < 1e-9 {
                    return None;
                }
                if v < 0.0 {
                    e.direction = match e.direction {
                        crate::part::ExtentDirection::Default => {
                            crate::part::ExtentDirection::Flipped
                        }
                        crate::part::ExtentDirection::Flipped => {
                            crate::part::ExtentDirection::Default
                        }
                        other => other,
                    };
                    return Some(-v);
                }
            }
            Some(v)
        };
        match owner {
            ManipOwner::Draft => {
                if let Some(d) = self.extrude.as_mut() {
                    let mut f = match d.def.clone() {
                        DraftDef::Extrude(e) => crate::part::Feature::Extrude(e),
                        DraftDef::Revolve(r) => crate::part::Feature::Revolve(r),
                    };
                    let Some(v) = flip_extrude(&mut f, v) else {
                        return;
                    };
                    set_feature_field_value(&mut f, field, v);
                    d.def = match f {
                        crate::part::Feature::Extrude(e) => DraftDef::Extrude(e),
                        crate::part::Feature::Revolve(r) => DraftDef::Revolve(r),
                        _ => return,
                    };
                }
            }
            ManipOwner::Feature(k) => {
                if let Some(mut f) = self.part().features.get(k).cloned() {
                    let Some(v) = flip_extrude(&mut f, v) else {
                        return;
                    };
                    set_feature_field_value(&mut f, field, v);
                    self.edit_feature(k, f);
                }
            }
            ManipOwner::Work => {
                if let Some(d) = self.work_draft.as_mut() {
                    match field {
                        "distance" => d.distance = v,
                        "angle" => d.angle = v,
                        _ => {}
                    }
                }
            }
            ManipOwner::Hole => {}
            ManipOwner::Direct => self.direct_manip(field, v),
            ManipOwner::SheetMetal => self.sm_manip(field, v),
            ManipOwner::Blend => {
                if let Some(d) = self.blend_draft.as_mut()
                    && v > 0.0
                {
                    let mut f = crate::part::Feature::Blend(d.def.clone());
                    set_feature_field_value(&mut f, field, v);
                    if let crate::part::Feature::Blend(mut b) = f {
                        // A dragged value replaces a typed equation.
                        if let Some(p) = b.params.0.get_mut(field) {
                            p.expr = None;
                        }
                        d.def = b;
                    }
                }
            }
            ManipOwner::Shell => {
                if let Some(d) = self.shell_draft.as_mut()
                    && v > 0.0
                {
                    let mut f = crate::part::Feature::Shell(d.def.clone());
                    set_feature_field_value(&mut f, field, v);
                    if let crate::part::Feature::Shell(s) = f {
                        d.def = s;
                    }
                }
            }
        }
    }

    /// **Offset Element**: an extra offset of one rectangular-pattern
    /// element (SolidWorks' "Instances to Vary").
    fn offset_window(&mut self, ctx: &egui::Context) {
        let Some((i, pid, k, mut v)) = self.offset_edit else {
            return;
        };
        let mut open = true;
        let mut apply = None;
        self.layout
            .place(
                "offset",
                ctx.content_rect(),
                false,
                egui::Window::new("Offset Element")
                    .open(&mut open)
                    .collapsible(false)
                    .resizable(false),
            )
            .show(ctx, |ui| {
                ui.label(format!("Element {} of the pattern", k + 2));
                egui::Grid::new("offset_el").num_columns(2).show(ui, |ui| {
                    ui.label("Along direction 1");
                    ui.add(valuefield::ExprValue::new(&mut v[0]).suffix(" mm"));
                    ui.end_row();
                    ui.label("Along direction 2 / across");
                    ui.add(valuefield::ExprValue::new(&mut v[1]).suffix(" mm"));
                    ui.end_row();
                });
                ui.label(
                    RichText::new("Without direction 2, the second value is across direction 1.")
                        .small()
                        .weak(),
                );
                ui.horizontal(|ui| {
                    if ui.add(theme::ok_button("OK")).clicked() {
                        apply = Some(v);
                    }
                    if ui.button("Reset").clicked() {
                        apply = Some([0.0, 0.0]);
                    }
                    if ui.button("Cancel").clicked() {
                        self.offset_edit = None;
                    }
                });
            });
        if let Some(e) = self.offset_edit.as_mut() {
            e.3 = v;
        }
        if !open {
            self.offset_edit = None;
        }
        if let Some(v) = apply {
            self.offset_edit = None;
            self.checkpoint("Offset Element");
            let r = self.part_mut().sketches[i]
                .sketch
                .set_pattern_offset(pid, k, v);
            match r {
                Ok(()) => self.solve(),
                Err(e) => {
                    self.history.cancel();
                    self.file_status = Some(Err(format!("Offset Element: {e}")));
                }
            }
        }
    }

    /// Slice Graphics: the cut plane (normal towards the viewer, offset),
    /// when on while a sketch is edited.
    fn slice_plane(&self) -> Option<(crate::kernel::Vector3, f64)> {
        let i = self.editing.filter(|_| self.slice)?;
        let plane = &self.part().sketches.get(i)?.sketch.plane;
        let mut n = plane.normal.into_inner();
        // Cut the side the viewer is on (along the view direction in ortho).
        let towards_eye = self.camera.eye() - self.camera.target;
        if n.dot(&towards_eye) < 0.0 {
            n = -n;
        }
        // A hair in front of the plane, so faces lying in it stay.
        let w = n.dot(&plane.origin.coords) + 1e-5 * self.camera.distance.max(1.0);
        Some((n, w))
    }

    /// Text typed into a field of the open Extrude / Revolve dialog.
    fn draft_field(&mut self, field: &str, text: &str) {
        let Some(d) = self.extrude.clone() else {
            return;
        };
        let cmd = d.def.command();
        let mut f = match d.def {
            DraftDef::Extrude(e) => crate::part::Feature::Extrude(e),
            DraftDef::Revolve(r) => crate::part::Feature::Revolve(r),
        };
        match self.part().apply_draft_field(&mut f, field, text) {
            Ok(()) => {
                if let Some(d) = self.extrude.as_mut() {
                    d.def = match f {
                        crate::part::Feature::Extrude(e) => DraftDef::Extrude(e),
                        crate::part::Feature::Revolve(r) => DraftDef::Revolve(r),
                        _ => return,
                    };
                }
                self.file_status = None;
            }
            Err(e) => self.file_status = Some(Err(format!("{cmd}: {e}"))),
        }
    }

    /// Replaces feature `k` (Extrude or Revolve) and rebuilds the part.
    fn edit_feature(&mut self, k: usize, def: crate::part::Feature) {
        // Rebuilt on a copy, on a worker when the option is on (spec 0.19 §3.3).
        self.part_job(
            "Edit Feature",
            Some("Edit Feature"),
            move |part| {
                if let Some(f) = part.features.get_mut(k) {
                    *f = def;
                }
                part.regenerate()
                    .map(|_| String::new())
                    .map_err(|e| e.to_string())
            },
            |app, r| {
                if let Err(e) = r {
                    app.file_status = Some(Err(e));
                }
                app.scene_dirty = true;
            },
        );
    }

    /// Replaces extrusion `k`'s options and rebuilds the part.
    fn edit_extrude(&mut self, k: usize, def: crate::part::ExtrudeFeature) {
        self.edit_feature(k, crate::part::Feature::Extrude(def));
    }

    fn delete_sketch(&mut self, i: usize) {
        self.checkpoint("Delete Sketch");
        let _ = self.part_mut().delete_sketch(i);
        self.editing = match self.editing {
            Some(e) if e == i => None,
            Some(e) if e > i => Some(e - 1),
            other => other,
        };
        self.selection = Selection::Body;
        self.solve();
    }

    /// Creates a demo sketch on the top face of the box and edits it.
    fn load_demo(&mut self, demo: Demo) {
        self.checkpoint(&format!("Demo {}", demo.short_label()));
        let opts = SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..self.sketch_opts.clone()
        };
        match self.part_mut().create_sketch(
            SketchPlacement {
                plane: PlaneRef::Origin(OriginPlane::XY),
                ..Default::default()
            },
            &opts,
        ) {
            Ok(i) => {
                let ps = &mut self.part_mut().sketches[i];
                ps.sketch = demo.build(ps.sketch.plane.clone());
                ps.name = format!("{} ({})", ps.name, demo.short_label());
                self.edit_sketch(i);
            }
            Err(e) => self.file_status = Some(Err(e.to_string())),
        }
    }

    /// The closed regions of `sketch`, cached until the sketch changes.
    fn sketch_regions(&self, sketch: &crate::sketch::Sketch) -> Vec<crate::sketch::Region> {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        serde_json::to_string(sketch)
            .unwrap_or_default()
            .hash(&mut h);
        let key = h.finish();
        let mut cache = self.regions_cache.borrow_mut();
        if let Some(k) = cache.iter().position(|(k, _)| *k == key) {
            let hit = cache.remove(k);
            let r = hit.1.clone();
            cache.push(hit);
            return r;
        }
        let r = sketch.regions();
        if cache.len() >= 8 {
            cache.remove(0);
        }
        cache.push((key, r.clone()));
        r
    }

    /// Re-solves the sketch in edit mode and stores its report.
    fn solve(&mut self) {
        // Parameters first: new dimensions get names, equations their values.
        let editing = self.editing;
        let part = self.part_mut();
        part.sync_parameters();
        self.report = match editing {
            Some(i) => part.solve_sketch(i).map(|r| r.map_err(|e| e.to_string())),
            None => {
                part.evaluate_parameters();
                None
            }
        };
        // Per-geometry freedom: colours fully constrained curves and feeds
        // the Show All Degrees of Freedom glyphs.
        self.dof = self
            .editing
            .map(|i| self.part().sketches[i].sketch.dof_analysis());
    }

    /// Moves a point of the edited sketch to `target` and re-solves, like
    /// dragging in Inventor: first keep the point exactly under the cursor
    /// (temporarily fixed) and let the rest follow; if that is impossible let
    /// the solver pull it to the nearest valid spot; if even that fails,
    /// undo the move.
    fn drag_point(&mut self, id: PointId, target: Point2) {
        let Some(i) = self.editing else { return };
        let Some(pos) = self.part().sketches[i].sketch.point(id).map(|p| p.position) else {
            return;
        };
        self.drag_points(&[id], target - pos);
    }

    /// Moves points by `delta` and re-solves with them held where moved, so
    /// the rest of the sketch follows (Inventor dragging). In Relax mode the
    /// dimensions give way: they are released for the solve and re-measured
    /// afterwards, instead of pulling the geometry back.
    fn drag_points(&mut self, ids: &[PointId], delta: Vector2) {
        let Some(i) = self.editing else { return };
        let relax = self.relax;
        self.checkpoint("Drag");
        let sketch = &mut self.part_mut().sketches[i].sketch;
        let movable: Vec<PointId> = ids
            .iter()
            .copied()
            .filter(|&p| sketch.point(p).is_some_and(|q| !q.fixed))
            .collect();
        if movable.is_empty() {
            return;
        }
        let before = sketch.clone();
        let relaxed = if relax {
            sketch.relax_dimensions()
        } else {
            Vec::new()
        };
        for &p in &movable {
            if let Some(q) = sketch.point(p).map(|q| q.position) {
                let _ = sketch.move_point(p, q + delta);
            }
            let _ = sketch.set_fixed(p, true);
        }
        let held = sketch.solve();
        for &p in &movable {
            let _ = sketch.set_fixed(p, false);
        }
        let ok = |r: &Result<SolveReport, _>| matches!(r, Ok(r) if r.status == SolveStatus::Solved);
        let fine = ok(&held) || ok(&sketch.solve());
        // Inventor: dimensions the drag had to change become driven.
        sketch.settle_relaxed_dimensions(&relaxed);
        if !fine {
            *sketch = before;
        }
        self.solve();
    }

    /// Inventor: a point dropped onto another point becomes Coincident with
    /// it; dropped onto a curve, it is constrained onto that curve. Part of
    /// the same Undo step as the drag; if the sketch cannot be solved with
    /// the new constraint, nothing is added.
    fn attach_dropped_point(&mut self, id: PointId, cursor: egui::Pos2, rect: egui::Rect) {
        let Some(i) = self.editing else { return };
        let sk = &self.part().sketches[i].sketch;
        // The point's own curves (and their other points) are no targets:
        // attaching to them would collapse the curve.
        let own: Vec<EntityId> = sk
            .entities()
            .filter(|(_, e)| e.points().contains(&id))
            .map(|(e, _)| e)
            .collect();
        let own_points = sk.points_of(&own);
        let c = if let Some(q) = overlay::pick_other_point(
            &self.camera,
            rect,
            sk,
            cursor,
            overlay::POINT_SNAP_PX,
            |q| q == id || own_points.contains(&q),
        ) {
            Constraint::Coincident { a: id, b: q }
        } else if let Some((e, _)) = overlay::pick_other_entity(
            &self.camera,
            rect,
            sk,
            cursor,
            overlay::CURVE_SNAP_PX,
            |e| own.contains(&e),
        ) {
            let Some(c) = sk.on_curve(id, e) else { return };
            c
        } else {
            return;
        };
        if sk.constraints().any(|(_, k)| *k == c) {
            return;
        }
        self.checkpoint("Drag");
        let sketch = &mut self.part_mut().sketches[i].sketch;
        let before = sketch.clone();
        let solved = sketch.add_constraint(c).is_ok()
            && matches!(sketch.solve(), Ok(r) if r.status == SolveStatus::Solved);
        if !solved {
            *sketch = before;
        }
        self.solve();
    }

    // ---- files -------------------------------------------------------------

    fn save_project(&mut self, as_folder: bool) {
        let path = std::path::PathBuf::from(self.file_path.trim());
        self.project.thumbnail = self.thumbnail_png();
        self.project.preview = self.project.thumbnail.as_ref().map(|_| self.part_id);
        let result = if as_folder {
            self.project.save_folder(&path, &SaveOptions::default())
        } else {
            self.project.save(&path)
        };
        let mut ok = result.is_ok();
        self.file_status = Some(
            result
                .map(|()| format!("Saved {}", path.display()))
                .map_err(|e| format!("Save: {e}")),
        );
        // The linked files changed from here go into their own files.
        if ok && !self.project.linked_edits.is_empty() {
            match self.save_linked_edits() {
                Ok(files) => {
                    self.file_status = Some(Ok(format!(
                        "Saved {} and the linked file(s) changed from it: {}",
                        path.display(),
                        files.join(", ")
                    )));
                }
                Err(e) => {
                    ok = false;
                    self.file_status = Some(Err(format!("Save: {e}")));
                }
            }
        }
        if ok {
            self.saved_ok();
        } else {
            self.after_save = None;
            self.close_ok = false;
        }
    }

    /// Save As to `path`: a single-document type (`.ccpart`, `.ccasm`,
    /// `.ccdrw`) moves the file's other documents to files of their own next
    /// to it first (`storage::save_as_kind`, spec 0.6a H2); a package saves
    /// everything.
    pub(super) fn save_as_to(&mut self, path: &std::path::Path) {
        use crate::document::FileType;
        if self.open_in_other_tab(path) {
            self.file_status = Some(Err(format!(
                "Save As: {} is open in another tab: close it there first",
                path.display()
            )));
            self.after_save = None;
            self.close_ok = false;
            return;
        }
        let single = FileType::from_path(path).is_some_and(|t| t.kind().is_some());
        if !single || self.project.documents().len() <= 1 {
            if let Some(t) = FileType::from_path(path).filter(|_| single)
                && self.project.document(self.part_id).map(|d| d.data.kind()) != t.kind()
            {
                self.file_status = Some(Err(format!(
                    "Save As: a {} file holds another kind of document",
                    t.filter()
                )));
                self.after_save = None;
                self.close_ok = false;
                return;
            }
            self.file_path = path.display().to_string();
            self.save_project(false);
            return;
        }
        self.project.thumbnail = self.thumbnail_png();
        self.project.preview = self.project.thumbnail.as_ref().map(|_| self.part_id);
        let before = self.project.clone();
        match crate::document::storage::save_as_kind(&mut self.project, path, self.part_id) {
            Ok(written) => {
                // The parts now come from their files (`LibCache`).
                self.file_path = path.display().to_string();
                self.history.clear();
                self.saved_ok();
                self.scene_dirty = true;
                let names: Vec<String> = written
                    .iter()
                    .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
                    .collect();
                self.file_status = Some(Ok(format!(
                    "Saved {}; {} other document(s) saved to their own files: {}",
                    path.display(),
                    names.len(),
                    names.join(", ")
                )));
            }
            Err(e) => {
                self.project = before;
                self.file_status = Some(Err(format!("Save As: {e}")));
                self.after_save = None;
                self.close_ok = false;
            }
        }
    }

    fn open_project(&mut self) {
        let path = std::path::PathBuf::from(self.file_path.trim());
        self.file_status = Some(match Project::load(&path) {
            Ok(mut project) => {
                project.rebuild_unmeshed_parts();
                // A top-level assembly (placed in no other) opens first,
                // else the first part.
                let used: Vec<DocumentId> = project
                    .documents()
                    .iter()
                    .flat_map(|d| d.data.references())
                    .map(|r| r.document)
                    .collect();
                let part = project
                    .documents()
                    .iter()
                    .find(|d| matches!(d.data, DocumentData::Assembly(_)) && !used.contains(&d.id))
                    .or_else(|| {
                        project
                            .documents()
                            .iter()
                            .find(|d| matches!(d.data, DocumentData::Part(_)))
                    })
                    .map(|d| d.id);
                match part {
                    Some(id) => {
                        if let Some(DocumentData::Part(p)) =
                            project.document_mut(id).map(|d| &mut d.data)
                        {
                            let _ = p.regenerate(); // resolve sketch placements
                        }
                        let mut msg = format!(
                            "Opened '{}' ({} documents)",
                            project.name,
                            project.documents().len()
                        );
                        if let Some(w) = &project.newer_file {
                            msg.push_str(&format!(". Warning: {w}"));
                        }
                        self.project = project;
                        self.part_id = id;
                        self.reset_asm_ui();
                        self.cons = Default::default();
                        self.history.clear();
                        self.editing = None;
                        self.selection = Selection::Body;
                        self.after_restore();
                        self.asm_refresh_status();
                        self.follow_patterns();
                        self.follow_frames();
                        self.bolts_follow(false);
                        self.fit_view();
                        Ok(msg)
                    }
                    None => Err("project contains no part".into()),
                }
            }
            Err(e) => Err(e.to_string()),
        });
    }

    // ---- view --------------------------------------------------------------

    /// Fits the body and the visible sketches (an empty part shows the
    /// origin at a sensible scale).
    fn fit_view(&mut self) {
        if self.is_drawing() {
            self.drw.cam = Default::default();
            return;
        }
        if self.is_assembly() {
            match self.assembly_box() {
                Some((lo, hi)) if nalgebra::distance(&lo, &hi) > 1.0 => self.camera.fit(lo, hi),
                _ => self.camera.fit(
                    Point3::new(-50.0, -50.0, -50.0),
                    Point3::new(50.0, 50.0, 50.0),
                ),
            }
            return;
        }
        let part = self.part();
        let mut bb = part.body.bounding_box();
        for (i, ps) in part.sketches.iter().enumerate() {
            if !ps.visible && self.editing != Some(i) {
                continue;
            }
            for (_, p) in ps.sketch.points() {
                let w = ps.sketch.plane.point_at(p.position.x, p.position.y);
                bb = Some(match bb {
                    Some((lo, hi)) => (lo.inf(&w), hi.sup(&w)),
                    None => (w, w),
                });
            }
        }
        match bb {
            Some((lo, hi)) if nalgebra::distance(&lo, &hi) > 1.0 => self.camera.fit(lo, hi),
            _ => self.camera.fit(
                Point3::new(-50.0, -50.0, -50.0),
                Point3::new(50.0, 50.0, 50.0),
            ),
        }
    }

    /// Snaps the camera to a standard view (ViewCube, View tab, F6).
    fn set_view(&mut self, view: StandardView) {
        let before = self.camera.clone();
        let (yaw, pitch) = match (view, self.home_view) {
            (StandardView::Home, Some(h)) => h,
            _ => view.angles(),
        };
        self.camera.yaw = yaw.to_radians();
        self.camera.pitch = pitch.to_radians();
        self.camera.roll = 0.0;
        if view == StandardView::Home {
            self.fit_view();
        }
        self.view_cube.animate(before, &mut self.camera);
    }

    /// Right-click on the ViewCube (Inventor's ViewCube menu).
    fn cube_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button("Home").clicked() {
            self.set_view(StandardView::Home);
            ui.close();
        }
        for p in [
            camera::Projection::Orthographic,
            camera::Projection::Perspective,
            camera::Projection::PerspectiveOrthoFaces,
        ] {
            if ui.radio(self.camera.projection == p, p.label()).clicked() {
                self.apply(Action::Projection(p));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Set Current View as Home").clicked() {
            self.home_view = Some((self.camera.yaw.to_degrees(), self.camera.pitch.to_degrees()));
            ui.close();
        }
        if self.home_view.is_some() && ui.button("Reset Home").clicked() {
            self.home_view = None;
            ui.close();
        }
        if ui.button("Fit (F6 zooms Home)").clicked() {
            self.fit_view();
            ui.close();
        }
    }

    /// A click on the ViewCube: Home, a face/edge/corner, an arrow to the
    /// neighbouring face or a 90° roll.
    fn cube_clicked(&mut self, hit: viewcube::CubeHit) {
        use viewcube::CubeHit;
        let before = self.camera.clone();
        match hit {
            CubeHit::Home => self.set_view(StandardView::Home),
            CubeHit::Dir(d) => self.camera.look_from(viewcube::direction(d)),
            CubeHit::Compass(Some(d)) => {
                let dir = viewcube::compass_direction(&self.camera, d);
                self.camera.look_from(dir);
            }
            CubeHit::Compass(None) => {}
            CubeHit::Arrow(x, y) => {
                if let Some(d) = viewcube::arrow_direction(&self.camera, x, y) {
                    self.camera.look_from(d);
                }
            }
            CubeHit::Roll(sign) => {
                self.camera.roll += sign as f64 * std::f64::consts::FRAC_PI_2;
            }
        }
        // Smooth transition (Home already animated itself).
        self.view_cube.animate(before, &mut self.camera);
    }

    /// Half-size of the origin-plane squares shown while picking.
    fn origin_plane_half(&self) -> Real {
        let [x, y, z] = self.box_size();
        x.max(y).max(z) * 0.6
    }

    /// Colour encoding the solver state of the edited sketch (Inventor's
    /// meaning of colours).
    /// The active sketch's state in the view: a colour of the In-canvas scheme.
    /// `sketch_color` is the same state as text on the frame.
    fn sketch_view_color(&self) -> Color32 {
        let c = theme::canvas();
        match &self.report {
            Some(Ok(r)) if r.status == SolveStatus::Failed => c.sketch_failed,
            Some(Ok(r)) if r.redundant > 0 => c.sketch_redundant,
            Some(Ok(r)) if r.dof == 0 => c.sketch_full,
            Some(Ok(_)) => c.sketch_open,
            Some(Err(_)) => c.sketch_failed,
            None => Color32::from_gray(120),
        }
    }

    fn sketch_color(&self) -> Color32 {
        match &self.report {
            Some(Ok(r)) if r.status == SolveStatus::Failed => theme::tokens().error,
            Some(Ok(r)) if r.redundant > 0 => theme::tokens().warning,
            Some(Ok(r)) if r.dof == 0 => theme::tokens().ok,
            Some(Ok(_)) => theme::tokens().link,
            Some(Err(_)) => theme::tokens().error,
            None => theme::tokens().text_weak,
        }
    }

    fn apply(&mut self, action: Action) {
        // While the part builds in the background only the view changes (spec 0.19 §3.3).
        if self.building() && !background::allowed_while_building(action) {
            let name = commands::by_action(action).map_or("This command", |c| c.name);
            self.refuse_while_building(name);
            return;
        }
        // A drawing's view sketch takes the Sketch tab's commands.
        if self.is_drawing() && self.drw.sketch.is_some() && self.view_sketch_action(action) {
            return;
        }
        // In a drawing only its own and the application's commands run.
        if self.is_drawing()
            && let Some(c) = commands::by_action(action)
            && !c.valid_in(commands::Env::Drawing)
        {
            self.file_status = Some(Err(format!("{}: not available in a drawing", c.name)));
            return;
        }
        // In an assembly only its own and the application's commands run.
        if self.is_assembly()
            && let Some(c) = commands::by_action(action)
            && !c.valid_in(commands::Env::Assembly)
        {
            self.file_status = Some(Err(format!("{}: not available in an assembly", c.name)));
            return;
        }
        // The recent-command list (alias input, command search).
        commands::remember(&mut self.recent_commands, action);
        // Remember commands for Repeat (Inventor: Enter / right-click).
        if commands::repeats(action) {
            self.last_command = Some(action);
        }
        match action {
            Action::Drawing(c) => self.drw_apply(c),
            Action::AsmFeatures => self.asm_features_edit(),
            Action::AsmStartSketch => self.asm_start_sketch(),
            Action::AsmWork(k) => self.asm_work(k),
            Action::AsmPlace | Action::AsmJoint | Action::AsmConstrain
                if self.reps_refuse_structure() => {}
            Action::AsmPlace
            | Action::AsmFreeMove
            | Action::AsmFreeRotate
            | Action::AsmGround
            | Action::AsmAssemble
            | Action::AsmShowRel
            | Action::AsmShowSick
            | Action::AsmHideRel
            | Action::AsmShowCons
            | Action::AsmShowJoints
            | Action::AsmDof
            | Action::AsmUpdate
            | Action::AsmJoint
            | Action::AsmBom
            | Action::AsmRecognize
            | Action::AsmConstrain => self.asm_apply(action),
            Action::SmConvert
            | Action::SmDefaults
            | Action::SmFace
            | Action::SmFlange
            | Action::SmFlatPattern
            | Action::SmHem
            | Action::SmFold
            | Action::SmContour
            | Action::SmCut
            | Action::SmUnfold
            | Action::SmRefold
            | Action::SmExportFlat
            | Action::SmCornerSeam
            | Action::SmPlanned(_) => self.sm_apply(action),
            Action::PartPlanned(k) => self.start_part_planned(k),
            Action::AsmPlanned(k)
                if !k.reps_allow_in_position() && self.reps_refuse_structure() => {}
            Action::AsmPlanned(k) => self.start_asm_planned(k),
            Action::Fa(k) => self.fa_command(k),
            Action::Thicken => self.start_thicken(),
            Action::DeleteFace => self.start_delete_face(),
            Action::MoveBodies => self.start_move_bodies(),
            Action::VisualStyle(v) => {
                self.visual_style = v;
                self.file_status = Some(Ok(format!("Visual Style: {}", v.label())));
            }
            Action::SectionView(k) => self.section_command(k),
            Action::StartSketch => {
                self.finish_sketch();
                self.mode = Mode::PickPlane(PickPurpose::NewSketch);
            }
            Action::FinishSketch => {
                self.project_geometry = false;
                self.relink = None;
                self.finish_sketch()
            }
            Action::ProjectGeometry => {
                self.project_geometry = !self.project_geometry;
                self.relink = None;
            }
            Action::ProjectCutEdges => self.project_cut_edges(),
            Action::ProjectFlatPattern => self.project_flat_pattern(),
            Action::CenterPoint
                if self.editing.is_some() && !self.tools.selected_points.is_empty() =>
            {
                let points = self.tools.selected_points.clone();
                self.convert_center_points(&points);
            }
            Action::CenterPoint => {
                self.tools.center_point = !self.tools.center_point;
                if self.tools.center_point {
                    self.tools.set_tool(Tool::Point);
                }
            }
            Action::EditCoordinateSystem => {
                if let Some(i) = self.editing {
                    self.selection = Selection::Sketch(i);
                }
            }
            Action::LookAt => {
                if let Some(i) = self.editing.or(match self.selection {
                    Selection::Sketch(i) => Some(i),
                    _ => None,
                }) {
                    self.look_at_sketch(i);
                }
            }
            Action::Undo => self.undo(),
            Action::Redo => self.redo(),
            Action::Demo(d) => self.load_demo(d),
            Action::ShowConstraints(on) => self.show_labels = on,
            Action::SelectBody => self.selection = Selection::Body,
            Action::View(v) => self.set_view(v),
            Action::Options => self.show_options = true,
            Action::Docs(c) => self.docs_apply(c),
            Action::Ui(c) => self.ui_command(c),
            Action::Tool(t) => {
                if self.editing.is_some() {
                    self.tools.set_tool(t);
                }
            }
            Action::Format(style) => self.format(style),
            Action::ToggleDof => self.show_dof = !self.show_dof,
            Action::ToggleRelax => self.relax = !self.relax,
            Action::Extrude => self.start_extrude(),
            Action::Revolve => self.start_revolve(),
            Action::Primitive(k) => self.start_primitive(k),
            Action::Fillet => self.start_blend(false, None),
            Action::Chamfer => self.start_blend(true, None),
            Action::Shell => self.start_shell(),
            Action::Sweep => self.start_sweep(),
            Action::Loft => self.start_loft(),
            Action::Coil => self.start_coil(),
            Action::Rib => self.start_rib(),
            Action::Draft => self.start_draft(),
            Action::Combine => self.start_combine(),
            Action::Split => self.start_split(),
            Action::RectPattern => self.start_pattern(crate::part::PatternFeature::rectangular()),
            Action::Sketch3d => self.start_sketch3d(),
            Action::Sk3Tool(i) => self.sketch3d_set_tool(i),
            Action::Sk3Move => self.sk3_start_move(),
            Action::Sk3Finish => self.finish_sketch3d(),
            Action::CircPattern => self.start_pattern(crate::part::PatternFeature::circular()),
            Action::MirrorFeature => self.start_pattern(crate::part::PatternFeature::mirror()),
            Action::Hole => self.start_hole(),
            Action::Slot => self.start_slot(),
            Action::Thread => self.start_thread(),
            Action::WorkPlane | Action::WorkAxis | Action::WorkPoint | Action::Ucs => {
                self.blend_draft = None;
                self.finish_sketch();
                self.mode = Mode::Normal;
                self.cancel_extrude();
                let kind = match action {
                    Action::WorkAxis => work::WorkKind::Axis,
                    Action::WorkPoint => work::WorkKind::Point,
                    Action::Ucs => work::WorkKind::Ucs,
                    _ => work::WorkKind::Plane,
                };
                self.work_draft = Some(work::WorkDraft::new(kind));
                self.face_sel = None;
                self.edge_sel = None;
            }
            Action::Projection(p) => {
                self.camera.projection = p;
                self.file_status = Some(Ok(format!("View: {}", p.label())));
            }
            Action::Parameters => self.show_params = true,
            Action::RebuildAll => self.rebuild_all(),
            Action::Material(c) => self.material_cmd(c),
            Action::App(c) => self.app_command(c),
        }
    }

    /// Menu and key commands without a ribbon button (the same calls as the
    /// File / Help menus and `shortcuts`).
    fn app_command(&mut self, c: commands::AppCmd) {
        use commands::AppCmd;
        // `request` re-checks the dirty state (forced), so the cached time
        // is as good as the frame's.
        let now = self.dirty_cache.0;
        match c {
            AppCmd::New => self.open_new_file(),
            AppCmd::NewAssembly => self.file_new(documents::DocCmd::NewAssembly),
            AppCmd::NewDrawing => self.file_new(documents::DocCmd::NewDrawing),
            AppCmd::DocumentSettings => doc_settings::open(),
            AppCmd::Open => self.request(files::Pending::Open, now),
            AppCmd::Save => self.save(),
            AppCmd::SaveAs => self.open_dialog(files::DialogPurpose::SaveAs),
            AppCmd::SaveAsFolder => self.open_dialog(files::DialogPurpose::SaveFolder),
            AppCmd::SaveTemplate => self.start_save_template(),
            AppCmd::Projects => self.open_projects_editor(),
            AppCmd::PackAndGo => self.open_pack_and_go(),
            AppCmd::Export(f) => self.open_dialog(files::DialogPurpose::Export(f)),
            AppCmd::ExportFace => self.export_face_start(),
            AppCmd::InsertDxf => self.insert_dxf_start(),
            AppCmd::SketchDoctor => self.sketch_doctor_start(),
            AppCmd::DesignDoctor => self.design_doctor_start(),
            AppCmd::Help => self.open_help(),
            AppCmd::SaveDiagnostics => self.open_dialog(files::DialogPurpose::Diagnostics),
            AppCmd::OpenLogsFolder => self.open_logs_folder(),
            AppCmd::AiConnector => self.ai.window = !self.ai.window,
            AppCmd::Handbook => self.handbook.open = !self.handbook.open,
            AppCmd::SliceGraphics => {
                if self.editing.is_some() {
                    self.slice = !self.slice;
                }
            }
            AppCmd::SelectAll => match self.editing {
                Some(i) => {
                    self.tools.selected = self.part().sketches[i]
                        .sketch
                        .entities()
                        .map(|(id, _)| id)
                        .collect();
                }
                None if self.extrude.is_none() => self.select_all(),
                None => {}
            },
            AppCmd::Delete => {
                if self.editing.is_some() {
                    self.delete_selection();
                }
            }
            AppCmd::ZoomAll => self.fit_view(),
            AppCmd::Return => self.return_to_assembly(),
            AppCmd::ReturnTop => self.return_to_top(),
            AppCmd::ContactSolver => self.toggle_contact_solver(),
            AppCmd::Motion(t) => self.open_motion(t),
            AppCmd::NewRep(k) => self.new_representation(k),
            AppCmd::StateTable => self.open_variants(),
            AppCmd::NewVariant => self.new_variant_cmd(),
            AppCmd::VerifyPositions => self.verify_positions(),
            AppCmd::FindInBrowser => {
                self.asm.find_in_browser = self.asm.sel.first().copied();
                self.files.tab = file_explorer::BrowserTab::Model;
            }
            AppCmd::BrowserSearch => {
                if self.is_assembly() {
                    self.asm.search_focus = true;
                } else {
                    self.part_search_focus = true;
                }
            }
            AppCmd::Promote => self.promote_selected(),
            AppCmd::Demote => self.demote_selected(),
            AppCmd::ZoomSelected => self.zoom_selected(),
            AppCmd::RotateAtAngle => {
                if !self.is_drawing() {
                    self.rotate_view = Some(self.rotate_view.unwrap_or_default());
                }
            }
            AppCmd::PreviousView => self.view_step(true),
            AppCmd::NextView => self.view_step(false),
            AppCmd::ZoomWindow => self.zoom_window = Some(None),
            AppCmd::Measure => self.toggle_measure(),
            AppCmd::RecognizeFeatures => self.recognize_start(),
            AppCmd::FindErrors => self.repair_start(true),
            AppCmd::Customize => self.customize.open = true,
        }
    }

    /// Runs a sketch-tool operation on the edited sketch, recording Undo
    /// when it changed the model and reporting errors in the status bar.
    fn tool_op(&mut self, f: impl FnOnce(&mut SketchTools, &mut PartSketch) -> ClickResult) {
        let Some(i) = self.editing else { return };
        let before = self.project.clone();
        let mut tools = std::mem::take(&mut self.tools);
        let result = f(&mut tools, &mut self.part_mut().sketches[i]);
        self.tools = tools;
        match result {
            Ok(Some(label)) => {
                self.history.break_coalescing();
                self.history.record(&label, before);
                self.file_status = None;
                self.solve();
            }
            Ok(None) => {}
            Err(msg) => self.file_status = Some(Err(msg)),
        }
    }

    /// Format panel: style of the selected entities, or construction mode.
    fn format(&mut self, style: Style) {
        let Some(i) = self.editing else { return };
        let selected = self.tools.selected.clone();
        if selected.is_empty() {
            if style == Style::Construction {
                self.tools.construction = !self.tools.construction;
            }
            return;
        }
        self.checkpoint("Format");
        let ps = &mut self.part_mut().sketches[i];
        for e in selected {
            if !ps.reference_lines.contains(&e) {
                let _ = ps.sketch.set_style(e, style);
            }
        }
    }

    /// Format → Center Point on existing points, one Undo step: all become
    /// Center Points, or normal points when all of them already are.
    fn convert_center_points(&mut self, points: &[PointId]) {
        let Some(i) = self.editing else { return };
        let centers = self.part().sketches[i].sketch.center_points();
        let style = if points.iter().all(|q| centers.contains(q)) {
            crate::sketch::PointStyle::Normal
        } else {
            crate::sketch::PointStyle::Center
        };
        self.checkpoint("Center Point");
        let sketch = &mut self.part_mut().sketches[i].sketch;
        let before = sketch.clone();
        if let Err(e) = points
            .iter()
            .try_for_each(|&q| sketch.set_point_style(q, style))
        {
            *sketch = before;
            self.history.cancel();
            self.file_status = Some(Err(format!("Center Point: {e}")));
        }
    }

    /// Opens the Edit Dimension box for a dimension (double-click on its
    /// value, or Edit from its context menu).
    fn open_dimension_edit(&mut self, c: ConstraintId) {
        let Some(i) = self.dim_sketch() else { return };
        let sk = &self.part().sketches[i].sketch;
        let Some(con) = sk.constraint(c) else { return };
        let Some(value) = con.value() else { return };
        if sk.is_driven(c) {
            self.file_status = Some(Err(
                "Driven dimensions show measured values; make it driving to edit".into(),
            ));
            return;
        }
        let is_angle = matches!(con, crate::sketch::Constraint::Angle { .. });
        // The equation as typed, or the nominal value (not the model value
        // of an evaluated size).
        let text = sk.dim_param(c).expr.unwrap_or_else(|| {
            sketch_tools::format_value(sk.dimension_nominal(c).unwrap_or(value), is_angle)
        });
        self.tools.dim_edit = Some(sketch_tools::DimEdit {
            constraint: c,
            text,
            is_angle,
            focused: false,
            fresh: false,
        });
    }

    /// Context menu for a constraint or a curve of the edited sketch.
    fn sketch_context_menu(&mut self, ui: &mut egui::Ui, ctx: SketchCtx) {
        let Some(i) = self.editing else { return };
        match ctx {
            SketchCtx::Constraint(c) => {
                let sk = &self.part().sketches[i].sketch;
                let Some(con) = sk.constraint(c).cloned() else {
                    return;
                };
                ui.label(RichText::new(con.name()).strong());
                if con.is_dimension() {
                    let driven = sk.is_driven(c);
                    if !driven && ui.button("Edit Dimension...").clicked() {
                        self.open_dimension_edit(c);
                        ui.close();
                    }
                    if ui
                        .button(if driven {
                            "Make Driving"
                        } else {
                            "Driven Dimension"
                        })
                        .clicked()
                    {
                        self.checkpoint("Driven Dimension");
                        let ps = &mut self.part_mut().sketches[i];
                        if ps.sketch.set_driven(c, !driven).is_ok()
                            && !ps
                                .sketch
                                .solve()
                                .is_ok_and(|r| r.status == SolveStatus::Solved)
                        {
                            let _ = ps.sketch.set_driven(c, driven);
                            self.file_status = Some(Err(
                                "Making it driving would over-constrain the sketch".into(),
                            ));
                        }
                        self.solve();
                        ui.close();
                    }
                    let flippable = matches!(
                        con,
                        crate::sketch::Constraint::HorizontalDistance { .. }
                            | crate::sketch::Constraint::VerticalDistance { .. }
                            | crate::sketch::Constraint::PointLineDistance { .. }
                            | crate::sketch::Constraint::Angle { .. }
                    );
                    if flippable
                        && !driven
                        && ui
                            .button("Flip Direction")
                            .on_hover_text("Move the geometry to the other side")
                            .clicked()
                    {
                        self.checkpoint("Flip Direction");
                        if let Err(e) = self.part_mut().sketches[i].sketch.flip_dimension(c) {
                            self.history.cancel();
                            self.file_status = Some(Err(format!("Flip Direction: {e}")));
                        }
                        self.solve();
                        ui.close();
                    }
                    if sk_has_label(self, i, c) && ui.button("Reset Position").clicked() {
                        self.checkpoint("Move Dimension");
                        self.part_mut().sketches[i]
                            .sketch
                            .set_dimension_label(c, None);
                        ui.close();
                    }
                }
                if ui.button("Delete Constraint").clicked() {
                    self.checkpoint("Delete Constraint");
                    let _ = self.part_mut().sketches[i].sketch.remove_constraint(c);
                    self.tools.selected_constraints.retain(|&x| x != c);
                    self.solve();
                    ui.close();
                }
            }
            SketchCtx::Point(p) => {
                let ps = &self.part().sketches[i];
                let target = ps
                    .link_target_of_point(p)
                    .unwrap_or(crate::part::RefTarget::Point(p));
                self.reference_menu(ui, i, target);
            }
            SketchCtx::OwnPoint(p) => {
                // Format → Center Point on an existing point (Inventor converts
                // selected points with the Center Point button).
                // A point of the selection stands for all of it (rule 17).
                let points = if self.tools.selected_points.contains(&p) {
                    self.tools.selected_points.clone()
                } else {
                    vec![p]
                };
                let centers = self.part().sketches[i].sketch.center_points();
                let many = if points.len() > 1 {
                    format!(" ({})", points.len())
                } else {
                    String::new()
                };
                let label = if points.iter().all(|q| centers.contains(q)) {
                    format!("Convert to Normal Point{many}")
                } else {
                    format!("Convert to Center Point{many}")
                };
                if ui
                    .button(label)
                    .on_hover_text("Center Points are hole centres (a cross)")
                    .clicked()
                {
                    self.convert_center_points(&points);
                    ui.close();
                }
            }
            SketchCtx::Entity(e)
                if self.part().sketches[i]
                    .link_of(crate::part::RefTarget::Curve(e))
                    .is_some() =>
            {
                self.reference_menu(ui, i, crate::part::RefTarget::Curve(e));
            }
            SketchCtx::Entity(e) => {
                let ps = &self.part().sketches[i];
                let reference = ps.reference_lines.contains(&e);
                let Some(ent) = ps.sketch.entity(e) else {
                    return;
                };
                ui.label(
                    RichText::new(match ent {
                        crate::sketch::Entity::Line { .. } => "Line",
                        crate::sketch::Entity::Circle { .. } => "Circle",
                        crate::sketch::Entity::Arc { .. } => "Arc",
                        crate::sketch::Entity::Spline { .. } => "Spline",
                    })
                    .strong(),
                );
                let points = ent.points();
                if matches!(ent, crate::sketch::Entity::Spline { .. }) {
                    let interp = ps.sketch.is_interp_spline(e);
                    ui.label(
                        RichText::new(if interp {
                            "Interpolation"
                        } else {
                            "Control vertex"
                        })
                        .weak(),
                    );
                    let at = self.context_point;
                    // The fit point under the right-click, if any.
                    let near_point = at.and_then(|q| {
                        points
                            .iter()
                            .copied()
                            .filter_map(|p| {
                                ps.sketch.point(p).map(|x| (p, (x.position - q).norm()))
                            })
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .filter(|(_, d)| *d < 1.5)
                            .map(|(p, _)| p)
                    });
                    let shown = self.combs.contains(&e);
                    if ui
                        .checkbox(&mut shown.clone(), "Display Curvature")
                        .clicked()
                    {
                        if shown {
                            self.combs.remove(&e);
                        } else {
                            self.combs.insert(e);
                        }
                        ui.close();
                    }
                    if interp {
                        if let Some(q) = at
                            && ui.button("Insert Point").clicked()
                        {
                            self.checkpoint("Insert Point");
                            let _ = self.part_mut().sketches[i].sketch.insert_spline_point(e, q);
                            self.solve();
                            ui.close();
                        }
                        if let Some(p) = near_point
                            && ui.button("Delete Point").clicked()
                        {
                            self.checkpoint("Delete Point");
                            match self.part_mut().sketches[i].sketch.remove_spline_point(e, p) {
                                Ok(()) => self.solve(),
                                Err(err) => {
                                    self.history.cancel();
                                    self.file_status = Some(Err(format!("Delete Point: {err}")));
                                }
                            }
                            ui.close();
                        }
                        // Handle of the fit point under the right-click.
                        let sk = &self.part().sketches[i].sketch;
                        let fit = sk.spline_fit(e).cloned().unwrap_or_default();
                        let n = points.len();
                        if let Some(k) =
                            near_point.and_then(|p| points.iter().position(|&q| q == p))
                        {
                            if fit.handle(k, n).is_some() {
                                if ui.button("Deactivate Handle").clicked() {
                                    self.checkpoint("Deactivate Handle");
                                    let _ = self.part_mut().sketches[i]
                                        .sketch
                                        .set_spline_handle_at(e, k, None);
                                    self.solve();
                                    ui.close();
                                }
                            } else if ui.button("Activate Handle").clicked() {
                                self.checkpoint("Activate Handle");
                                let _ = self.part_mut().sketches[i]
                                    .sketch
                                    .activate_spline_handle(e, k);
                                self.solve();
                                ui.close();
                            }
                        }
                        if ui
                            .add_enabled(fit.has_handles(), egui::Button::new("Reset All Handles"))
                            .clicked()
                        {
                            self.checkpoint("Reset Handles");
                            let _ = self.part_mut().sketches[i].sketch.reset_spline_handles(e);
                            self.solve();
                            ui.close();
                        }
                        let mut closed = fit.closed;
                        if ui.checkbox(&mut closed, "Close Curve").clicked() {
                            self.checkpoint("Close Curve");
                            match self.part_mut().sketches[i]
                                .sketch
                                .set_spline_closed(e, closed)
                            {
                                Ok(()) => self.solve(),
                                Err(err) => {
                                    self.history.cancel();
                                    self.file_status = Some(Err(format!("Close Curve: {err}")));
                                }
                            }
                            ui.close();
                        }
                    }
                    let label = if interp {
                        "Convert to CV"
                    } else {
                        "Convert to Interpolation"
                    };
                    if ui.button(label).clicked() {
                        self.checkpoint(label);
                        match self.part_mut().sketches[i].sketch.convert_spline(e) {
                            Ok(()) => self.solve(),
                            Err(err) => {
                                self.history.cancel();
                                self.file_status = Some(Err(format!("{label}: {err}")));
                            }
                        }
                        ui.close();
                    }
                    ui.separator();
                }
                let ps = &self.part().sketches[i];
                if let Some((pid, inst)) = ps.sketch.pattern_containing(e) {
                    ui.label(RichText::new("Pattern").weak());
                    let sick = ps.sketch.pattern_health(pid);
                    if let Some(h) = &sick {
                        ui.colored_label(theme::tokens().warning, format!("Warning: {h}"));
                    }
                    let kind = ps.sketch.pattern_current_kind(pid);
                    let suppressed = inst.is_some_and(|k| {
                        ps.sketch
                            .pattern(pid)
                            .is_some_and(|p| p.suppressed.contains(&k))
                    });
                    if ui
                        .add_enabled(sick.is_none(), egui::Button::new("Edit Pattern..."))
                        .on_disabled_hover_text("Delete Pattern or Break Pattern to resolve it")
                        .clicked()
                    {
                        if let Some(kind) = kind {
                            self.tools.start_edit_pattern(pid, kind);
                            if let Some(i) = self.editing
                                && let Some(p) = self.part().sketches[i].sketch.pattern(pid)
                            {
                                self.tools.pattern_count_eq = p.count_exprs.clone();
                            }
                        }
                        ui.close();
                    }
                    if let Some(k) = inst {
                        let on = suppressed;
                        let label = if on {
                            "Unsuppress Element"
                        } else {
                            "Suppress Element"
                        };
                        if ui.button(label).clicked() {
                            self.checkpoint(label);
                            let _ = self.part_mut().sketches[i]
                                .sketch
                                .set_pattern_suppressed(pid, k, !on);
                            self.solve();
                            ui.close();
                        }
                        let rect_kind =
                            matches!(kind, Some(crate::sketch::PatternKind::Rectangular { .. }));
                        if ui
                            .add_enabled(
                                rect_kind && sick.is_none(),
                                egui::Button::new("Offset Element..."),
                            )
                            .on_hover_text(
                                "Move this element by an extra offset; the others stay on the grid",
                            )
                            .on_disabled_hover_text("Only elements of rectangular patterns")
                            .clicked()
                        {
                            let cur = self.part().sketches[i].sketch.pattern_offset(pid, k);
                            self.offset_edit = Some((i, pid, k, cur));
                            ui.close();
                        }
                    }
                    if ui.button("Delete Pattern").clicked() {
                        self.checkpoint("Delete Pattern");
                        let _ = self.part_mut().sketches[i].sketch.delete_pattern(pid);
                        self.tools.selected.clear();
                        self.solve();
                        ui.close();
                    }
                    if ui
                        .button("Break Pattern")
                        .on_hover_text("Associative off: the copies become independent geometry")
                        .clicked()
                    {
                        self.checkpoint("Break Pattern");
                        let _ = self.part_mut().sketches[i].sketch.break_pattern(pid);
                        self.solve();
                        ui.close();
                    }
                    ui.separator();
                    return;
                }
                if !reference {
                    for (label, style) in [
                        ("Construction", Style::Construction),
                        ("Centerline", Style::Centerline),
                        ("Normal", Style::Normal),
                    ] {
                        if ui.button(label).clicked() {
                            self.checkpoint("Format");
                            let _ = self.part_mut().sketches[i].sketch.set_style(e, style);
                            ui.close();
                        }
                    }
                    if ui
                        .button("Fix")
                        .on_hover_text("Fix its points where they are")
                        .clicked()
                    {
                        self.checkpoint("Fix");
                        let sk = &mut self.part_mut().sketches[i].sketch;
                        for p in &points {
                            if let Some(at) = sk.point(*p).filter(|q| !q.fixed).map(|q| q.position)
                            {
                                let _ = sk.add_constraint(crate::sketch::Constraint::Fix {
                                    point: *p,
                                    at,
                                });
                            }
                        }
                        self.solve();
                        ui.close();
                    }
                }
                if ui
                    .button("Delete Constraints")
                    .on_hover_text("Remove every constraint on this curve and its points")
                    .clicked()
                {
                    self.checkpoint("Delete Constraints");
                    let sk = &mut self.part_mut().sketches[i].sketch;
                    let doomed: Vec<ConstraintId> = sk
                        .constraints()
                        .filter(|(_, c)| {
                            c.references_entity(e) || points.iter().any(|&p| c.references_point(p))
                        })
                        .map(|(id, _)| id)
                        .collect();
                    for c in doomed {
                        let _ = sk.remove_constraint(c);
                    }
                    self.solve();
                    ui.close();
                }
                if !reference && ui.button("Delete").clicked() {
                    self.tools.selected = vec![e];
                    self.delete_selection();
                    ui.close();
                }
                if ui
                    .button(if self.show_dof {
                        "Hide Degrees of Freedom"
                    } else {
                        "Display Degrees of Freedom"
                    })
                    .clicked()
                {
                    self.show_dof = !self.show_dof;
                    ui.close();
                }
            }
        }
    }

    /// Deletes the selected sketch entities (projected reference geometry
    /// cannot be deleted, as in Inventor).
    fn delete_selection(&mut self) {
        let Some(i) = self.editing else { return };
        let selected = std::mem::take(&mut self.tools.selected);
        let constraints = std::mem::take(&mut self.tools.selected_constraints);
        let points = std::mem::take(&mut self.tools.selected_points);
        if selected.is_empty() && constraints.is_empty() && points.is_empty() {
            return;
        }
        // Inventor: copies of a pattern are not deleted one by one.
        let sk = &self.part().sketches[i].sketch;
        if selected
            .iter()
            .any(|&e| matches!(sk.pattern_containing(e), Some((_, Some(_)))))
        {
            self.tools.selected = selected;
            self.file_status = Some(Err(
                "Delete: pattern elements cannot be deleted one by one; use Suppress Element or Delete Pattern".into(),
            ));
            return;
        }
        // Deleting a pattern's original deletes the pattern.
        let doomed: Vec<_> = selected
            .iter()
            .filter_map(|&e| sk.pattern_containing(e))
            .map(|(id, _)| id)
            .collect();
        self.checkpoint("Delete");
        let ps = &mut self.part_mut().sketches[i];
        for id in doomed {
            let _ = ps.sketch.delete_pattern(id);
        }
        for c in constraints {
            let _ = ps.sketch.remove_constraint(c);
        }
        // Lone points (with their constraints); a projected one is a
        // reference and goes with its link.
        for p in points {
            if ps.is_projected(p) {
                let _ = ps.delete_reference(crate::part::RefTarget::Point(p));
            } else {
                let _ = ps.sketch.remove_point(p);
            }
        }
        for e in selected {
            if ps.link_of(crate::part::RefTarget::Curve(e)).is_some() {
                // Projected geometry from Project Geometry can be deleted
                // (with the constraints that used it).
                let _ = ps.delete_reference(crate::part::RefTarget::Curve(e));
                continue;
            }
            if !ps.reference_lines.contains(&e) {
                let points = ps.sketch.entity(e).map(|x| x.points()).unwrap_or_default();
                let _ = ps.sketch.remove_entity(e);
                // Drop points nothing else uses (Inventor deletes them too).
                for p in points {
                    let used = ps.sketch.entities().any(|(_, x)| x.points().contains(&p));
                    if !used && !ps.is_projected(p) {
                        let _ = ps.sketch.remove_point(p);
                    }
                }
            }
        }
        self.solve();
    }

    /// The cursor as a sketch pick: snapped to a point (any, including
    /// projected) or onto a curve, then with H/V inference.
    fn sketch_pick(
        &self,
        i: usize,
        pointer: egui::Pos2,
        rect: egui::Rect,
        ctrl: bool,
        alt: bool,
    ) -> Option<Pick> {
        let ps = &self.part().sketches[i];
        let plane = &ps.sketch.plane;
        let world = self.camera.ray_plane(pointer, rect, plane)?;
        let raw = plane.project(&world);
        // Alt held: a drawing tool takes the bare cursor, nothing snaps or
        // is inferred (owner 2026-11-06); picking tools still pick the
        // sketch's own geometry, but nothing of the model is projected.
        if alt && self.tools.drawing() {
            return Some(Pick {
                pos: raw,
                snap: Snap::None,
                infer: None,
                align: Align::default(),
            });
        }
        // Drawing tools snap per the inference settings; tools that pick
        // geometry always see points and curves.
        let k = self.tools.inference;
        let drawing = self.tools.drawing();
        // Tools that pick geometry use a small point radius, so a small
        // circle can still be picked by its curve, not its centre.
        let point_px = if drawing {
            overlay::POINT_SNAP_PX
        } else {
            overlay::POINT_PICK_PX
        };
        let point = (!drawing || k.coincident)
            .then(|| overlay::pick_any_point(&self.camera, rect, &ps.sketch, pointer, point_px))
            .flatten();
        let midpoint = ((drawing && k.infer && k.midpoint) || self.tools.takes_midpoints())
            .then(|| {
                overlay::pick_midpoint(
                    &self.camera,
                    rect,
                    &ps.sketch,
                    pointer,
                    overlay::POINT_SNAP_PX,
                )
            })
            .flatten();
        let curve = (!drawing || (k.infer && k.on_curve))
            .then(|| {
                overlay::pick_entity(
                    &self.camera,
                    rect,
                    &ps.sketch,
                    pointer,
                    overlay::CURVE_SNAP_PX,
                )
            })
            .flatten();
        let pick = if let Some(p) = point {
            Pick {
                pos: ps.sketch.point(p)?.position,
                snap: Snap::Point(p),
                infer: None,
                align: Align::default(),
            }
        } else if let Some((line, m)) = midpoint {
            Pick {
                pos: m,
                snap: Snap::Midpoint(line),
                infer: None,
                align: Align::default(),
            }
        } else if let Some((e, on)) = curve {
            Pick {
                pos: on,
                snap: Snap::OnEntity(e),
                infer: None,
                align: Align::default(),
            }
        } else {
            Pick {
                pos: raw,
                snap: Snap::None,
                infer: None,
                align: Align::default(),
            }
        };
        // Sketch millimetres per screen pixel at the cursor.
        let mm_per_px = self
            .camera
            .ray_plane(pointer + egui::vec2(1.0, 0.0), rect, plane)
            .map_or(0.0, |w| (plane.project(&w) - raw).norm());
        Some(self.tools.infer(&ps.sketch, pick, ctrl, mm_per_px))
    }

    /// Global function keys and shortcuts (Inventor defaults, docs/UI.md).
    fn shortcuts(&mut self, ctx: &egui::Context) {
        // ---- A0 (spec 0.15 §4.4): the panel key of this frame, see `keys`.
        keys::set_panel_key(ctx, None);
        self.tab_keys(ctx);
        // Esc while the part builds in the background cancels that job, and only that.
        if self.building() && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape)) {
            self.bg_cancel();
            return;
        }
        // Esc ends a measure into a field, and only that.
        if self.measure_pick.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Escape))
        {
            self.measure_pick = None;
            return;
        }
        // Customize waits for a key: it takes it (`customize_window`).
        if self.customize.capturing() {
            return;
        }
        // Alt+S: the command search, also from a text field or a command.
        self.search_shortcut(ctx);
        if ctx.egui_wants_keyboard_input() || self.file_window_open() {
            return; // typing into a text field
        }
        if let Some(promote) = self.tab_structure.take() {
            if promote {
                self.promote_selected();
            } else {
                self.demote_selected();
            }
            return;
        }
        // A 3D sketch: Shift+Space cycles the drawing plane, Ctrl+R turns
        // Ortho on / off (before the user's keys: these belong to the tool).
        if self.sketch3d.is_some() && ctx.memory(|m| m.focused().is_none()) {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::SHIFT, Key::Space)) {
                self.sk3_cycle_plane();
                return;
            }
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::R)) {
                self.sk3_toggle_ortho();
                return;
            }
        }
        // The user's own key combinations come before the built-in keys.
        if !self.home.shown && self.user_key_shortcuts(ctx) {
            return;
        }
        // A view sketch of a drawing takes the keys (its tools' letters).
        if self.is_drawing() && self.view_sketch_keys(ctx) {
            return;
        }
        // Alt+V: Visibility of the selected bodies (Inventor's shortcut).
        if !self.is_drawing()
            && !self.is_assembly()
            && self.editing.is_none()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::ALT, Key::V))
        {
            self.toggle_selection_visibility();
            return;
        }
        // Home has no document: only New, Open and Help (spec 0.17 §3.1).
        if self.home.shown {
            let (cmd, f1) = ctx.input(|i| (i.modifiers.command, i.key_pressed(Key::F1)));
            if f1 {
                self.open_help();
            } else if cmd && ctx.input(|i| i.key_pressed(Key::O)) {
                let now = ctx.input(|i| i.time);
                self.request(files::Pending::Open, now);
            } else if cmd && ctx.input(|i| i.key_pressed(Key::N)) {
                self.open_new_file();
            }
            return;
        }
        if self.hud_keys(ctx) {
            return;
        }
        // A letter with the alias field on opens it instead of starting.
        if keys::letter_alias(ctx.input(|i| i.modifiers)) && self.alias_start(ctx) {
            return;
        }
        // With the field off, multi-letter aliases gather in the status bar.
        if self.alias_buffer_keys(ctx) {
            return;
        }
        // The Enter confirming an alias whose command already started.
        if self.alias_confirm_keys(ctx) {
            return;
        }
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k));
        let (cmd, shift) = ctx.input(|i| (i.modifiers.command, i.modifiers.shift));
        // Single letters: alone or with Shift, never with Ctrl / Alt.
        let letter = keys::letter_alias(ctx.input(|i| i.modifiers));
        if pressed(Key::F1) {
            self.open_help();
        }
        let open = self.open_state();
        // Rule 24: the UCS planes a plane selector's quick choice offers.
        if open.command_open() || matches!(self.mode, Mode::PickPlane(_)) {
            let list = |p: &crate::part::PartDocument| -> Vec<(String, String)> {
                p.work
                    .planes
                    .keys()
                    .filter_map(|id| {
                        let (owner, which) = id.rsplit_once(':')?;
                        matches!(which, "XY" | "XZ" | "YZ")
                            .then(|| (id.clone(), format!("{owner} {which} Plane")))
                    })
                    .collect()
            };
            // In an assembly its UCS live in the Assembly Features tools part (offered to
            // Constrain, which turns them into references of that part's occurrence).
            let tools = self
                .assembly()
                .filter(|_| self.cons.draft.is_some())
                .and_then(|a| {
                    let f = a.features.as_ref()?;
                    Some(a.find(f.occurrence)?.component)
                });
            let mut ucs = match tools {
                Some(t) => self.with_part(t, list).unwrap_or_default(),
                None if self.assembly().is_some() => Vec::new(),
                None => list(self.part()),
            };
            ucs.sort();
            command_ui::set_quick_ucs_planes(ctx, ucs);
        }
        // Enter / Ctrl+Enter in a feature panel: its OK reads the key.
        keys::set_panel_key(ctx, keys::panel_key(&open, pressed(Key::Enter), cmd));
        // Enter in a command with selectors: Continue / OK (`command_ui`).
        if open.flow && pressed(Key::Enter) {
            self.command_enter(cmd);
        }
        // Enter (or Space) with nothing open repeats the last command.
        if (pressed(Key::Enter) || pressed(Key::Space))
            && !cmd
            && open.repeat_on_key()
            && let Some(a) = self.repeatable()
        {
            self.apply(a);
        }
        // ---- end A0
        if pressed(Key::F7) && self.editing.is_some() {
            self.slice = !self.slice;
        }
        if pressed(Key::F11) && self.editing.is_some() {
            self.relax = !self.relax;
        }
        if pressed(Key::F6) {
            self.set_view(StandardView::Home);
        }
        if pressed(Key::F8) {
            self.show_labels = true;
        }
        if pressed(Key::F9) {
            self.show_labels = false;
        }
        // The assembly's own letters and Ctrl+C / Ctrl+V; the part's
        // letters below do nothing there.
        let in_asm = self.is_assembly();
        if in_asm {
            self.assembly_keys(ctx, letter);
        }
        // A 3D sketch has its own letters (`alias_input`, Env::Sketch3d).
        let letter = letter && !in_asm && !self.is_drawing() && self.sketch3d.is_none();
        if cmd && shift && pressed(Key::S) {
            self.open_dialog(files::DialogPurpose::SaveAs);
        } else if cmd && pressed(Key::S) {
            self.save();
        } else if letter && pressed(Key::S) && self.editing.is_none() {
            self.apply(Action::StartSketch);
        }
        if letter && pressed(Key::M) && self.editing.is_none() {
            self.apply(Action::App(commands::AppCmd::Measure));
        }
        if letter && pressed(Key::E) {
            self.apply(Action::Extrude);
        }
        if letter && pressed(Key::R) && self.editing.is_none() {
            self.apply(Action::Revolve);
        }
        if letter && pressed(Key::H) && self.editing.is_none() {
            self.apply(Action::Hole);
        }
        // Ctrl+A outside a sketch: everything of the selection mode.
        if cmd && pressed(Key::A) && self.editing.is_none() && self.extrude.is_none() && !in_asm {
            self.select_all();
        }
        // Ctrl+A in a sketch: select all its curves.
        if cmd
            && pressed(Key::A)
            && let Some(i) = self.editing
        {
            self.tools.selected = self.part().sketches[i]
                .sketch
                .entities()
                .map(|(id, _)| id)
                .collect();
        }
        if cmd && pressed(Key::O) {
            let now = ctx.input(|i| i.time);
            self.request(files::Pending::Open, now);
        }
        if cmd && pressed(Key::N) {
            self.open_new_file();
        }
        if cmd && (pressed(Key::Y) || (shift && pressed(Key::Z))) {
            self.redo();
        } else if cmd && pressed(Key::Z) {
            self.undo();
        }
        if self.editing.is_some() && !cmd {
            let tool = [
                (Key::L, Tool::Line),
                (Key::C, Tool::CircleCenter),
                (Key::R, Tool::RectTwoPoint),
                (Key::D, Tool::Dimension),
                (Key::X, Tool::Trim),
                (Key::O, Tool::Offset),
            ]
            .into_iter()
            .find(|(k, _)| letter && pressed(*k));
            if let Some((_, t)) = tool {
                self.tools.set_tool(t);
            }
            if pressed(Key::Enter) {
                self.tool_op(|t, ps| t.finish(ps));
            }
            if pressed(Key::Delete) {
                self.delete_selection();
            }
        }
        // With nothing left for Esc to end, it leaves Edit in place (spec 3.10).
        let esc_returns = pressed(Key::Escape)
            && self.in_place_now().is_some()
            && self.editing.is_none()
            && self.open_state().command.is_none()
            && self.sel.is_empty()
            // A subassembly in place: Esc first clears its selection and tool.
            && self.asm.sel.is_empty()
            && self.asm.sub.is_empty()
            && self.asm.tool.is_none()
            && self.cons.draft.is_none()
            && self.part_planned.is_none()
            && self.sel_menu.is_none()
            && self.constraint_menu.is_none()
            && matches!(self.mode, Mode::Normal)
            && !egui::Popup::is_any_open(ctx)
            && self.layout.escape_target(ctx).is_none();
        if esc_returns {
            self.return_to_assembly();
            return;
        }
        // In a 3D sketch Esc steps back one level (the box / triad, the
        // tool, then the sketch) and touches nothing else.
        if pressed(Key::Escape) && self.sketch3d.is_some() {
            self.sketch3d_escape();
            return;
        }
        // Esc first closes the selection menu (Shift + right-click).
        if pressed(Key::Escape)
            && self.sel_menu.take().is_none()
            && self.constraint_menu.take().is_none()
        {
            self.select_other = None;
            self.project_geometry = false;
            self.relink = None;
            self.work_draft = None;
            self.blend_draft = None;
            self.shell_draft = None;
            self.sweep_draft = None;
            self.loft_draft = None;
            self.coil_draft = None;
            self.rib_draft = None;
            self.draft_draft = None;
            self.part_planned = None;
            self.cancel_thicken();
            self.cancel_delete_face();
            self.cancel_move_bodies();
            // Esc closes the Section View panel; an unfinished section goes.
            if let Some(s) = self.section.as_mut() {
                s.editing = false;
                if s.planes.len() < s.kind.planes() {
                    self.section = None;
                }
            }
            self.close_body_cmds();
            self.pattern_draft = None;
            self.cancel_hole();
            self.thread_draft = None;
            self.sketch3d_escape();
            self.sm.draft = None;
            self.end_feature_edit();
            self.face_sel = None;
            self.edge_sel = None;
            if !self.sel.is_empty() {
                self.prev_sel = std::mem::take(&mut self.sel);
            }
            if self.editing.is_some() && self.tools.tool != Tool::Select {
                self.tools.escape();
            } else {
                self.tools.selected.clear();
                self.tools.selected_points.clear();
            }
            self.mode = Mode::Normal;
            self.cancel_extrude();
            self.tools.edit_pattern = None;
            self.target_pick = None;
            self.dragging = None;
            self.arc_drag = None;
            self.file_status = None;
        }
    }

    /// Quick Access bar with the File menu.
    fn quick_access(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Menu titles are plain words until the cursor is over them.
            ui.visuals_mut().button_frame = false;
            ui.menu_button(RichText::new("File").strong(), |ui| {
                ui.set_min_width(260.0);
                self.file_menu(ui);
            });
            ui.menu_button("View", |ui| {
                ui.set_min_width(220.0);
                self.view_menu(ui);
            })
            .response
            .on_hover_text("User Interface: panels, Clean Screen (Ctrl+0), Full Screen (F11)");
            ui.visuals_mut().button_frame = true;
            ui.separator();
            let now = ui.input(|i| i.time);
            if theme::tool_button(ui, icons::Icon::Folder, true, "Open")
                .on_hover_text("Open (Ctrl+O)")
                .clicked()
            {
                self.request(files::Pending::Open, now);
            }
            // Home has no document: no Save, Undo, selection or material.
            if self.home.shown {
                ui.separator();
                ui.label(RichText::new("Home").strong());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.visuals_mut().button_frame = false;
                    ui.menu_button("Help", |ui| {
                        ui.set_min_width(200.0);
                        self.help_menu(ui);
                    });
                    ui.label(RichText::new("3DCadCraft").weak());
                });
                return;
            }
            if theme::tool_button(ui, icons::Icon::FileSave, true, "Save")
                .on_hover_text("Save (Ctrl+S)")
                .clicked()
            {
                self.save();
            }
            ui.separator();
            let undo = self
                .history
                .undo_label()
                .map(|l| format!("Undo {l} (Ctrl+Z)"));
            if theme::tool_button(ui, icons::Icon::Undo, undo.is_some(), "Undo")
                .on_hover_text(undo.unwrap_or_else(|| "Undo (Ctrl+Z)".to_owned()))
                .clicked()
            {
                self.undo();
            }
            let redo = self
                .history
                .redo_label()
                .map(|l| format!("Redo {l} (Ctrl+Y)"));
            if theme::tool_button(ui, icons::Icon::Redo, redo.is_some(), "Redo")
                .on_hover_text(redo.unwrap_or_else(|| "Redo (Ctrl+Y)".to_owned()))
                .clicked()
            {
                self.redo();
            }
            if theme::tool_button(ui, icons::Icon::Rebuild, true, "Rebuild All")
                .on_hover_text("Rebuild All: recompute every feature from scratch")
                .clicked()
            {
                self.rebuild_all();
            }
            self.import_update_button(ui);
            self.context_update_button(ui);
            self.qat_user_buttons(ui);
            ui.separator();
            // A drawing has no model selection priorities, materials or
            // appearances (Inventor's drawing toolbar shows none of them).
            if !self.is_drawing() {
                if self.is_assembly() {
                    self.asm_select_menu(ui);
                } else {
                    self.select_menu(ui);
                }
                ui.separator();
                self.material_qat(ui);
                ui.separator();
            }
            let dirty = self.dirty_cache.1;
            ui.label(
                RichText::new(format!(
                    "{}{}",
                    self.document_title(),
                    if dirty { " *" } else { "" }
                ))
                .strong(),
            )
            .on_hover_text(if dirty { "Unsaved changes" } else { "Saved" });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.visuals_mut().button_frame = false;
                ui.menu_button("Help", |ui| {
                    ui.set_min_width(200.0);
                    self.help_menu(ui);
                });
                ui.visuals_mut().button_frame = true;
                self.command_search(ui);
                ui.label(RichText::new("3DCadCraft").weak());
            });
        });
    }

    /// The commands the user added to the Quick Access Toolbar (spec 0.21 V6):
    /// a click runs one, its right-click menu takes it off again.
    fn qat_user_buttons(&mut self, ui: &mut egui::Ui) {
        let ids = std::sync::Arc::new(self.keymap.qat.clone());
        ui.ctx()
            .data_mut(|d| d.insert_temp(keymap::qat_id(), ids.clone()));
        if ids.is_empty() {
            return;
        }
        ui.separator();
        let mut run = None;
        let mut remove = None;
        for id in ids.iter() {
            let Some(c) = commands::by_id(id) else {
                continue;
            };
            let r = theme::tool_button(ui, c.icon, c.action.is_some(), c.name).on_hover_text(
                format!("{} (Quick Access Toolbar; right-click to remove)", c.name),
            );
            if r.clicked() {
                run = Some(c);
            }
            r.context_menu(|ui| {
                if ui.button("Remove from Quick Access Toolbar").clicked() {
                    remove = Some(c.id);
                    ui.close();
                }
            });
        }
        if let Some(id) = remove {
            self.keymap.qat_remove(id);
            self.keymap_tips_dirty = true;
        }
        if let Some(c) = run {
            self.start_command(c);
        }
    }

    fn build_scene(&self) -> SceneGeometry {
        let mut g = SceneGeometry::default();

        // Ground grid on XY, 10 mm spacing; a sketch being edited has its own
        // grid, and two with different steps in one view read as noise.
        if self.editing.is_none() {
            let grid = theme::scene_rgb(theme::canvas().ground_grid);
            for i in -10..=10 {
                let t = i as f64 * 10.0;
                g.add_line(
                    &Point3::new(t, -100.0, 0.0),
                    &Point3::new(t, 100.0, 0.0),
                    grid,
                );
                g.add_line(
                    &Point3::new(-100.0, t, 0.0),
                    &Point3::new(100.0, t, 0.0),
                    grid,
                );
            }
        }
        // World axes.
        let o = Point3::origin();
        g.add_line(&o, &Point3::new(30.0, 0.0, 0.0), [0.9, 0.1, 0.1]);
        g.add_line(&o, &Point3::new(0.0, 30.0, 0.0), [0.1, 0.7, 0.1]);
        g.add_line(&o, &Point3::new(0.0, 0.0, 30.0), [0.1, 0.2, 0.9]);

        if self.is_drawing() {
            return g;
        }
        if self.is_assembly() {
            self.assembly_scene(&mut g);
            return g;
        }
        // Flat Pattern on: the unfolded sheets instead of the part.
        if let Some(flat) = self.sm_flat_part() {
            material::add_part_meshes(&mut g, &flat);
            return g;
        }
        // Faces in their appearance (face > feature > body > part > material).
        {
            let _t = frame_trace::span("part meshes");
            material::add_part_meshes(&mut g, self.part());
        }
        let _hl = frame_trace::span("in place and threads");
        // Edit in place: the rest of the assembly around it (spec 3.10).
        self.in_place_scene(&mut g);
        // Cosmetic threads: a banded texture on their faces (one mesh).
        if self.thread_texture {
            g.add_thread_bands(&crate::part::ThreadBands::of(&self.part().cosmetic_threads));
        }
        g
    }

    /// What lies over the part and changes with the hover and the selection: the selected and
    /// prehighlighted faces and the Trim preview, in buffers of their own
    /// (`ViewportRenderer::upload_overlay`), so a hover does not build and upload the part again.
    fn build_overlay(&self) -> SceneGeometry {
        if self.is_assembly() && !self.is_drawing() {
            let _t = frame_trace::span("assembly overlay");
            let mut g = self.asm_hover_overlay();
            // Constrain's picks and hover, depth-tested.
            self.add_cons_faces(&mut g);
            // The relationship in focus: its components and geometry.
            self.add_rel_focus(&mut g);
            return g;
        }
        let mut g = SceneGeometry::default();
        if self.is_drawing() || self.sm.flat {
            return g;
        }
        let _t = frame_trace::span("overlay");
        let body = &self.part().body;
        // Selected (blue) and prehighlighted (green) faces: drawn again just
        // outside the body, so the depth test hides them behind other faces.
        // The box of the vertices: `bounding_box` reads every mesh position, on every hover.
        let eps = body
            .vertices()
            .map(|(_, v)| v.point)
            .fold(None, |b: Option<(Point3, Point3)>, p| {
                Some(b.map_or((p, p), |(lo, hi)| (lo.inf(&p), hi.sup(&p))))
            })
            .map_or(1e-3, |(a, b)| ((b - a).norm() * 2e-4).max(1e-4));
        let opts = TessellationOptions::default();
        let mut paint = |faces: Vec<crate::kernel::FaceId>, color: [f32; 3], through: bool| {
            for f in faces {
                if let Ok(m) = body.face_mesh(f, &opts) {
                    let pos: Vec<Point3> = m
                        .positions
                        .iter()
                        .zip(&m.normals)
                        .map(|(p, n)| p + n * eps)
                        .collect();
                    g.add_mesh(&pos, &m.normals, &m.triangles, color);
                    if through {
                        let [r, g2, b] = color;
                        g.add_mesh_through(&pos, &m.normals, &m.triangles, [r, g2, b, 0.35]);
                    }
                    // A surface is seen from both sides: its highlight goes on the back too
                    // (turned over), or a face whose normal points away stayed hidden behind it.
                    if crate::part::select::face_on_surface(body, f) {
                        let back: Vec<Point3> = m
                            .positions
                            .iter()
                            .zip(&m.normals)
                            .map(|(p, n)| p - n * eps)
                            .collect();
                        let normals: Vec<_> = m.normals.iter().map(|n| -n).collect();
                        let tris: Vec<[u32; 3]> =
                            m.triangles.iter().map(|t| [t[0], t[2], t[1]]).collect();
                        g.add_mesh(&back, &normals, &tris, color);
                    }
                }
            }
        };
        let (sel, hover) = &self.scene_sel;
        for x in sel {
            paint(
                self.item_faces(x),
                theme::scene_rgb(theme::canvas().selected_face),
                self.colors.hidden_faces,
            );
        }
        if let Some(h) = hover
            && !sel.contains(h)
        {
            paint(
                self.item_faces(h),
                theme::scene_rgb(theme::canvas().hover_face),
                false,
            );
        }
        self.add_trim_preview(&mut g);
        g
    }

    /// The plane under the cursor. A model face wins over the origin planes
    /// (which are large, translucent and usually *in front of* the faces
    /// the user is aiming at); origin planes are picked where no face is.
    /// [`Self::plane_under`] for a sketch plane, origin planes included.
    pub(super) fn plane_under_pub(&self, pos: egui::Pos2, rect: egui::Rect) -> Option<PlaneRef> {
        self.plane_under(pos, rect, true)
    }

    fn plane_under(
        &self,
        pos: egui::Pos2,
        rect: egui::Rect,
        with_origin_planes: bool,
    ) -> Option<PlaneRef> {
        use crate::command::selection::Category;
        match self.other_choice(pos) {
            Some(select::SelItem::Face(n)) => return Some(PlaneRef::Face(n.clone())),
            Some(_) => return None,
            None => {}
        }
        let (origin, dir) = self.camera.ray(pos, rect)?;
        let body = &self.part().body;
        if let Some((f, _)) = self.face_hit(&origin, &dir)
            && let Some(name) = body.face(f).and_then(|f| f.name.clone())
        {
            return Some(PlaneRef::Face(name));
        }
        let work = self
            .work_plane_under(pos, rect)
            .map(|(id, t)| (t, PlaneRef::Work(id)));
        if !with_origin_planes || !self.cat_on(Category::Origin) {
            return work.map(|(_, p)| p);
        }
        let half = self.origin_plane_half();
        OriginPlane::ALL
            .into_iter()
            .filter_map(|p| {
                Some((
                    overlay::hit_origin_plane(p, half, &origin, &dir)?,
                    PlaneRef::Origin(p),
                ))
            })
            .chain(work)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, p)| p)
    }

    /// Uploads a changed scene and draws the 3D view into `rect`.
    fn render_view(
        &mut self,
        ui: &egui::Ui,
        frame: &eframe::Frame,
        rect: egui::Rect,
        painter: &egui::Painter,
    ) {
        let scene = std::mem::take(&mut self.scene_dirty).then(|| {
            let _t = frame_trace::span("build scene");
            self.build_scene()
        });
        let overlay_dirty = std::mem::take(&mut self.overlay_dirty);
        let overlay = (scene.is_some() || overlay_dirty).then(|| self.build_overlay());
        let _t = frame_trace::span("render");
        let cut = self.view_cut();
        let style = self.visual_style.style();
        match (frame.wgpu_render_state(), self.renderer.as_mut()) {
            (Some(rs), Some(renderer)) => {
                if let Some(scene) = scene {
                    renderer.upload(rs, &scene);
                }
                if let Some(overlay) = overlay {
                    let _t = frame_trace::span("overlay upload");
                    renderer.upload_overlay(rs, &overlay);
                }
                for (slot, picture) in self.colors.finished_pictures() {
                    renderer.set_picture(rs, slot, &picture);
                }
                if self.colors.pictures_pending() {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(100));
                }
                renderer.use_background = self.colors.background.on;
                renderer.use_cap = self.colors.cap.on;
                theme::set_prehighlight(self.select.prehighlight);
                let ppp = ui.ctx().pixels_per_point();
                let size = [
                    (rect.width() * ppp).round() as u32,
                    (rect.height() * ppp).round() as u32,
                ];
                let aspect = (rect.width() / rect.height().max(1.0)) as f64;
                let tex = renderer.render(
                    rs,
                    size,
                    &self.camera.view_projection(aspect),
                    &self.camera.eye(),
                    cut,
                    style,
                );
                let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(tex, rect, uv, Color32::WHITE);
            }
            _ => {
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "wgpu is not available",
                    egui::FontId::proportional(18.0),
                    Color32::RED,
                );
            }
        }
    }

    fn viewport(&mut self, ui: &mut egui::Ui, frame: &eframe::Frame) {
        let _t = frame_trace::span("viewport");
        // A drawing has its own 2D sheet view (`drawing.rs`).
        if self.is_drawing() {
            self.drawing_viewport(ui);
            return;
        }
        let (rect, mut response) =
            ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.viewport_rect = rect;
        // A row of the Files tab dropped here.
        if let Some(item) = response.dnd_release_payload::<file_explorer::FileItem>()
            && let Some(p) = ui.ctx().pointer_interact_pos()
        {
            self.file_item_dropped(&item, p, rect);
        }
        self.view_history.watch(&self.camera, ui.input(|i| i.time));
        // Zoom Window owns the mouse until its rectangle is drawn.
        if self.zoom_window.is_some() {
            let painter = ui.painter_at(rect);
            self.zoom_window_input(ui.ctx(), &painter, rect);
            response.flags = egui::response::Flags::empty();
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }
        // New geometry out of the view (a sketch's sizes, a placement).
        self.keep_in_view(ui.ctx(), rect);
        // What may be picked this frame: selector kinds ∩ user filter.
        self.update_pick_filter();
        let pointer = response.hover_pos();
        // --- ViewCube: running transition, cube/compass drags (they own
        // the pointer for the whole drag, before anything else picks) ---
        if self.view_cube.tick(&mut self.camera, ui.input(|i| i.time)) {
            ui.ctx().request_repaint();
        }
        let scrolled = response.hovered() && ui.input(|i| i.smooth_scroll_delta.y != 0.0);
        let press = ui.input(|i| i.pointer.press_origin());
        let cube_on = self.layout.visible(layout::Element::ViewCube);
        let cube_drag = cube_on
            && self
                .view_cube
                .input(&mut self.camera, rect, &response, press, scrolled);
        let on_cube = if cube_on {
            self.view_cube
                .drag_hit()
                .or_else(|| pointer.and_then(|p| viewcube::pick(&self.camera, rect, p)))
        } else {
            None
        };
        // A moving view picks nothing under the cursor (Inventor suspends prehighlight while
        // the view moves): the hover's work ran on every frame of an orbit over a large model.
        let now = ui.input(|i| i.time);
        if scrolled {
            self.last_wheel = now;
        }
        self.view_moving = view_moving(NavInput {
            middle_drag: response.dragged_by(PointerButton::Middle),
            primary_drag: response.dragged_by(PointerButton::Primary),
            secondary_drag: response.dragged_by(PointerButton::Secondary),
            fkey: ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4)),
            was_dragging: self.nav_dragging,
            button_event: ui.input(|i| i.pointer.any_pressed() || i.pointer.any_released()),
            since_wheel: now - self.last_wheel,
            cube: cube_drag || self.view_cube.animating(),
            sketching: self.editing.is_some() || self.sketch3d.is_some(),
        });
        if self.view_moving && now - self.last_wheel < WHEEL_REST_S {
            // The hover comes back once the wheel rests.
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs_f64(WHEEL_REST_S));
        }
        // The pointer as the cube and the wheel's zoom see it; `pointer` is what may be picked.
        let nav_pointer = pointer;
        let pointer = pointer.filter(|_| !self.view_moving);

        if self.is_assembly() {
            // The ViewCube: clicks and its menu, as in a part.
            if response.clicked()
                && let Some(hit) = on_cube
            {
                self.cube_clicked(hit);
            }
            if response.secondary_clicked() {
                self.cube_context = on_cube.is_some();
            }
            if self.cube_context {
                response.context_menu(|ui| self.cube_menu(ui));
            }
            self.assembly_viewport(
                ui,
                frame,
                rect,
                &response,
                nav_pointer,
                on_cube.is_some(),
                cube_drag,
            );
            let painter = ui.painter_at(rect);
            self.draw_cog(&painter, rect);
            if self.layout.visible(layout::Element::Triad) {
                viewcube::draw_triad(&painter, &self.camera, rect);
            }
            if self.layout.visible(layout::Element::ViewCube) {
                let cube_active = self.view_cube.dragging();
                viewcube::draw(&painter, &self.camera, rect, nav_pointer, cube_active);
            }
            return;
        }
        // Measure into a field takes the click first (`measure_pick`).
        if on_cube.is_none() {
            self.measure_pick_click(&mut response, rect);
            // Direct Edit: its triad and glyphs take their clicks (`gui/direct_edit.rs`).
            self.direct_view_click(&mut response, rect);
        }
        // --- picking a sketch plane ---
        let picking = matches!(self.mode, Mode::PickPlane(_));
        let click = response.clicked_by(PointerButton::Primary);
        let plane_hover = match (picking, pointer, on_cube) {
            (true, Some(p), None) => self.sketch_plane_under(p, rect, click),
            _ => None,
        };
        if picking
            && click
            && on_cube.is_none()
            && let Some(plane) = plane_hover.clone()
        {
            self.plane_picked(plane);
        }
        // --- model selection: faces light up under the cursor, a click
        // selects one (and its feature) and shows the suggestions ---
        // --- Fillet / Chamfer command: picks edges ---
        let corners_mode = self.blend_draft.as_ref().is_some_and(|d| d.corners);
        let faces_mode =
            !corners_mode && self.blend_draft.as_ref().is_some_and(|d| d.picks_faces());
        // The Setback tab's Vertex selector: model vertices.
        let corner_hover = match (corners_mode, pointer, on_cube) {
            (true, Some(p), None) => match self.vertex_under(p, rect) {
                Some(crate::part::PointRef::Vertex(name)) => Some(name),
                _ => None,
            },
            _ => None,
        };
        if response.clicked_by(PointerButton::Primary)
            && let Some(name) = corner_hover.as_deref()
        {
            let body = self.part().body.clone();
            if let Some(d) = self.blend_draft.as_mut() {
                d.pick_corner(&body, name);
            }
        }
        let blend_hover = match (&self.blend_draft, pointer, on_cube) {
            (Some(_), Some(p), None) if !faces_mode && !corners_mode => self.edge_under(p, rect),
            _ => None,
        };
        // Loop / Feature / Full Round pick faces.
        let blend_face_hover = match (&self.blend_draft, pointer, on_cube) {
            (Some(_), Some(p), None) if faces_mode => match self.plane_under(p, rect, false) {
                Some(PlaneRef::Face(name)) => Some((name, p)),
                _ => None,
            },
            _ => None,
        };
        if self.blend_draft.as_ref().is_some_and(|d| {
            d.hover.as_ref().map(|h| h.0) != blend_hover
                || d.hover.as_ref().is_some_and(|h| h.1 != d.chain)
        }) {
            // Taken out for the call: no copy of the body.
            if let Some(mut d) = self.blend_draft.take() {
                d.set_hover(&self.part().body, blend_hover);
                self.blend_draft = Some(d);
            }
        }
        if self.blend_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some(e) = blend_hover
        {
            let body = self.part().body.clone();
            if let Some(d) = self.blend_draft.as_mut() {
                d.pick(&body, e);
            }
        }
        if self.blend_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some((name, p)) = blend_face_hover.clone()
        {
            self.blend_face_pick(&name, p, rect);
        }
        // --- Shell / Face Draft / Hole / Thread: pick faces (with the model
        // point) ---
        let face_cmd = self.shell_draft.is_some()
            || self.thicken_draft.is_some()
            || self.delete_draft.is_some()
            || self.hole_draft.is_some()
            || self.thread_draft.is_some()
            || self.draft_draft.as_ref().is_some_and(|d| d.picks_faces());
        let shell_hover = match (face_cmd, pointer, on_cube) {
            (true, Some(p), None) => self.camera.ray(p, rect).and_then(|(o, dir)| {
                let dir = dir.try_normalize(1e-12)?;
                let (f, t) = self.face_hit(&o, &dir)?;
                Some((f, o + dir * t))
            }),
            _ => None,
        };
        if self.shell_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some((f, at)) = shell_hover
        {
            self.shell_pick(f, at);
        }
        if self.thread_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some((f, at)) = shell_hover
        {
            self.thread_pick(f, at);
        }
        // Hole: a sketch point, a circular edge or a planar face.
        let hole_hover = match (&self.hole_draft, pointer, on_cube) {
            (Some(_), Some(p), None) => {
                let e = self.edge_under(p, rect);
                self.hole_pick_under(p, rect, e, shell_hover)
            }
            _ => None,
        };
        // A placement dimension's value: edit in place / its menu.
        let on_hole_dim = self.hole_draft.is_some()
            && on_cube.is_none()
            && pointer.is_some_and(|p| self.hole_dim_at(p, rect).is_some());
        let dim_took = on_hole_dim && self.hole_dim_input(&response, pointer, rect);
        if self.hole_draft.is_some()
            && !dim_took
            && response.clicked_by(PointerButton::Primary)
            && let Some(pick) = hole_hover.clone()
        {
            self.hole_pick(pick);
        }
        // Combine / Split: bodies, faces, planes, sketches (`gui/combine_split.rs`).
        let body_cmd = self.combine_draft.is_some() || self.split_draft.is_some();
        let body_hover = match (body_cmd, pointer, on_cube) {
            (true, Some(p), None) => self.body_cmd_hover(p, rect),
            _ => None,
        };
        if body_cmd
            && response.clicked_by(PointerButton::Primary)
            && let Some(h) = body_hover.clone()
        {
            self.body_cmd_pick(h);
        }
        // Thicken/Offset: faces, quilts, the solid (`gui/thicken.rs`).
        if self.thicken_draft.is_some()
            && on_cube.is_none()
            && response.clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
        {
            self.thicken_click(p, rect);
        }
        // Delete Face: its faces (`gui/delete_face.rs`).
        if self.delete_draft.is_some()
            && on_cube.is_none()
            && response.clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
        {
            self.delete_face_click(p, rect);
        }
        // Move Bodies: bodies, the line of a step (`gui/move_bodies.rs`).
        if self.move_draft.is_some()
            && on_cube.is_none()
            && response.clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
        {
            self.move_bodies_click(p, rect);
        }
        // Section View: its planes.
        if self.section.as_ref().is_some_and(|s| s.editing)
            && on_cube.is_none()
            && response.clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
        {
            self.section_click(p, rect);
        }
        // A planned part command: what its active selector takes
        // (`gui/part_planned.rs`).
        if self.part_planned.is_some()
            && on_cube.is_none()
            && response.clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
        {
            self.part_planned_click(p, rect);
        }
        // Face Draft: what its active selector takes (`gui/draft.rs`).
        let draft_hover = match (self.draft_draft.is_some(), pointer, on_cube) {
            (true, Some(p), None) => self.draft_hover(p, rect, shell_hover),
            _ => None,
        };
        if self.draft_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some(h) = draft_hover.clone()
        {
            self.draft_pick(h);
        }
        let draft_edge = match &draft_hover {
            Some(draft::DraftPick::Edge(e)) => Some(*e),
            _ => None,
        };
        let draft_plane = match &draft_hover {
            Some(draft::DraftPick::Plane(p)) => Some(p.clone()),
            _ => None,
        };
        // --- Pattern / Mirror: features (faces), solids, directions,
        // axes and planes ---
        let pat_geom = self
            .pattern_draft
            .as_ref()
            .is_some_and(|d| d.picks_geometry());
        let pat_face = match (pat_geom, pointer, on_cube) {
            (true, Some(p), None) => self.camera.ray(p, rect).and_then(|(o, dir)| {
                let dir = dir.try_normalize(1e-12)?;
                self.face_hit(&o, &dir).map(|(f, _)| f)
            }),
            _ => None,
        };
        let (pat_edge, pat_plane) = match (&self.pattern_draft, pointer, on_cube) {
            (Some(d), Some(p), None) if !d.picks_geometry() => {
                let e = if d.picks_lines() {
                    // A curved edge is a path of a rectangular direction.
                    self.edge_under(p, rect).filter(|&e| {
                        d.picks_paths() || self.part().body.edge_direction(e).is_some()
                    })
                } else {
                    None
                };
                let pl = if e.is_none() && d.picks_planes() {
                    self.plane_under(p, rect, true)
                } else {
                    None
                };
                (e, pl)
            }
            _ => (None, None),
        };
        if self.sketch3d.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let (Some(p), None) = (pointer, on_cube)
        {
            let ctrl = ui.input(|i| i.modifiers.ctrl);
            self.sketch3d_click(p, rect, ctrl);
        }
        if self.pattern_draft.is_some() && response.clicked_by(PointerButton::Primary) {
            if let Some(f) = pat_face {
                self.pattern_pick_face(f);
            } else if pat_edge.is_some() || pat_plane.is_some() {
                self.pattern_pick_ref(pat_edge, pat_plane.clone());
            } else if let (Some(p), None) = (pointer, on_cube) {
                self.pattern_pick_other(p, rect);
            }
        }
        // --- Work Plane command: picks planes, edges and points ---
        let wp_hover = match (&self.work_draft, pointer, on_cube) {
            (Some(d), Some(p), None) => self.wp_input_under(p, rect, d.kind),
            _ => None,
        };
        if self.work_draft.is_some() && self.in_place_now().is_some() {
            // Another component's face under the cursor: its highlight.
            self.asm.context_hover = match (&wp_hover, pointer) {
                (Some(work::WpInput::Plane(PlaneRef::Context(_))), Some(p)) => {
                    self.context_face_under(p, rect).map(|(_, _, h)| h)
                }
                _ => None,
            };
        }
        if self.work_draft.is_some()
            && response.clicked_by(PointerButton::Primary)
            && let Some(input) = wp_hover.clone()
        {
            if let Some(p) = pointer {
                self.work_context_pick(&input, p, rect);
            }
            if let Some(d) = self.work_draft.as_mut() {
                d.pick(input);
            }
        }
        // --- Edit Form of a Freeform: its cage takes the pointer ---
        let ff_took = self.ff_view_input(ui, &response, rect);
        let idle = !picking
            && self.work_draft.is_none()
            && self.blend_draft.is_none()
            && self.shell_draft.is_none()
            && !self.sweep_loft_open()
            && !self.coil_rib_open()
            && self.draft_draft.is_none()
            && !body_cmd
            && self.part_planned.is_none()
            && self.thicken_draft.is_none()
            && self.delete_draft.is_none()
            && self.move_draft.is_none()
            && !self.section.as_ref().is_some_and(|s| s.editing)
            && self.pattern_draft.is_none()
            && self.hole_draft.is_none()
            && self.thread_draft.is_none()
            && self.editing.is_none()
            && self.extrude.is_none()
            && self.prim_draft.is_none()
            && self.target_pick.is_none()
            && self.sm.draft.is_none()
            && self.ff_edit.is_none()
            && !ff_took
            // The open 3D sketch takes the view's clicks itself (its tools,
            // its own selection and triad).
            && self.sketch3d.is_none()
            && on_cube.is_none();
        // Edges first (vertex > edge > face, 0-ui §3.2); the other
        // categories come from `sel_item_at` (one pick order, one filter).
        let edge_hover = match (idle, pointer) {
            (true, Some(p)) if self.dragging.is_none() => self.edge_under(p, rect),
            _ => None,
        };
        let face_hover = match (idle, pointer, edge_hover) {
            (true, Some(p), None) => match self.plane_under(p, rect, false) {
                Some(PlaneRef::Face(name)) => Some(name),
                _ => None,
            },
            _ => None,
        };
        // Select Other: resting ~0.7 s over several candidates (every
        // category that passes the filters, at any priority).
        let now = ui.input(|i| i.time);
        let mut edge_hover = edge_hover;
        let mut face_hover = face_hover;
        let mut other_hover: Option<select::SelItem> = None;
        // Select Other also serves an open command that picks model items:
        // its candidates are what the active selector takes.
        let in_command = !idle && !picking && self.select_other_serves_command();
        if std::mem::take(&mut self.other_clear) {
            // The rest stays: the click was made there (`rest_clicked`).
            self.select_other = None;
        }
        self.other_in_command = in_command;
        // A menu or popup open over the view: the control would cover its rows.
        let popup = egui::Popup::is_any_open(ui.ctx())
            || self.sel_menu.is_some()
            || window_under_pointer(ui.ctx());
        if popup {
            self.select_other = None;
        }
        if idle || in_command {
            match (pointer, self.rest) {
                (Some(p), Some((at, _))) if p.distance(at) <= depth::REST_PX => {}
                (Some(p), _) => {
                    self.rest = Some((p, now));
                    self.rest_clicked = false;
                    // Leaving the control's neighbourhood closes it.
                    if self
                        .select_other
                        .as_ref()
                        .is_some_and(|s| s.at.distance(p) > 60.0)
                    {
                        self.select_other = None;
                    }
                }
                (None, _) => {
                    // A window opened over the view (Open, a dialog): the
                    // control stayed on top of it. Its own popup (a
                    // foreground area) keeps it.
                    // The cursor gone off the view (to the ribbon, a panel)
                    // closes it too: it stood over a window opened from there.
                    let ctx = ui.ctx();
                    let covered = window_under_pointer(ctx)
                        || ctx.pointer_latest_pos().is_some_and(|q| !rect.contains(q));
                    if covered {
                        self.select_other = None;
                        self.rest = None;
                    }
                }
            }
            // It opens after a still rest (not where a click was just made), or at
            // once on an arrow key (what lies behind, without waiting).
            let key = if pointer.is_some() && !popup && self.select_other.is_none() {
                select_other_keys(ui.ctx())
            } else {
                0
            };
            if self.select_other.is_none()
                && !popup
                && let (Some(p), Some((at, since))) = (pointer, self.rest)
                && p.distance(at) <= depth::REST_PX
                && (key != 0 || depth::may_open(now - since, self.rest_clicked, popup))
                && self.dragging.is_none()
            {
                let items = if in_command {
                    self.command_candidates(p, rect)
                } else {
                    self.sel_candidates(p, rect)
                };
                if items.len() > 1 {
                    // The key's own step is taken by the control this frame.
                    self.select_other = Some(SelectOther {
                        at: p,
                        items,
                        index: 0,
                    });
                } else {
                    // Nothing behind: do not ask again until the cursor moves.
                    self.rest_clicked = true;
                }
            }
            if self.select_other.is_some() {
                // No repaint of its own: its arrows, keys and the pointer are input, which
                // repaints anyway (a repaint every frame kept a large model busy, spec 0.20 §3.6).
                let accept = self.select_other_ui(ui, rect);
                if let Some(so) = &self.select_other {
                    let cur = so.items[so.index].clone();
                    let at = so.at;
                    (edge_hover, face_hover) = match &cur {
                        select::SelItem::Edge(e) => (Some(*e), None),
                        select::SelItem::Face(f) => (None, Some(f.clone())),
                        _ => (None, None),
                    };
                    other_hover = Some(cur.clone());
                    if accept && in_command {
                        // As if the place were clicked: the command picks
                        // the candidate through the shared pickers.
                        self.inject_click = Some(at);
                    } else if accept {
                        self.select_other = None;
                        self.idle_select(Some(cur), at, false, false);
                    }
                }
            } else if pointer.is_some()
                && !self.rest_clicked
                && self
                    .rest
                    .is_some_and(|(_, s)| now - s < depth::REST_SECONDS + 0.1)
            {
                // Wake up once the rest time has passed.
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(
                        depth::REST_SECONDS + 0.05,
                    ));
            }
        } else {
            self.select_other = None;
        }
        if response.clicked_by(PointerButton::Primary)
            && on_cube.is_none()
            && let Some(p) = pointer
        {
            if self.other_in_command {
                self.other_clear = true;
            } else {
                self.select_other = None;
            }
            // The click took what it showed: no Select Other under the still cursor.
            self.rest_clicked = true;
            if self.prim_draft.is_some() {
                self.primitive_click(p, rect);
            } else if self.target_pick.is_some() {
                self.target_picked(p, rect);
            } else if self.extrude.as_ref().is_some_and(|d| d.axis_pick) {
                self.axis_pick(p, rect);
            } else if self.extrude.is_some() {
                if self.cat_on(crate::command::selection::Category::SketchEntity) {
                    self.extrude_pick(p, rect);
                }
            } else if idle {
                let (add, toggle) = ui.input(|k| (k.modifiers.shift, k.modifiers.command));
                let item = self.sel_item_at(p, rect, edge_hover, face_hover.as_deref());
                self.idle_select(item, p, add, toggle);
            }
        }
        // Double click: Select Tangencies (faces and edges).
        if idle
            && response.double_clicked_by(PointerButton::Primary)
            && let Some(p) = pointer
            && let Some(item) = self.sel_item_at(p, rect, edge_hover, face_hover.as_deref())
            && matches!(item, select::SelItem::Edge(_) | select::SelItem::Face(_))
        {
            self.face_sel = None;
            self.edge_sel = None;
            if !self.sel.contains(&item) {
                self.sel.push(item.clone());
            }
            self.select_tangencies(&item);
        }
        if !idle {
            self.face_sel = None;
            self.edge_sel = None;
        }
        // The body was rebuilt: drop what no longer exists.
        let key = self.body_key();
        if key != self.sel_key {
            self.sel_key = key;
            let part = self.part();
            let alive = |x: &select::SelItem| match x {
                select::SelItem::Face(n) => part.body.find_face(n).is_some(),
                select::SelItem::Edge(_) | select::SelItem::Point(..) => false,
                select::SelItem::Feature(id) => part.features.iter().any(|f| f.id() == id),
                select::SelItem::Body(n) => part
                    .body
                    .solids()
                    .any(|(_, s)| s.name.as_deref() == Some(n.as_str())),
                select::SelItem::Sketch(i) => *i < part.sketches.len(),
                select::SelItem::Vertex(n) => part
                    .body
                    .vertices()
                    .any(|(_, v)| v.name.as_deref() == Some(n.as_str())),
            };
            let sel: Vec<_> = self.sel.iter().filter(|x| alive(x)).cloned().collect();
            let prev: Vec<_> = self.prev_sel.iter().filter(|x| alive(x)).cloned().collect();
            self.sel = sel;
            self.prev_sel = prev;
        }
        // A selected edge that vanished (regeneration, Undo).
        if let Some((e, _)) = self.edge_sel
            && self.part().body.edge(e).is_none()
        {
            self.edge_sel = None;
        }

        // --- right-click: New Sketch on the face under the cursor; inside
        // the edited sketch: the constraint label or curve under it ---
        let label_hit = match (self.dim_sketch(), pointer) {
            (Some(i), Some(p)) if self.show_labels && !picking && on_cube.is_none() => {
                overlay::label_layout(
                    ui.painter(),
                    &self.camera,
                    rect,
                    &self.part().sketches[i].sketch,
                    self.dim_display,
                )
                .into_iter()
                .rev()
                .find(|l| l.rect.contains(p))
                .map(|l| l.constraint)
            }
            _ => None,
        };
        // A click on another dimension while one is edited (in the box or in
        // a value field just used) puts its *name* there: `d3 = d1`
        // follows d1, not only its value (Inventor).
        // Show Dimensions: a dimension's name goes into its field; a face
        // picks the feature whose dimensions show.
        if self.show_dims.is_some() && response.clicked_by(PointerButton::Primary) {
            let named = label_hit.and_then(|c| self.dimension_name_for_link(c));
            let took = match (named, pointer) {
                (Some(n), _) => {
                    self.show_dims_pick(ui.ctx(), n);
                    true
                }
                (None, Some(p)) => self.show_dims_face(p, rect),
                _ => false,
            };
            if took {
                response.flags.remove(
                    egui::response::Flags::CLICKED | egui::response::Flags::FAKE_PRIMARY_CLICKED,
                );
            }
        }
        if response.clicked_by(PointerButton::Primary)
            && let Some(c) = label_hit
            && let Some(name) = self.dimension_name_for_link(c)
        {
            let field = valuefield::recent_field(ui.ctx(), ui.input(|i| i.time));
            let into_box = self
                .tools
                .dim_edit
                .as_ref()
                .is_some_and(|e| e.constraint != c);
            if into_box && let Some(e) = self.tools.dim_edit.as_mut() {
                // A plain value is replaced, an equation gets the name added.
                if crate::part::expr::is_plain_number(&e.text) || e.text.trim().is_empty() {
                    e.text = name;
                } else {
                    e.text.push_str(&name);
                }
                e.focused = false;
                response.flags.remove(
                    egui::response::Flags::CLICKED | egui::response::Flags::FAKE_PRIMARY_CLICKED,
                );
            } else if self.tools.dim_edit.is_none()
                && let Some(id) = field
            {
                ui.ctx()
                    .data_mut(|d| d.insert_temp(measure_pick::result_id(id), name));
                response.flags.remove(
                    egui::response::Flags::CLICKED | egui::response::Flags::FAKE_PRIMARY_CLICKED,
                );
            }
        }
        // Extrude / Revolve open: a double click on a dimension of the
        // profile sketch edits it in place (the preview follows).
        if self.editing.is_none()
            && self.extrude.is_some()
            && response.double_clicked_by(PointerButton::Primary)
            && let Some(c) = label_hit
        {
            self.open_dimension_edit(c);
        }
        if response.secondary_clicked() {
            self.cube_context = on_cube.is_some();
        }
        self.click_shift = ui.input(|i| i.modifiers.shift);
        // Shift + right-click: the selection menu at the cursor (Inventor).
        if response.hovered() && ui.input(|i| i.pointer.button_pressed(PointerButton::Secondary)) {
            let (shift, ctrl) = ui.input(|i| (i.modifiers.shift, i.modifiers.ctrl));
            self.ctrl_rmb = ctrl && !shift && self.editing.is_some();
            self.shift_rmb = shift || self.ctrl_rmb;
        }
        if response.secondary_clicked()
            && self.shift_rmb
            && on_cube.is_none()
            && let Some(p) = pointer
        {
            self.select_other = None;
            if self.ctrl_rmb && self.constraint_ring {
                self.constraint_menu = Some(p);
                self.constraint_menu_fresh = true;
            } else {
                let menu = if self.ctrl_rmb {
                    crate::command::selection::MenuContext::SketchConstraints
                } else {
                    self.shift_menu_context(p, rect)
                };
                self.sel_menu = Some((p, rect, menu));
                self.sel_menu_fresh = true;
            }
        }
        // A right click on an item that is not selected selects it, so the
        // menu offers its commands (rule 17, `gui/sel_menu.rs`).
        if response.secondary_clicked()
            && idle
            && !self.shift_rmb
            && let Some(p) = pointer
        {
            let item = self.sel_item_at(p, rect, edge_hover, face_hover.as_deref());
            self.select_for_menu(item);
        }
        if response.secondary_clicked()
            && let Some(p) = pointer
        {
            self.menu_at = Some((p, rect));
            self.context_target = self.plane_under(p, rect, false);
            self.context_edge = self.edge_under(p, rect);
            self.context_face = self.camera.ray(p, rect).and_then(|(o, d)| {
                let d = d.try_normalize(1e-12)?;
                let (f, _) = self.picker().pick(&o, &d)?;
                self.part().body.face(f).and_then(|x| x.name.clone())
            });
            self.context_point = self.editing.and_then(|i| {
                let plane = &self.part().sketches[i].sketch.plane;
                self.camera
                    .ray_plane(p, rect, plane)
                    .map(|w| plane.project(&w))
            });
            let point_under = self.editing.and_then(|i| {
                let ps = &self.part().sketches[i];
                overlay::pick_any_point(&self.camera, rect, &ps.sketch, p, overlay::POINT_PICK_PX)
                    .map(|q| (q, ps.is_projected(q)))
                    // A curve's end or centre keeps the curve's menu; only
                    // standalone points get the point menu.
                    .filter(|&(q, projected)| {
                        projected || !ps.sketch.entities().any(|(_, e)| e.points().contains(&q))
                    })
            });
            self.sketch_context = match (label_hit, self.editing) {
                (Some(c), _) => Some(SketchCtx::Constraint(c)),
                (None, Some(_)) if point_under.is_some() => point_under.map(|(q, projected)| {
                    if projected {
                        SketchCtx::Point(q)
                    } else {
                        SketchCtx::OwnPoint(q)
                    }
                }),
                (None, Some(i)) => overlay::pick_entity(
                    &self.camera,
                    rect,
                    &self.part().sketches[i].sketch,
                    p,
                    6.0,
                )
                .map(|(e, _)| SketchCtx::Entity(e)),
                _ => None,
            };
        }
        let sketch_context = self.sketch_context;
        let context_target = self.context_target.clone();
        // Shift + right button: the selection menu instead (spec 0.9a §6).
        if !self.shift_rmb && !on_hole_dim {
            response.context_menu(|ui| {
                if self.cube_context {
                    self.cube_menu(ui);
                    return;
                }
                // An open command: its menu (OK, Continue, Back, options…).
                if self.command_context_menu(ui) {
                    return;
                }
                // The 3D sketch's drawing plane (spec 1.10).
                if self.sk3_plane_menu(ui) {
                    ui.separator();
                }
                // Every other command: Next and Back to its inputs (rule 21),
                // Flip where there is a direction, OK and Cancel of its panel.
                if self.step_menu(ui) {
                    if self.flip_available()
                        && icons::menu_item(ui, Some(icons::Icon::MenuFlip), "Flip Direction", true)
                            .clicked()
                    {
                        self.flip_direction();
                        ui.close();
                    }
                    if self.editing.is_none() {
                        self.ok_cancel_menu(ui);
                    }
                    self.blend_mode_menu(ui);
                    ui.separator();
                }
                // No Repeat while any command is open (spec 0.15 §3.1.1, A0).
                if self.open_state().repeat_in_menu()
                    && let Some(a) = self.repeatable()
                {
                    if icons::menu_item(
                        ui,
                        Some(icons::Icon::MenuRepeat),
                        &format!("Repeat {}", command_label(a)),
                        true,
                    )
                    .clicked()
                    {
                        self.apply(a);
                        ui.close();
                    }
                    ui.separator();
                }
                // Inventor's marking menu with nothing selected: the
                // everyday commands of the environment.
                if self.open_state().repeat_in_menu()
                    && self.sel.is_empty()
                    && self.quick_commands_menu(ui)
                {
                    ui.separator();
                }
                if self.editing.is_some() && self.project_geometry {
                    if ui
                        .button("Done (Esc)")
                        .on_hover_text("End Project Geometry")
                        .clicked()
                    {
                        self.project_geometry = false;
                        self.relink = None;
                        ui.close();
                    }
                    ui.separator();
                }
                if self.editing.is_some()
                    && let Some(ctx) = sketch_context
                {
                    self.sketch_context_menu(ui, ctx);
                    ui.separator();
                }
                if self.editing.is_some() {
                    ui.menu_button("Dimension Display", |ui| {
                        for m in crate::sketch::DimDisplay::ALL {
                            if ui.radio(self.dim_display == m, m.label()).clicked() {
                                self.dim_display = m;
                                ui.close();
                            }
                        }
                    });
                    ui.separator();
                }
                if self.editing.is_none() && !self.sel.is_empty() {
                    self.selection_tools_menu(ui);
                    self.selection_menu(ui);
                    self.appearance_context_menu(ui);
                    self.measure_context(ui);
                }
                if self.editing.is_none() && !self.part().hidden_bodies.is_empty() {
                    let n = self.part().hidden_bodies.len();
                    if icons::menu_item(ui, None, &format!("Show All Bodies ({n} hidden)"), true)
                        .clicked()
                    {
                        self.show_all_bodies();
                        ui.close();
                    }
                }
                icons::sub_menu(ui, None, "Projection", |ui| {
                    for p in [
                        camera::Projection::Orthographic,
                        camera::Projection::Perspective,
                        camera::Projection::PerspectiveOrthoFaces,
                    ] {
                        if ui.radio(self.camera.projection == p, p.label()).clicked() {
                            self.apply(Action::Projection(p));
                            ui.close();
                        }
                    }
                });
                // A selection lists New Sketch itself.
                if let Some(plane) = &context_target
                    && (self.editing.is_some() || self.sel.is_empty())
                    && ui.button("New Sketch").clicked()
                {
                    self.mode = Mode::PickPlane(PickPurpose::NewSketch);
                    self.plane_picked(plane.clone());
                    ui.close();
                }
                if self.return_menu_items(ui) {
                    return;
                }
                if icons::menu_item(ui, Some(icons::Icon::Home), "Home View (F6)", true).clicked() {
                    self.set_view(StandardView::Home);
                    ui.close();
                }
                if self.editing.is_none() && ui.button("Rotate at Angle...").clicked() {
                    self.rotate_view = Some(Default::default());
                    ui.close();
                }
                if let Some(line) = self.menu_at.and_then(|(p, r)| self.text_under(p, r))
                    && ui.button("Edit Text").clicked()
                {
                    self.text_edit(line);
                    ui.close();
                }
                if self.editing.is_some() {
                    if self.tools.tool != Tool::Select {
                        if self.step_flow().is_none()
                            && ui
                                .button("Done")
                                .on_hover_text("End the line chain / create the spline")
                                .clicked()
                        {
                            self.tool_op(|t, ps| t.finish(ps));
                            ui.close();
                        }
                        if icons::menu_item(ui, Some(icons::Icon::MenuCancel), "Cancel (Esc)", true)
                            .clicked()
                        {
                            self.tools.escape();
                            ui.close();
                        }
                    }
                    if icons::menu_item(ui, Some(icons::Icon::SketchDoctor), "Sketch Doctor", true)
                        .clicked()
                    {
                        self.sketch_doctor_start();
                        ui.close();
                    }
                    if icons::menu_item(ui, Some(icons::Icon::Finish), "Finish 2D Sketch", true)
                        .clicked()
                    {
                        self.finish_sketch();
                        ui.close();
                    }
                }
            });
        }

        // --- sketch tools ---
        let ctrl = ui.input(|i| i.modifiers.ctrl);
        let alt_held = ui.input(|i| i.modifiers.alt);
        let shift_held = ui.input(|i| i.modifiers.shift);
        let selecting = self.tools.tool == Tool::Select;
        let in_sketch = self.editing.filter(|_| !picking && on_cube.is_none());
        let cursor_pick = match (in_sketch, pointer) {
            (Some(i), Some(p)) => self.sketch_pick(i, p, rect, ctrl, alt_held),
            _ => None,
        };
        // Dynamic Input: reset when the step changes, then apply the locks.
        let hud_key = Some((self.tools.tool, self.tools.pick_count()));
        if self.hud.key != hud_key {
            self.hud = Hud {
                key: hud_key,
                ..Default::default()
            };
        }
        let cursor_pick = cursor_pick.map(|p| self.hud_apply(p));
        if cursor_pick.is_some() {
            self.last_pick = cursor_pick;
        }
        self.tools.shift = shift_held;
        let hovered = match (in_sketch, pointer) {
            (Some(i), Some(p)) if self.dragging.is_none() && selecting && label_hit.is_none() => {
                overlay::pick_point(
                    &self.camera,
                    rect,
                    &self.part().sketches[i].sketch,
                    p,
                    overlay::POINT_SNAP_PX,
                )
            }
            _ => None,
        };
        let hovered_entity = match (in_sketch, pointer) {
            (Some(i), Some(p))
                if hovered.is_none()
                    && label_hit.is_none()
                    && (selecting || self.tools.picks_geometry()) =>
            {
                overlay::pick_entity(
                    &self.camera,
                    rect,
                    &self.part().sketches[i].sketch,
                    p,
                    overlay::CURVE_SNAP_PX,
                )
                .map(|(e, _)| e)
            }
            _ => None,
        };
        if in_sketch.is_some()
            && response.double_clicked_by(PointerButton::Primary)
            && let Some(c) = label_hit
        {
            self.open_dimension_edit(c);
        }
        let dim_label = label_hit.filter(|&c| {
            self.tools.tool == Tool::Dimension
                && in_sketch.is_some_and(|i| {
                    self.part().sketches[i]
                        .sketch
                        .constraint(c)
                        .is_some_and(crate::sketch::Constraint::is_dimension)
                })
        });
        let projected = match (in_sketch, pointer) {
            (Some(i), Some(p))
                if self.project_geometry && response.clicked_by(PointerButton::Primary) =>
            {
                let ctrl = ui.input(|i| i.modifiers.command);
                self.project_click(i, p, rect, shift_held, ctrl)
            }
            _ => false,
        };
        if projected {
        } else if let Some(c) = dim_label
            && response.clicked_by(PointerButton::Primary)
        {
            // Inventor: the Dimension command on an existing dimension edits it.
            self.open_dimension_edit(c);
        } else if in_sketch.is_some() && response.clicked_by(PointerButton::Primary) {
            if selecting && let Some(c) = label_hit {
                // Constraint glyph / dimension: select it (Shift adds).
                if !shift_held {
                    self.tools.selected.clear();
                    self.tools.selected_constraints.clear();
                }
                let sel = &mut self.tools.selected_constraints;
                if let Some(k) = sel.iter().position(|&x| x == c) {
                    sel.remove(k);
                } else {
                    sel.push(c);
                }
            } else if selecting
                && self.tools.skip_pick
                && let (Some((pid, _)), Some(e), Some(i)) =
                    (self.tools.edit_pattern, hovered_entity, in_sketch)
                && let Some((p2, Some(k))) = self.part().sketches[i].sketch.pattern_containing(e)
                && p2 == pid
            {
                // Instances to Skip: toggle the clicked copy.
                let on = self.part().sketches[i]
                    .sketch
                    .pattern(pid)
                    .is_some_and(|p| p.suppressed.contains(&k));
                self.checkpoint("Suppress Element");
                let _ = self.part_mut().sketches[i]
                    .sketch
                    .set_pattern_suppressed(pid, k, !on);
                self.solve();
            } else if selecting {
                if !shift_held {
                    self.tools.selected_constraints.clear();
                }
                // A point no curve uses (a hole's Center Point) is selected
                // on its own; Delete removes it (and its hole).
                let lone = hovered.filter(|&p| {
                    in_sketch.is_some_and(|i| {
                        let sk = &self.part().sketches[i].sketch;
                        !sk.entities().any(|(_, x)| x.points().contains(&p))
                    })
                });
                if !shift_held {
                    self.tools.selected_points.clear();
                }
                match hovered_entity {
                    _ if let Some(p) = lone => {
                        if !shift_held {
                            self.tools.selected.clear();
                        }
                        let sel = &mut self.tools.selected_points;
                        if let Some(k) = sel.iter().position(|&x| x == p) {
                            sel.remove(k);
                        } else {
                            sel.push(p);
                        }
                    }
                    Some(e) => {
                        if !shift_held {
                            self.tools.selected.clear();
                        }
                        if let Some(k) = self.tools.selected.iter().position(|&x| x == e) {
                            self.tools.selected.remove(k);
                        } else {
                            self.tools.selected.push(e);
                        }
                    }
                    None => self.tools.selected.clear(),
                }
            } else if let Some(mut pick) = cursor_pick {
                // Automatic projection (Inventor): Dimension / a constraint
                // on a model vertex or edge (straight, circle, arc, curve)
                // projects it and takes the projected point / curve; Alt
                // held projects nothing.
                let mut refused = false;
                if self.auto_projects(&pick, alt_held)
                    && let (Some(i), Some(p)) = (in_sketch, pointer)
                    && let Some(target) = self.auto_project_pick(p, rect)
                {
                    match self.auto_project(i, target) {
                        Ok(snap) => pick.snap = snap,
                        Err(err) => {
                            // The click was meant for that edge: the tool does
                            // not take it as a placement.
                            refused = true;
                            self.file_status = Some(Err(format!("Project Geometry: {err}")));
                        }
                    }
                }
                if !refused {
                    self.hud_click(pick);
                }
            }
        }
        // Double-click on a curve: select its chain (Fusion; SolidWorks'
        // Select Chain).
        if selecting
            && response.double_clicked_by(PointerButton::Primary)
            && let (Some(i), Some(e)) = (in_sketch, hovered_entity)
        {
            let (chain, _) = self.part().sketches[i].sketch.chain(e);
            if !shift_held {
                self.tools.selected.clear();
            }
            for (c, _) in chain {
                if !self.tools.selected.contains(&c) {
                    self.tools.selected.push(c);
                }
            }
        }
        if in_sketch.is_some()
            && matches!(self.tools.tool, Tool::SplineCv | Tool::SplineInterp)
            && response.double_clicked_by(PointerButton::Primary)
        {
            self.tool_op(|t, ps| t.finish(ps));
        }
        if response.clicked()
            && let Some(hit) = on_cube
        {
            self.cube_clicked(hit);
        }
        // --- sketch-pattern handles (Edit Pattern) ---
        if response.drag_started_by(PointerButton::Primary)
            && let (Some(i), Some(p)) = (in_sketch, ui.input(|i| i.pointer.press_origin()))
            && self.tools.pattern_active()
        {
            let sk = &self.part().sketches[i].sketch;
            let hs = self.tools.pattern_handles(sk);
            if let Some(g) = self.pattern_handle_at(&hs, sk, rect, p) {
                self.pattern_drag = Some((g, String::new()));
            }
        }
        if let (Some((g, _)), Some(i)) = (self.pattern_drag.clone(), in_sketch)
            && response.dragged_by(PointerButton::Primary)
            && let Some(cursor) = response.interact_pointer_pos()
        {
            let plane = self.part().sketches[i].sketch.plane.clone();
            if let Some(w) = self.camera.ray_plane(cursor, rect, &plane) {
                let at = plane.project(&w);
                let sk = self.part().sketches[i].sketch.clone();
                if let Some(t) = self.tools.drag_pattern_handle(&sk, g, at) {
                    self.pattern_drag = Some((g, t));
                }
            }
        }
        if response.drag_stopped() {
            self.pattern_drag = None;
        }

        // --- the 3D sketch's Move triad ---
        if on_cube.is_none() {
            self.sk3_gizmo_input(&response, ui, rect);
        }
        // --- Direct Edit: Snap values and the Move triad ---
        self.direct_tick();
        let direct_drag = on_cube.is_none() && self.direct_triad_input(&response, ui, rect);
        // --- manipulators (before sketch dragging and orbiting) ---
        let handles = self.handles();
        let hot_handle = match (&handles, pointer) {
            (Some((_, hs)), Some(p)) => manip::hit(hs, &self.camera, rect, p),
            _ => None,
        };
        if response.drag_started_by(PointerButton::Primary)
            && on_cube.is_none()
            && let (Some((owner, hs)), Some(p)) = (&handles, ui.input(|i| i.pointer.press_origin()))
            && let Some(i) = manip::hit(hs, &self.camera, rect, p)
        {
            self.manip_drag = Some((*owner, hs[i].clone(), f64::NAN));
        }
        if let Some((owner, h, _)) = self.manip_drag.clone()
            && response.dragged_by(PointerButton::Primary)
            && let Some(cursor) = response.interact_pointer_pos()
            && let Some((o, d)) = self.camera.ray(cursor, rect)
            && let Some(raw) = manip::drag_value(&h.geom, &o, &d)
        {
            let fine = ui.input(|i| i.modifiers.ctrl);
            let v = manip::snap(&h, raw, fine);
            if let Some(m) = self.manip_drag.as_mut()
                && m.2 != v
            {
                m.2 = v;
                if owner == ManipOwner::Hole {
                    self.hole_manip(&h, v);
                } else if owner.live() {
                    self.manip_apply(owner, h.field, v);
                }
            }
        }
        if response.drag_stopped()
            && let Some((owner, h, v)) = self.manip_drag.take()
        {
            if !owner.live() && v.is_finite() {
                self.manip_apply(owner, h.field, v);
            }
            self.hole_drag = None;
            self.history.break_coalescing();
        }
        // Idle view: a box from empty space selects (window / crossing).
        if response.drag_started_by(PointerButton::Primary)
            && self.manip_drag.is_none()
            && idle
            && self.mouse == MousePreset::Inventor
            && !ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4))
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
            && self
                .sel_item_at(press, rect, self.edge_under(press, rect), None)
                .is_none()
            && self.plane_under(press, rect, false).is_none()
        {
            self.box_select = Some(press);
        }
        if response.drag_stopped()
            && idle
            && let (Some(a), Some(b)) = (self.box_select.take(), pointer)
        {
            let (add, toggle) = ui.input(|k| (k.modifiers.shift, k.modifiers.command));
            if a.distance(b) > 3.0 {
                let items = self.box_items(rect, a, b);
                self.face_sel = None;
                self.edge_sel = None;
                self.sel_box(items, add, toggle);
            }
        }
        // A planned panel with logic (the surface commands): a box from empty space adds what
        // the active selector takes (window / crossing, like the idle view).
        if response.drag_started_by(PointerButton::Primary)
            && self.manip_drag.is_none()
            && on_cube.is_none()
            && self.mouse == MousePreset::Inventor
            && self.part_planned_box_wanted()
            && !direct_drag
            && !ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4))
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
            && self.part_planned_item_at(press, rect).is_none()
        {
            self.box_select = Some(press);
        }
        if response.drag_stopped()
            && self.part_planned.is_some()
            && let (Some(a), Some(b)) = (self.box_select.take(), pointer)
            && a.distance(b) > 3.0
        {
            let items = self.box_items(rect, a, b);
            self.part_planned_add(items);
        }
        // Extrude / Revolve: a box from empty space picks profiles (Inventor:
        // window select of several closed profiles).
        if response.drag_started_by(PointerButton::Primary)
            && self.manip_drag.is_none()
            && in_sketch.is_none()
            && on_cube.is_none()
            && self.mouse == MousePreset::Inventor
            && self.target_pick.is_none()
            && self.extrude.as_ref().is_some_and(|d| !d.axis_pick)
            && !ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4))
        {
            self.box_select = ui.input(|i| i.pointer.press_origin());
        }
        if response.drag_stopped()
            && in_sketch.is_none()
            && self.extrude.is_some()
            && let (Some(a), Some(b)) = (self.box_select.take(), pointer)
        {
            let (add, toggle) = ui.input(|k| (k.modifiers.shift, k.modifiers.command));
            self.extrude_box_pick(rect, a, b, add, toggle);
        }
        // Hole: a box from empty space takes the sketch points in it as
        // centres (Ctrl takes them out).
        if response.drag_started_by(PointerButton::Primary)
            && self.manip_drag.is_none()
            && self.hole_draft.is_some()
            && self.hole_drag.is_none()
            && on_cube.is_none()
            && self.mouse == MousePreset::Inventor
            && !ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4))
        {
            self.box_select = ui.input(|i| i.pointer.press_origin());
        }
        if response.drag_stopped()
            && self.hole_draft.is_some()
            && let (Some(a), Some(b)) = (self.box_select.take(), pointer)
            && a.distance(b) > 3.0
        {
            let remove = ui.input(|k| k.modifiers.command);
            self.hole_box_pick(rect, a, b, remove);
        }
        // Corner Round / Corner Chamfer: a box from empty space takes every
        // corner edge in it (window / crossing; Ctrl takes them out).
        if response.drag_started_by(PointerButton::Primary)
            && self.manip_drag.is_none()
            && in_sketch.is_none()
            && on_cube.is_none()
            && self.mouse == MousePreset::Inventor
            && self.sm_box_wanted()
            && !ui.input(|i| i.key_down(Key::F2) || i.key_down(Key::F3) || i.key_down(Key::F4))
        {
            self.box_select = ui.input(|i| i.pointer.press_origin());
        }
        if response.drag_stopped()
            && self.sm.draft.is_some()
            && let (Some(a), Some(b)) = (self.box_select.take(), pointer)
            && a.distance(b) > 3.0
        {
            let remove = ui.input(|k| k.modifiers.command);
            self.sm_box_pick(rect, a, b, remove);
        }
        if response.drag_started_by(PointerButton::Primary) && self.manip_drag.is_none() {
            self.history.break_coalescing();
            // egui reports the drag only after the pointer has travelled a
            // few pixels, so pick the point where the button went *down*.
            let press = ui.input(|i| i.pointer.press_origin());
            self.dragging = None;
            self.arc_drag = None;
            self.dragging_dim = None;
            // Text of a dimension under the press: drag the text, not geometry.
            if let (Some(i), Some(p), true) = (in_sketch, press, self.show_labels) {
                let sk = &self.part().sketches[i].sketch;
                self.dragging_dim =
                    overlay::label_layout(ui.painter(), &self.camera, rect, sk, self.dim_display)
                        .into_iter()
                        .rev()
                        .find(|l| {
                            l.rect.contains(p)
                                && sk
                                    .constraint(l.constraint)
                                    .is_some_and(crate::sketch::Constraint::is_dimension)
                        })
                        .map(|l| l.constraint);
            }
            if let (Some(i), Some(p), None, None) =
                (in_sketch, press, self.dragging_dim, &self.pattern_drag)
            {
                let sk = &self.part().sketches[i].sketch;
                match self.tools.tool {
                    Tool::Select if self.spline_grip_at(i, rect, p).is_some() => {
                        self.handle_drag = self.spline_grip_at(i, rect, p);
                    }
                    Tool::Select => {
                        let point =
                            overlay::pick_point(&self.camera, rect, sk, p, overlay::POINT_SNAP_PX);
                        // Not on a point: drag the whole curve under the press.
                        let curve = match point {
                            None => overlay::pick_entity(
                                &self.camera,
                                rect,
                                sk,
                                p,
                                overlay::CURVE_SNAP_PX,
                            )
                            .zip(self.camera.ray_plane(p, rect, &sk.plane))
                            .map(|((e, _), w)| (e, sk.plane.project(&w))),
                            Some(_) => None,
                        };
                        // Empty space: box selection (Inventor mouse).
                        if point.is_none() && curve.is_none() && self.mouse == MousePreset::Inventor
                        {
                            self.box_select = Some(p);
                        }
                        self.dragging = point;
                        self.dragging_entity = curve;
                    }
                    // Line tool: drag from a curve end → tangent/perpendicular arc.
                    Tool::Line => {
                        if let Some(q) = overlay::pick_any_point(
                            &self.camera,
                            rect,
                            sk,
                            p,
                            overlay::POINT_SNAP_PX,
                        ) && sk.entities().any(|(_, e)| {
                            (e.is_line() || e.is_circular()) && e.endpoints().contains(&q)
                        }) {
                            let start = sk.point(q).map_or(Point2::origin(), |x| x.position);
                            self.tools.set_tool(Tool::Line); // the drag replaces the click chain
                            self.arc_drag = Some((q, start, None));
                        }
                    }
                    _ => {}
                }
            }
        }
        if let (Some((q, start, dir)), Some(pick)) = (self.arc_drag, cursor_pick)
            && dir.is_none()
        {
            let d = pick.pos - start;
            if d.norm() > 1e-6 && response.drag_delta() != egui::Vec2::ZERO {
                let travelled = ui
                    .input(|i| i.pointer.press_origin())
                    .zip(pointer)
                    .map_or(0.0, |(a, b)| a.distance(b));
                if travelled > 10.0 {
                    self.arc_drag = Some((q, start, Some(d)));
                }
            }
        }
        if response.drag_stopped()
            && let (Some(a), Some(b), Some(i)) = (self.box_select.take(), pointer, in_sketch)
        {
            let (add, toggle) = ui.input(|k| (k.modifiers.shift, k.modifiers.command));
            let hit = self.box_hits(i, rect, a, b);
            let points = self.box_points(i, rect, a, b);
            if !add && !toggle {
                self.tools.selected_points.clear();
            }
            let sel = &mut self.tools.selected_points;
            for p in points {
                match sel.iter().position(|&x| x == p) {
                    Some(k) if toggle => {
                        sel.remove(k);
                    }
                    Some(_) => {}
                    None => sel.push(p),
                }
            }
            let sel = &mut self.tools.selected;
            if !add && !toggle {
                sel.clear();
                self.tools.selected_constraints.clear();
            }
            for e in hit {
                match sel.iter().position(|&x| x == e) {
                    Some(k) if toggle => {
                        sel.remove(k);
                    }
                    Some(_) => {}
                    None => sel.push(e),
                }
            }
        }
        if response.drag_stopped() {
            self.handle_drag = None;
            self.box_select = None;
            if let (Some((q, _, Some(dir))), Some(pick)) = (self.arc_drag.take(), cursor_pick) {
                let to = pick.pos;
                self.tool_op(|t, ps| t.arc_drag(ps, q, dir, to));
            }
            if let (Some(id), Some(p)) = (self.dragging, pointer) {
                self.attach_dropped_point(id, p, rect);
            }
            self.dragging = None;
            self.dragging_entity = None;
            self.dragging_dim = None;
            self.arc_drag = None;
            self.history.break_coalescing();
        }

        // --- spline handle drag: H = 3 (cursor − end point) ---
        if let (Some((e, k)), Some(i)) = (self.handle_drag, in_sketch)
            && response.dragged_by(PointerButton::Primary)
            && let Some(cursor) = response.interact_pointer_pos()
        {
            let plane = self.part().sketches[i].sketch.plane.clone();
            if let Some(w) = self.camera.ray_plane(cursor, rect, &plane) {
                self.checkpoint("Spline Handle");
                let _ = self.part_mut().sketches[i]
                    .sketch
                    .set_spline_handle_grip_at(e, k, plane.project(&w));
                self.solve();
            }
        }

        // --- navigation ---
        let delta = response.drag_delta();
        let (shift, f2, f3, f4) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.key_down(Key::F2),
                i.key_down(Key::F3),
                i.key_down(Key::F4),
            )
        });
        let left = response.dragged_by(PointerButton::Primary);
        let middle = response.dragged_by(PointerButton::Middle);
        let right = response.dragged_by(PointerButton::Secondary);
        enum Nav {
            None,
            Orbit,
            Pan,
            Zoom,
        }
        let nav = match self.mouse {
            // A drag on the ViewCube orbits by itself.
            _ if cube_drag => Nav::None,
            // Function keys take priority over point dragging, as in Inventor.
            MousePreset::Inventor if left && f4 => Nav::Orbit,
            MousePreset::Inventor if left && f2 => Nav::Pan,
            MousePreset::Inventor if left && f3 => Nav::Zoom,
            MousePreset::Inventor if middle && shift => Nav::Orbit,
            MousePreset::Inventor if middle => Nav::Pan,
            MousePreset::Classic
                if left
                    && self.dragging.is_none()
                    && self.manip_drag.is_none()
                    && self.pattern_drag.is_none() =>
            {
                Nav::Orbit
            }
            // Shift + right button opens the selection menu, never a pan.
            MousePreset::Classic if (right && !self.shift_rmb) || middle => Nav::Pan,
            _ => Nav::None,
        };
        if !matches!(nav, Nav::Orbit) {
            self.nav_orbit_end();
        }
        self.nav_dragging = !matches!(nav, Nav::None);
        match nav {
            Nav::Orbit => {
                let press = ui.input(|i| i.pointer.press_origin());
                self.nav_orbit(delta, rect, press);
            }
            Nav::Pan => self.camera.pan(delta.x, delta.y, rect.height()),
            Nav::Zoom => self.camera.zoom(-delta.y * 3.0),
            Nav::None if self.dragging_dim.is_some() && left => {
                if let (Some(c), Some(i), Some(cursor)) = (
                    self.dragging_dim,
                    self.editing,
                    response.interact_pointer_pos(),
                ) {
                    let plane = self.part().sketches[i].sketch.plane.clone();
                    if let Some(w) = self.camera.ray_plane(cursor, rect, &plane) {
                        let at = plane.project(&w);
                        self.checkpoint("Move Dimension");
                        self.part_mut().sketches[i]
                            .sketch
                            .set_dimension_label(c, Some(at));
                    }
                }
            }
            Nav::None if self.dragging_entity.is_some() && left => {
                if let (Some((e, last)), Some(i), Some(cursor)) = (
                    self.dragging_entity,
                    self.editing,
                    response.interact_pointer_pos(),
                ) {
                    let sk = &self.part().sketches[i].sketch;
                    let plane = sk.plane.clone();
                    let pts = sk.points_of(&[e]);
                    if let Some(w) = self.camera.ray_plane(cursor, rect, &plane) {
                        let now = plane.project(&w);
                        self.drag_points(&pts, now - last);
                        self.dragging_entity = Some((e, now));
                    }
                }
            }
            Nav::None => {
                if let (Some(id), Some(i)) = (self.dragging, self.editing)
                    && left
                    && let Some(cursor) = response.interact_pointer_pos()
                {
                    let plane = self.part().sketches[i].sketch.plane.clone();
                    if let Some(world) = self.camera.ray_plane(cursor, rect, &plane) {
                        self.drag_point(id, plane.project(&world));
                    }
                }
            }
        }
        self.draw_orbit_pivot(ui.ctx(), rect);
        if response.hovered() && !(self.select_other.is_some() && ui.input(|i| i.modifiers.shift)) {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.nav_zoom(scroll, nav_pointer, rect);
            }
        }
        if response.double_clicked_by(PointerButton::Middle)
            || (self.mouse == MousePreset::Classic && response.double_clicked())
        {
            self.fit_view();
        }

        // --- 3D ---
        let painter = ui.painter_at(rect);
        self.render_view(ui, frame, rect, &painter);
        self.ff_draw(&painter, rect, pointer);

        // --- overlays ---
        let hovered_work = match (&plane_hover, &body_hover) {
            (Some(PlaneRef::Work(id)), _)
            | (_, Some(combine_split::BodyPick::Plane(PlaneRef::Work(id)))) => Some(id.as_str()),
            _ => None,
        };
        let hovered_work = hovered_work
            .map(str::to_owned)
            .or_else(|| match (idle, pointer) {
                (true, Some(p)) => self.work_feature_under(p, rect),
                _ => None,
            });
        // Inputs of an open command first, the work features (and the
        // preview) on top of them.
        if let Some(d) = &self.work_draft {
            overlay::draw_origin_planes(
                &painter,
                &self.camera,
                rect,
                self.origin_plane_half(),
                None,
            );
            for input in &d.picks {
                self.draw_wp_input(
                    &painter,
                    rect,
                    input,
                    crate::gui::theme::canvas().selected_edge,
                );
            }
            if let Some(h) = &wp_hover {
                self.draw_wp_input(&painter, rect, h, crate::gui::theme::hover_edge());
            }
        }
        self.draw_work_features(&painter, rect, hovered_work.as_deref());
        self.draw_blend_edges(
            &painter,
            rect,
            blend_hover,
            blend_face_hover.as_ref().map(|(n, _)| n.as_str()),
        );
        self.draw_blend_corners(&painter, rect, corner_hover.as_deref());
        if picking {
            let hovered_origin = match &plane_hover {
                Some(PlaneRef::Origin(p)) => Some(*p),
                _ => None,
            };
            overlay::draw_origin_planes(
                &painter,
                &self.camera,
                rect,
                self.origin_plane_half(),
                hovered_origin,
            );
            if let Some(PlaneRef::Face(name)) = &plane_hover {
                let body = &self.part().body;
                if let Some(mesh) = body
                    .find_face(name)
                    .and_then(|f| body.face_mesh(f, &TessellationOptions::default()).ok())
                {
                    overlay::draw_face_highlight(&painter, &self.camera, rect, &mesh);
                }
            }
            if let Some(PlaneRef::Context(_)) = &plane_hover
                && let Some(mesh) = self.context_hover_mesh()
            {
                overlay::draw_face_highlight(&painter, &self.camera, rect, &mesh);
            }
            // Rule 24: the standard planes one click away, at the view's top left.
            let mut chosen = None;
            egui::Area::new(egui::Id::new("quick_sketch_plane"))
                .fixed_pos(rect.left_top() + egui::vec2(10.0, 10.0))
                .order(egui::Order::Foreground)
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Plane:");
                            chosen = command_ui::quick_planes(ui);
                        });
                    });
                });
            if let Some(p) = chosen {
                self.plane_picked(p);
            }
        }
        // Extent To: another component's face under the cursor.
        if self.target_pick.is_some()
            && let Some(p) = pointer
            && let Some((_, hover)) = self.context_target_under(p, rect)
            && let Some(mesh) = self.context_mesh(hover)
        {
            overlay::draw_face_highlight(&painter, &self.camera, rect, &mesh);
        }
        // Split's tool selector: the origin planes are shown while it takes
        // planes (Inventor shows them for the pick), the hovered one lit;
        // also always while View → Object Visibility shows them.
        // Rule 24: the same for every open command whose active selector takes
        // planes (`plane_selector_open`); a planned panel's origin pick stays lit.
        if !picking
            && self.work_draft.is_none()
            && (self.obj_vis.origin_planes || self.plane_selector_open())
        {
            let hovered_origin = match &body_hover {
                Some(combine_split::BodyPick::Plane(PlaneRef::Origin(p))) => Some(*p),
                _ => self.planned_origin_pick(),
            };
            overlay::draw_origin_planes(
                &painter,
                &self.camera,
                rect,
                self.origin_plane_half(),
                hovered_origin,
            );
        }
        // Trim's preview (cleared once its panel is closed).
        self.update_trim_preview(pointer.filter(|_| on_cube.is_none()).map(|p| (p, rect)));
        // Selected and prehighlighted faces, the name next to the cursor.
        {
            let hover_item = match (idle, pointer) {
                (true, Some(p)) if self.select.prehighlight => other_hover
                    .clone()
                    .or_else(|| self.sel_item_at(p, rect, edge_hover, face_hover.as_deref())),
                _ => None,
            };
            self.draw_selection(&painter, rect, hover_item.as_ref());
            // Shell: its faces to remove, and the face under the cursor.
            let cmd_faces = if self.shell_draft.is_some() {
                Some(self.shell_faces())
            } else if self.draft_draft.is_some() {
                Some(self.draft_faces())
            } else if body_cmd {
                Some(self.body_cmd_faces())
            } else if self.pattern_draft.is_some() {
                Some(self.pattern_faces())
            } else if self.sketch3d.is_some() {
                // The 3D sketch's face picks (Project to Surface, the first
                // input of Intersection Curve) stay lit (rule 23).
                Some(self.sk3_picked_faces())
            } else if let Some(d) = &self.thread_draft {
                let body = &self.part().body;
                Some(
                    d.face
                        .iter()
                        .chain(&d.more)
                        .filter_map(|r| {
                            crate::part::shell::face_near(body, &r.face, Point3::from(r.hint))
                        })
                        .collect(),
                )
            } else if let Some(d) = &self.hole_draft {
                let body = &self.part().body;
                Some(d.face.iter().filter_map(|n| body.find_face(n)).collect())
            } else if let Some(d) = &self.delete_draft {
                // Delete Face: the picked faces tinted in the selector's colour,
                // the one under the cursor lit (rule 23), never the result's edges.
                let body = &self.part().body;
                Some(
                    d.def
                        .faces
                        .iter()
                        .filter_map(|r| {
                            crate::part::shell::face_near(body, &r.face, Point3::from(r.hint))
                        })
                        .collect(),
                )
            } else if let Some(d) = &self.thicken_draft {
                // Thicken: its faces stay lit, the one under the cursor too.
                let body = &self.part().body;
                Some(
                    d.def
                        .faces
                        .iter()
                        .filter_map(|r| {
                            crate::part::shell::face_near(body, &r.face, Point3::from(r.hint))
                        })
                        .collect(),
                )
            } else {
                None
            };
            let (want_sel, want_hover) = match cmd_faces {
                Some(faces) => {
                    let body = &self.part().body;
                    let name = |f| body.face(f).and_then(|x| x.name.clone());
                    let plane_face = match draft_plane.as_ref().or(pat_plane.as_ref()) {
                        Some(PlaneRef::Face(n)) => Some(n.clone()),
                        _ => None,
                    };
                    (
                        faces
                            .into_iter()
                            .filter_map(|f| name(f).map(select::SelItem::Face))
                            .collect(),
                        shell_hover
                            .map(|(f, _)| f)
                            .or(pat_face)
                            .and_then(name)
                            .or(plane_face)
                            .or_else(|| {
                                self.sk3_hover_face(pointer.filter(|_| on_cube.is_none()), rect)
                                    .and_then(name)
                            })
                            .map(select::SelItem::Face)
                            .or_else(|| self.body_cmd_hover_item(body_hover.as_ref())),
                    )
                }
                // A planned panel (the surface commands, Copy Object): its picks, and what
                // a click would take.
                None if self.part_planned.is_some() => {
                    let hover = match (pointer, on_cube) {
                        (Some(p), None) => self.part_planned_item_at(p, rect),
                        _ => None,
                    };
                    let mut picked = self.part_planned_items();
                    // Trim's preview shows the surface being cut itself (its removed side red):
                    // its own highlight would cover it.
                    let hover = if self.trim_preview.is_some() {
                        let cut: Vec<select::SelItem> = self
                            .part_planned
                            .as_ref()
                            .map(|d| {
                                d.items_of("remove")
                                    .iter()
                                    .map(|(x, _)| x.clone())
                                    .collect()
                            })
                            .unwrap_or_default();
                        picked.retain(|x| !cut.contains(x));
                        let removing = self
                            .part_planned
                            .as_ref()
                            .and_then(|d| d.flow().current().map(|s| s.key))
                            == Some("remove");
                        hover.filter(|_| !removing)
                    } else {
                        hover
                    };
                    self.draw_planned_picks(&painter, rect, pointer, &picked, hover.as_ref());
                    (picked, hover)
                }
                None => (
                    self.sel.clone(),
                    hover_item.or_else(|| self.browser_hover.clone().map(select::SelItem::Feature)),
                ),
            };
            if let Some(e) = pat_edge.filter(|_| draft_edge.is_none()) {
                let opts = TessellationOptions::default();
                if let Ok(pts) = self.part().body.sample_edge(e, &opts) {
                    self.draw_visible_polyline(
                        &painter,
                        rect,
                        &pts,
                        egui::Stroke::new(4.0, crate::gui::theme::hover_edge()),
                    );
                }
            }
            self.draw_draft_overlay(&painter, rect, draft_hover.as_ref());
            self.draw_command_hint(&painter, rect, pointer);
            self.draw_cursor_value(ui.ctx(), &painter, rect, pointer);
            self.draw_split_arrow(&painter, rect);
            self.draw_pattern_refs(&painter, rect);
            self.sk3_draw_plane(&painter, rect, pointer.filter(|_| on_cube.is_none()));
            self.sk3_draw_triad(&painter, rect, pointer.filter(|_| on_cube.is_none()));
            self.direct_triad_draw(&painter, rect, pointer.filter(|_| on_cube.is_none()));
            self.direct_glyphs_draw(&painter, rect, pointer.filter(|_| on_cube.is_none()));
            self.sk3_draw_align_hover(&painter, rect, pointer.filter(|_| on_cube.is_none()));
            self.draw_sketches3d(&painter, rect, pointer);
            self.sk3_draw_view(&painter, rect, pointer);
            self.sk3_view_boxes(ui.ctx(), rect);
            if self.sketch3d.is_some() {
                self.sk3_other_ui(ui, rect, pointer.filter(|_| on_cube.is_none()));
                self.sk3_other_draw(&painter, rect);
                self.sk3_insert_draw(&painter, rect);
            }
            let want_hover = want_hover.filter(|_| self.select.prehighlight);
            if self.scene_sel.0 != want_sel || self.scene_sel.1 != want_hover {
                self.scene_sel = (want_sel, want_hover);
                // Only the overlay: the part itself did not change.
                self.overlay_dirty = true;
            }
            self.draw_holes_and_threads(&painter, rect);
            self.hole_dim_windows(ui.ctx(), rect);
            self.draw_measure(&painter, rect);
            self.draw_measure_pick(&painter, rect);
            self.sweep_loft_view(
                &painter,
                rect,
                pointer.filter(|_| on_cube.is_none()),
                response.clicked_by(PointerButton::Primary),
            );
            self.coil_rib_view(
                &painter,
                rect,
                pointer.filter(|_| on_cube.is_none()),
                response.clicked_by(PointerButton::Primary),
            );
            if let Some(hole::HolePick::Circle(r)) = &hole_hover
                && let Some(e) = self.part().body.edges().map(|(e, _)| e).find(|&e| {
                    crate::part::blend::edge_ref(&self.part().body, e).as_ref() == Some(r)
                })
                && let Ok(pts) = self
                    .part()
                    .body
                    .sample_edge(e, &TessellationOptions::default())
            {
                self.draw_visible_polyline(
                    &painter,
                    rect,
                    &pts,
                    egui::Stroke::new(4.0, crate::gui::theme::hover_edge()),
                );
            }
            let preview = if self.shell_draft.is_some() {
                Some(self.shell_preview())
            } else if self.draft_draft.is_some() {
                Some(self.draft_preview())
            } else if self.thicken_draft.is_some() {
                Some(self.thicken_preview())
            } else if self.move_draft.is_some() {
                Some(self.move_bodies_preview())
            } else if body_cmd {
                Some(self.body_cmd_preview())
            } else if self.pattern_draft.is_some() {
                Some(self.pattern_preview())
            } else if self.hole_draft.is_some() {
                Some(self.hole_preview())
            } else if self.thread_draft.is_some() {
                Some(self.thread_preview())
            } else if self
                .part_planned
                .as_ref()
                .is_some_and(|d| plastic::is_plastic(d) || direct_edit::is_direct(d))
            {
                Some(self.plastic_preview())
            } else {
                None
            };
            if let Some(Ok(edges)) = preview {
                // The scheme's highlight: the blue preview colour is the colour of the first selector's picks.
                let stroke = egui::Stroke::new(2.0, theme::canvas().highlight);
                for e in edges {
                    let pts: Vec<_> = e
                        .iter()
                        .filter_map(|p| self.camera.project(p, rect))
                        .collect();
                    painter.add(egui::Shape::line(pts, stroke));
                }
            }
            let tip = match (&face_hover, edge_hover) {
                (_, Some(e)) => Some(self.edge_description(e)),
                (Some(name), None) => Some(self.face_description(name)),
                _ => None,
            };
            if let (Some(text), Some(p)) = (tip, pointer)
                && self.dragging.is_none()
                && self.select_other.is_none()
            {
                let font = egui::FontId::proportional(12.0);
                let galley = painter.layout_no_wrap(text, font, Color32::from_gray(30));
                let r = egui::Rect::from_min_size(
                    p + egui::vec2(16.0, 18.0),
                    galley.size() + egui::vec2(10.0, 4.0),
                );
                painter.rect_filled(r, 3.0, Color32::from_rgba_unmultiplied(255, 255, 230, 235));
                painter.rect_stroke(
                    r,
                    3.0,
                    egui::Stroke::new(1.0, Color32::from_gray(150)),
                    egui::StrokeKind::Inside,
                );
                painter.galley(r.min + egui::vec2(5.0, 2.0), galley, Color32::from_gray(30));
            }
        }
        if self.face_sel.is_some() {
            self.face_toolbar(ui, rect);
        }
        if self.edge_sel.is_some() {
            self.edge_toolbar(ui, rect);
        }
        self.draw_project_hover(&painter, rect, pointer);
        self.draw_auto_project_hover(&painter, rect, pointer);
        // The References row under the pointer: its geometry lights up.
        if let Some((si, pts)) = self.ref_hover.take()
            && let Some(ps) = self.part().sketches.get(si)
        {
            let col = Color32::from_rgb(230, 120, 20);
            let screen: Vec<_> = pts
                .iter()
                .filter_map(|&p| ps.sketch.point(p))
                .filter_map(|q| {
                    self.camera
                        .project(&ps.sketch.plane.point_at(q.position.x, q.position.y), rect)
                })
                .collect();
            if let [a, b] = screen[..] {
                painter.line_segment([a, b], egui::Stroke::new(4.0, col));
            }
            for s in screen {
                painter.circle_stroke(s, 7.0, egui::Stroke::new(2.0, col));
            }
        }
        if let Some(i) = self.editing {
            let plane = self.part().sketches[i].sketch.plane.clone();
            let [x, y, z] = self.box_size();
            let o = &self.sketch_opts;
            overlay::draw_sketch_frame(
                &painter,
                &self.camera,
                rect,
                &plane,
                x.max(y).max(z) * 0.75,
                (o.show_grid, o.show_axes, o.show_triad),
            );
        }
        for (i, ps) in self.part().sketches.iter().enumerate() {
            let profile_sketch = self.extrude.as_ref().is_some_and(|d| d.sketch == i)
                || self.show_dims.as_ref().is_some_and(|s| s.sketch == Some(i));
            // Sketches below the End of Part are rolled back: not drawn.
            let shown =
                (ps.visible || self.hidden_sketches_shown()) && !self.part().sketch_rolled_back(i);
            // Project Geometry: earlier sketches are pickable, hidden ones too.
            let source = self.project_geometry
                && self
                    .editing
                    .is_some_and(|t| self.project_sources(t).contains(&i));
            if !shown && self.editing != Some(i) && !profile_sketch && !source {
                continue;
            }
            let active = self.editing == Some(i);
            let style =
                overlay::SketchStyle {
                    dim_display: self.dim_display,
                    fully_color: theme::canvas().sketch_full,
                    fully: if active {
                        self.dof
                            .as_ref()
                            .map(|d| d.fully_constrained.clone())
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    },
                    dof: if active && self.show_dof {
                        self.dof.clone()
                    } else {
                        None
                    },
                    hovered_constraint: if active {
                        label_hit.or(self.list_hover)
                    } else {
                        None
                    },
                    selected_constraints: if active {
                        self.tools.selected_constraints.clone()
                    } else {
                        Vec::new()
                    },
                    color: if active {
                        self.sketch_view_color()
                    } else if source && !shown {
                        Self::project_source_color()
                    } else {
                        Color32::from_gray(110)
                    },
                    reference: if active {
                        overlay::reference_color()
                    } else {
                        Color32::from_gray(140)
                    },
                    show_labels: (active || (profile_sketch && self.editing.is_none()))
                        && self.show_labels,
                    selected_points: if active {
                        self.tools.selected_points.clone()
                    } else {
                        Vec::new()
                    },
                    highlighted: if active {
                        self.dragging.or(hovered)
                    } else {
                        None
                    },
                    selected: if active {
                        // Hovering a pattern element lights up the whole pattern.
                        let pattern: Vec<EntityId> = hovered_entity
                            .and_then(|e| ps.sketch.pattern_containing(e))
                            .and_then(|(id, _)| ps.sketch.pattern(id))
                            .map(|p| p.all_entities().collect())
                            .unwrap_or_default();
                        self.tools
                            .selected
                            .iter()
                            .copied()
                            // Trim marks only the piece that goes (its preview).
                            .chain(hovered_entity.filter(|_| {
                                self.tools.tool != Tool::Trim && self.select.prehighlight
                            }))
                            .chain(pattern)
                            .collect()
                    } else {
                        Vec::new()
                    },
                };
            if active {
                let regions = self.sketch_regions(&ps.sketch);
                overlay::draw_regions(
                    &painter,
                    &self.camera,
                    rect,
                    &ps.sketch,
                    &regions,
                    overlay::region_fill(),
                );
            }
            if profile_sketch && let Some(d) = &self.extrude {
                let regions = self.sketch_regions(&ps.sketch);
                for r in &regions {
                    let chosen = d
                        .def
                        .profiles()
                        .iter()
                        .any(|p| p.resolve(&regions).is_some_and(|x| x == r));
                    let fill = if chosen {
                        overlay::profile_chosen()
                    } else {
                        overlay::profile_fill()
                    };
                    overlay::draw_regions(
                        &painter,
                        &self.camera,
                        rect,
                        &ps.sketch,
                        std::slice::from_ref(r),
                        fill,
                    );
                }
            }
            overlay::draw_sketch(&painter, &self.camera, rect, ps, &style);
        }
        self.text_take_click();
        self.text_preview(&painter, rect);
        self.insert_dxf_preview(&painter, rect);
        self.sketch_doctor_overlay(&painter, rect);
        // A double click on a text edits it (spec 1.11).
        if self.tools.tool == Tool::Select
            && self.text_draft.is_none()
            && response.double_clicked_by(PointerButton::Primary)
            && let Some(p) = response.interact_pointer_pos()
            && let Some(line) = self.text_under(p, rect)
        {
            self.text_edit(line);
        }
        self.draw_primitive_preview(&painter, rect, ui.input(|i| i.pointer.hover_pos()));
        // Revolve: the chosen axis, extended past the profile.
        if let Some(d) = &self.extrude
            && d.axis_set
            && let DraftDef::Revolve(r) = &d.def
            && let Some(ps) = self.part().sketches.get(d.sketch)
            && let Ok(ax) =
                crate::part::revolve::resolve_axis_in(&r.axis, &ps.sketch, &self.part().work)
        {
            let dir = ax.dir.normalize();
            let reach = self.camera.distance * 0.6;
            let ends = [ax.origin - dir * reach, ax.origin + dir * reach].map(|p| {
                self.camera
                    .project(&ps.sketch.plane.point_at(p.x, p.y), rect)
            });
            if let [Some(a), Some(b)] = ends {
                let stroke = egui::Stroke::new(2.5, Color32::from_rgb(40, 160, 60));
                painter.extend(egui::Shape::dashed_line(&[a, b], stroke, 12.0, 6.0));
            }
        }
        // Extrude preview: the edges of the solid-to-be.
        if self.extrude.is_some()
            && let Ok(edges) = self.extrude_preview()
        {
            let stroke = egui::Stroke::new(2.0, Color32::from_rgb(230, 120, 20));
            for e in edges {
                let pts: Vec<egui::Pos2> = e
                    .iter()
                    .filter_map(|p| self.camera.project(p, rect))
                    .collect();
                painter.add(egui::Shape::line(pts, stroke));
            }
        }
        // Box selection: window (left → right, solid blue) selects what is
        // fully inside, crossing (right → left, dashed green) also what it
        // crosses (Inventor, SolidWorks, Fusion).
        if let (Some(a), Some(b)) = (self.box_select, pointer) {
            let r = egui::Rect::from_two_pos(a, b);
            let window = self.select.box_mode.is_window(a.x, b.x);
            let (fill, col) = if window {
                (
                    Color32::from_rgba_unmultiplied(60, 120, 230, 30),
                    Color32::from_rgb(40, 100, 220),
                )
            } else {
                (
                    Color32::from_rgba_unmultiplied(60, 200, 90, 30),
                    Color32::from_rgb(30, 150, 60),
                )
            };
            painter.rect_filled(r, 0.0, fill);
            let c = [
                r.left_top(),
                r.right_top(),
                r.right_bottom(),
                r.left_bottom(),
                r.left_top(),
            ];
            if window {
                painter.add(egui::Shape::line(c.to_vec(), egui::Stroke::new(1.2, col)));
            } else {
                painter.extend(egui::Shape::dashed_line(
                    &c,
                    egui::Stroke::new(1.2, col),
                    6.0,
                    4.0,
                ));
            }
        }
        // Interpolation-spline end handles and curvature combs.
        if let Some(i) = in_sketch {
            let sk = &self.part().sketches[i].sketch;
            let to_s = |q: Point2| self.camera.project(&sk.plane.point_at(q.x, q.y), rect);
            for g in self.spline_grips(i) {
                let (Some(a), Some(b), Some(c)) =
                    (to_s(g.base - (g.grip - g.base)), to_s(g.base), to_s(g.grip))
                else {
                    continue;
                };
                let col = if g.set {
                    Color32::from_rgb(230, 120, 20)
                } else {
                    Color32::from_rgb(140, 150, 170)
                };
                painter.line_segment([a, c], egui::Stroke::new(1.5, col));
                let _ = b;
                painter.rect_filled(
                    egui::Rect::from_center_size(c, egui::vec2(8.0, 8.0)),
                    1.0,
                    col,
                );
            }
            // Comb teeth about 40 px at the most.
            let mm_per_px = 2.0 * self.camera.distance * (self.camera.fov_y / 2.0).tan()
                / rect.height().max(1.0) as f64;
            for &e in &self.combs {
                if sk.entity(e).is_none() {
                    continue;
                }
                let raw = sk.curvature_comb(e, 80, 1.0);
                let longest = raw
                    .iter()
                    .map(|(a, b)| (b - a).norm())
                    .fold(1e-12, f64::max);
                let s = 40.0 * mm_per_px / longest;
                let col = Color32::from_rgb(200, 60, 160);
                let mut tips = Vec::new();
                for (a, b) in raw {
                    let tip = a + (b - a) * s;
                    if let (Some(pa), Some(pt)) = (to_s(a), to_s(tip)) {
                        painter.line_segment([pa, pt], egui::Stroke::new(1.0, col));
                        tips.push(pt);
                    }
                }
                painter.add(egui::Shape::line(tips, egui::Stroke::new(1.2, col)));
            }
        }
        // Dynamic Input fields next to the cursor (Tab moves between them).
        let fields = self.hud_fields();
        if let (Some(i), Some(pick), false) = (in_sketch, self.last_pick, fields.is_empty()) {
            let sk = &self.part().sketches[i].sketch;
            if let Some(at) = self
                .camera
                .project(&sk.plane.point_at(pick.pos.x, pick.pos.y), rect)
            {
                let live = self.hud_live(&pick);
                let font = egui::FontId::proportional(12.0);
                let mut y = at.y + 18.0;
                for (k, name) in fields.iter().enumerate() {
                    let focus = k == self.hud.focus;
                    let unit = if name.starts_with("Angle") {
                        "°"
                    } else {
                        " mm"
                    };
                    let (value, locked) = if focus && !self.hud.text.is_empty() {
                        (format!("{}|", self.hud.text), false)
                    } else if let Some(v) = self.hud.vals[k] {
                        (format!("{v:.2}{unit}"), true)
                    } else {
                        (format!("{:.2}{unit}", live[k]), false)
                    };
                    let text = format!("{name}: {value}");
                    let galley = painter.layout_no_wrap(text, font.clone(), Color32::BLACK);
                    let r = egui::Rect::from_min_size(
                        egui::pos2(at.x + 18.0, y),
                        galley.size() + egui::vec2(10.0, 4.0),
                    );
                    let fill = if locked {
                        Color32::from_rgb(255, 236, 200)
                    } else {
                        Color32::from_rgb(255, 255, 255)
                    };
                    painter.rect_filled(r, 2.0, fill);
                    let border = if focus {
                        egui::Stroke::new(1.5, Color32::from_rgb(30, 110, 220))
                    } else {
                        egui::Stroke::new(1.0, Color32::from_gray(150))
                    };
                    painter.rect_stroke(r, 2.0, border, egui::StrokeKind::Inside);
                    painter.galley(r.min + egui::vec2(5.0, 2.0), galley, Color32::BLACK);
                    y += r.height() + 3.0;
                }
            }
        }
        // Pattern counts as badges at the last element (SolidWorks' "Display
        // instance count").
        if let Some(i) = in_sketch {
            let sk = &self.part().sketches[i].sketch;
            for (_, p) in sk.patterns() {
                let Some(last) = p.instances.last() else {
                    continue;
                };
                let pts: Vec<_> = last
                    .entities
                    .iter()
                    .flat_map(|&e| overlay::polyline(sk, e))
                    .collect();
                if pts.is_empty() {
                    continue;
                }
                let (mut lo, mut hi) = (pts[0], pts[0]);
                for q in &pts {
                    lo = lo.inf(q);
                    hi = hi.sup(q);
                }
                let text = match p.kind {
                    crate::sketch::PatternKind::Rectangular { dir1, dir2 } => match dir2 {
                        Some(d) if d.count > 1 => format!("x{} x {}", dir1.count, d.count),
                        _ => format!("x{}", dir1.count),
                    },
                    _ => format!("x{}", p.instances.len() + 1),
                };
                if let Some(s) = self.camera.project(&sk.plane.point_at(hi.x, hi.y), rect) {
                    let galley = painter.layout_no_wrap(
                        text,
                        egui::FontId::proportional(11.0),
                        Color32::from_rgb(30, 60, 140),
                    );
                    let at = s + egui::vec2(4.0, -galley.size().y - 2.0);
                    painter.rect_filled(
                        egui::Rect::from_min_size(at, galley.size()).expand(2.0),
                        3.0,
                        Color32::from_rgb(225, 235, 255),
                    );
                    painter.galley(at, galley, Color32::from_rgb(30, 60, 140));
                }
            }
        }
        // Edit Pattern previews with the Select tool active, wherever the cursor is.
        if let Some(i) = in_sketch
            && self.tools.pattern_active()
        {
            let ps = &self.part().sketches[i];
            // The dialog draws its own preview; Edit Pattern's is drawn here.
            if self.tools.edit_pattern.is_some() {
                let none = Pick {
                    pos: crate::sketch::Point2::origin(),
                    snap: Snap::None,
                    infer: None,
                    align: Align::default(),
                };
                let preview = self.tools.preview(ps, &none);
                overlay::draw_preview(&painter, &self.camera, rect, &ps.sketch, &preview);
            }
            // Drag handles: spacing / angle and count.
            let hs = self.tools.pattern_handles(&ps.sketch);
            let hot =
                self.pattern_drag.as_ref().map(|(g, _)| *g).or_else(|| {
                    pointer.and_then(|p| self.pattern_handle_at(&hs, &ps.sketch, rect, p))
                });
            let to_screen = |q: crate::sketch::Point2| {
                self.camera
                    .project(&ps.sketch.plane.point_at(q.x, q.y), rect)
            };
            for h in &hs {
                let (Some(a), Some(b)) = (to_screen(h.from), to_screen(h.pos)) else {
                    continue;
                };
                let lit = hot == Some(h.grip);
                let col = if lit {
                    Color32::from_rgb(255, 150, 30)
                } else {
                    Color32::from_rgb(40, 120, 230)
                };
                painter.add(egui::Shape::dashed_line(
                    &[a, b],
                    egui::Stroke::new(1.5, col),
                    6.0,
                    4.0,
                ));
                match h.grip {
                    sketch_tools::PatGrip::Spacing(_) => {
                        let d = (b - a).normalized();
                        let n = egui::vec2(-d.y, d.x);
                        painter.add(egui::Shape::convex_polygon(
                            vec![b + d * 9.0, b - d * 2.0 + n * 5.5, b - d * 2.0 - n * 5.5],
                            col,
                            egui::Stroke::new(1.0, Color32::WHITE),
                        ));
                    }
                    sketch_tools::PatGrip::Angle => {
                        painter.circle(b, 6.0, col, egui::Stroke::new(1.5, Color32::WHITE));
                    }
                    sketch_tools::PatGrip::Count(_) => {
                        painter.circle(b, 7.0, col, egui::Stroke::new(1.5, Color32::WHITE));
                        let w = egui::Stroke::new(1.8, Color32::WHITE);
                        painter
                            .line_segment([b - egui::vec2(3.5, 0.0), b + egui::vec2(3.5, 0.0)], w);
                        painter
                            .line_segment([b - egui::vec2(0.0, 3.5), b + egui::vec2(0.0, 3.5)], w);
                    }
                }
                if lit {
                    let text = match &self.pattern_drag {
                        Some((_, t)) if !t.is_empty() => t.clone(),
                        _ => match h.grip {
                            sketch_tools::PatGrip::Spacing(_) => "Drag: spacing".into(),
                            sketch_tools::PatGrip::Angle => "Drag: angle".into(),
                            sketch_tools::PatGrip::Count(_) => "Drag: count".into(),
                        },
                    };
                    let at = b + egui::vec2(12.0, -14.0);
                    let galley = painter.layout_no_wrap(
                        text,
                        egui::FontId::proportional(13.0),
                        Color32::BLACK,
                    );
                    let r = egui::Rect::from_min_size(at, galley.size()).expand(3.0);
                    painter.rect_filled(r, 3.0, Color32::from_rgb(255, 250, 225));
                    painter.galley(at, galley, Color32::BLACK);
                }
            }
        }
        if let (Some(i), Some(pick)) = (in_sketch, cursor_pick)
            && !selecting
        {
            let ps = &self.part().sketches[i];
            let preview = self.tools.preview(ps, &pick);
            overlay::draw_preview(&painter, &self.camera, rect, &ps.sketch, &preview);
            // The dimension being placed, live (third click puts it here).
            if let Some((sk, id)) = self.tools.dimension_preview(ps, &pick) {
                overlay::draw_dimension(
                    &painter,
                    &self.camera,
                    rect,
                    &sk,
                    id,
                    overlay::highlight_color(),
                );
                if let Some(l) =
                    overlay::label_layout(&painter, &self.camera, rect, &sk, self.dim_display)
                        .into_iter()
                        .find(|l| l.constraint == id)
                {
                    painter.rect_filled(l.rect, 3.0, Color32::from_rgb(255, 215, 140));
                    painter.text(
                        l.rect.center(),
                        egui::Align2::CENTER_CENTER,
                        &l.text,
                        egui::FontId::proportional(12.0),
                        Color32::BLACK,
                    );
                }
            }
            if let Some((_, start, _)) = self.arc_drag {
                overlay::draw_preview(
                    &painter,
                    &self.camera,
                    rect,
                    &ps.sketch,
                    &[sketch_tools::PreviewLine {
                        pts: vec![start, pick.pos],
                        dashed: true,
                        warn: false,
                    }],
                );
            }
            if self.tools.shows_snap() {
                overlay::draw_snap(&painter, &self.camera, rect, &ps.sketch, &pick);
            }
        }
        self.sm_flat_lines(&painter, rect);
        // Sheet metal Flange: sheet edges under the cursor, clicks add them.
        let sm_click = response.clicked_by(PointerButton::Primary) && on_cube.is_none();
        self.sm_view(
            &painter,
            rect,
            pointer.filter(|_| on_cube.is_none()),
            sm_click,
        );
        // Manipulators: on top of every preview (a sheet metal preview is
        // painted see-through over the flange it drags). While a feature's
        // handle is dragged, show it at the pending value (the feature
        // changes on release).
        if let Some((owner, hs)) = self.handles() {
            let hs = match (&self.manip_drag, owner) {
                (Some((ManipOwner::Feature(k), h, v)), ManipOwner::Feature(_)) if v.is_finite() => {
                    let part = self.part();
                    part.features
                        .get(*k)
                        .cloned()
                        .and_then(|mut f| {
                            crate::part::params::set_feature_field_value(&mut f, h.field, *v);
                            let sk = &part
                                .sketches
                                .iter()
                                .find(|s| Some(s.id.as_str()) == f.sketch())?
                                .sketch;
                            Some(match &f {
                                crate::part::Feature::Extrude(e) => manip::extrude_handles(e, sk),
                                crate::part::Feature::Revolve(r) => {
                                    manip::revolve_handles(r, sk, &part.work)
                                }
                                _ => Vec::new(),
                            })
                        })
                        .unwrap_or(hs)
                }
                _ => hs,
            };
            let (hot, label) = match &self.manip_drag {
                Some((_, h, v)) => {
                    let i = hs.iter().position(|x| x.field == h.field);
                    let v = if v.is_finite() {
                        *v
                    } else {
                        i.and_then(|i| self.handle_value(&hs[i])).unwrap_or(0.0)
                    };
                    (i, Some(manip::text(h, v)))
                }
                None => (
                    hot_handle,
                    hot_handle
                        .and_then(|i| self.handle_value(&hs[i]).map(|v| manip::text(&hs[i], v))),
                ),
            };
            manip::draw(&painter, &self.camera, rect, &hs, hot, label);
        }
        self.draw_cog(&painter, rect);
        if self.layout.visible(layout::Element::Triad) {
            viewcube::draw_triad(&painter, &self.camera, rect);
        }
        if self.layout.visible(layout::Element::ViewCube) {
            let cube_active = self.view_cube.dragging();
            viewcube::draw(&painter, &self.camera, rect, nav_pointer, cube_active);
        }
    }

    /// The parameter name of dimension `c` of the shown sketch (named
    /// first if it has no name yet), for a link to it.
    fn dimension_name_for_link(&mut self, c: ConstraintId) -> Option<String> {
        let i = self.dim_sketch()?;
        let is_dim = self.part().sketches[i]
            .sketch
            .constraint(c)
            .is_some_and(crate::sketch::Constraint::is_dimension);
        if !is_dim {
            return None;
        }
        if self.part().sketches[i].sketch.dim_param(c).name.is_empty() {
            self.part_mut().sync_parameters();
        }
        let n = self.part().sketches[i].sketch.dim_param(c).name;
        (!n.is_empty()).then_some(n)
    }

    /// Screen position of the text of dimension `c` in the edited sketch.
    fn dimension_screen_pos(&self, c: ConstraintId) -> Option<egui::Pos2> {
        let sk = &self.part().sketches.get(self.dim_sketch()?)?.sketch;
        let at = overlay::dimension_label(&self.camera, self.viewport_rect, sk, c)?;
        self.camera
            .project(&sk.plane.point_at(at.x, at.y), self.viewport_rect)
    }

    /// Edit Dimension **in place** (Inventor's in-canvas edit box): over the
    /// dimension's text; takes a value or an equation (`d0/2`, `10 mm`);
    /// `±` opens the tolerance. Enter applies, Esc keeps the value.
    fn dimension_editor(&mut self, ctx: &egui::Context) {
        let Some(edit) = self.tools.dim_edit.clone() else {
            return;
        };
        let Some(i) = self.dim_sketch() else {
            self.tools.dim_edit = None;
            return;
        };
        let pos = self
            .dimension_screen_pos(edit.constraint)
            .unwrap_or(self.viewport_rect.center());
        let sk = &self.part().sketches[i].sketch;
        let name = sk.dim_param(edit.constraint).name;
        let mut tol = sk.dim_param(edit.constraint).tol;
        let angle = edit.is_angle;
        let mut apply = false;
        let mut cancel = false;
        let mut tol_changed = false;
        let mut text = edit.text.clone();
        let mut focused = edit.focused;
        let mut measure = false;
        egui::Area::new(egui::Id::new("dim_inplace"))
            .order(egui::Order::Foreground)
            .fixed_pos(pos - egui::vec2(70.0, 14.0))
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        if !name.is_empty() {
                            ui.label(RichText::new(format!("{name} =")).weak());
                        }
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut text)
                                .desired_width(110.0)
                                .hint_text("value or equation"),
                        );
                        if !focused {
                            valuefield::focus_all(ui.ctx(), &r, &text);
                            focused = true;
                        }
                        ui.label(if angle { "deg" } else { "mm" });
                        // The `>` menu: a parameter's name, or a measured value.
                        ui.menu_button("›", |ui| {
                            ui.menu_button("List Parameters", |ui| {
                                let rows = self.part().parameter_table();
                                if rows.iter().all(|p| p.name == name) {
                                    ui.label(RichText::new("No parameters yet").weak());
                                }
                                for p in rows.iter().filter(|p| p.name != name) {
                                    let label = format!(
                                        "{}   {}",
                                        p.name,
                                        crate::part::params::format_value(p.value, p.unit)
                                    );
                                    if ui.button(label).clicked() {
                                        text = p.name.clone();
                                        focused = false;
                                        ui.close();
                                    }
                                }
                            });
                            let recent = valuefield::recent(ui.ctx());
                            ui.menu_button("Recently Used", |ui| {
                                if recent.is_empty() {
                                    ui.label(RichText::new("Nothing yet").weak());
                                }
                                for t in recent {
                                    if ui.button(&t).clicked() {
                                        text = t;
                                        focused = false;
                                        ui.close();
                                    }
                                }
                            });
                            if ui
                                .button("Measure")
                                .on_hover_text(
                                    "Pick two points, a line, a circle, an edge or a face in the view and use the value",
                                )
                                .clicked()
                            {
                                measure = true;
                                ui.close();
                            }
                        })
                        .response
                        .on_hover_text("Parameters, Recently Used, Measure");
                        // Enter in the value field applies (not Enter in the
                        // tolerance fields below).
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                            apply = true;
                        }
                        apply |= theme::glyph(ui, theme::Glyph::Check)
                            .on_hover_text("Apply (Enter)")
                            .clicked();
                        cancel |= theme::glyph(ui, theme::Glyph::Close)
                            .on_hover_text("Keep the measured value (Esc)")
                            .clicked();
                        if ui
                            .selectable_label(self.dim_tol_open, "±")
                            .on_hover_text("Tolerance")
                            .clicked()
                        {
                            self.dim_tol_open = !self.dim_tol_open;
                        }
                    });
                    if self.dim_tol_open {
                        ui.separator();
                        tol_changed = tolerance_editor(ui, &mut tol, angle);
                    }
                });
            });
        if let Some(e) = self.tools.dim_edit.as_mut() {
            e.text = text.clone();
            e.focused = focused;
        }
        if measure {
            self.start_measure_into(measure_pick::MeasureInto::DimEdit);
        }
        if tol_changed {
            self.checkpoint("Tolerance");
            let ps = &mut self.part_mut().sketches[i];
            let before = ps.sketch.clone();
            let ok = ps
                .sketch
                .set_dimension_tolerance(edit.constraint, tol)
                .is_ok()
                && matches!(ps.sketch.solve_keeping_sides(), Ok(r) if r.status == SolveStatus::Solved);
            if !ok {
                ps.sketch = before;
                self.history.cancel();
                self.file_status =
                    Some(Err("Tolerance: the evaluated size cannot be reached".into()));
            }
            self.solve();
        }
        if apply {
            valuefield::remember(ctx, &text);
            self.apply_dimension_text(i, edit.constraint, &text, edit.fresh);
        } else if (cancel || ctx.input(|i| i.key_pressed(Key::Escape)))
            && self.measure_pick.is_none()
        {
            self.tools.dim_edit = None;
        }
    }

    /// Applies a value or equation typed for a dimension, through the
    /// part's parameters; on failure nothing changes.
    fn apply_dimension_text(&mut self, i: usize, c: ConstraintId, text: &str, fresh: bool) {
        self.part_mut().sync_parameters();
        let name = self.part().sketches[i].sketch.dim_param(c).name;
        self.checkpoint("Edit Dimension");
        let before = self.part().clone();
        let mut r = self.part_mut().set_parameter_expr(&name, text);
        // The sketch's first dimension scales the whole sketch about its
        // origin (Inventor: Auto-scale sketch geometry on initial
        // dimension); the view scales with it, so the picture stays.
        let mut scaled = None;
        if r.is_ok()
            && fresh
            && self.sketch_opts.autoscale_first_dimension
            && let Some(v) = self.part().sketches[i]
                .sketch
                .constraint(c)
                .and_then(|k| k.value())
            && let Some(k) = self.part().sketches[i].autoscale_factor(c, v)
            && self.part_mut().sketches[i]
                .sketch
                .scale_about_origin(k)
                .is_ok()
        {
            // The scale multiplied this dimension too: its value again.
            r = self.part_mut().set_parameter_expr(&name, text);
            scaled = Some(k);
        }
        let solved = r.is_ok()
            && matches!(
                self.part_mut().solve_sketch(i),
                Some(Ok(rep)) if rep.status == SolveStatus::Solved
            );
        if solved {
            self.tools.dim_edit = None;
            self.file_status = None;
            if let Some(k) = scaled {
                let origin = self.part().sketches[i].sketch.plane.point_at(0.0, 0.0);
                let before = self.camera.clone();
                self.camera.scale_about(origin, k);
                self.view_cube.animate(before, &mut self.camera);
                self.file_status = Some(Ok(format!(
                    "Sketch scaled by {k:.4} to its first dimension (Application Options > Sketch)"
                )));
            }
            if self.editing.is_none() {
                // Edited from a feature command's preview: the features
                // that already use the sketch follow.
                if let Err(e) = self.part_mut().regenerate() {
                    self.file_status = Some(Err(e.to_string()));
                }
                self.scene_dirty = true;
            }
        } else {
            *self.part_mut() = before;
            self.history.cancel();
            self.file_status = Some(Err(match r {
                Err(e) => format!("Edit Dimension: {e}"),
                Ok(()) => {
                    "Edit Dimension: that value cannot be reached with the other constraints".into()
                }
            }));
        }
        self.solve();
    }

    /// Edit Dimension box and the over-constrained (driven) prompt.
    fn dimension_windows(&mut self, ctx: &egui::Context) {
        if self.tools.dim_edit.is_some() {
            self.dimension_editor(ctx);
        }
        if self.tools.over_prompt.is_some() {
            let mut accept = false;
            let mut cancel = false;
            egui::Window::new("Over-constrained")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 140.0))
                .show(ctx, |ui| {
                    ui.label("Adding this dimension would over-constrain the sketch.");
                    ui.label("Create it as a driven (reference) dimension instead?");
                    ui.horizontal(|ui| {
                        accept = ui.button("Accept").clicked();
                        cancel = ui.button("Cancel").clicked();
                    });
                });
            if accept {
                self.tool_op(|t, ps| t.accept_driven(ps));
            } else if cancel {
                self.tools.over_prompt = None;
            }
        }
    }
}

impl eframe::App for CadCraftApp {
    /// While Dynamic Input fields are shown, Tab moves between them: take it
    /// before egui uses it to move its widget focus.
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        // Esc while a menu or drop-down is open closes it, and only it: the open command
        // (a drawing view's Next / Back / Done menu, a part command's step menu) stays.
        if keys::escape_closes_popup(egui::Popup::is_any_open(ctx), &mut raw_input.events) {
            egui::Popup::close_all(ctx);
        }
        for (key, modifiers) in std::mem::take(&mut self.inject_keys) {
            for pressed in [true, false] {
                raw_input.events.push(egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed,
                    repeat: false,
                    modifiers,
                });
            }
        }
        // Tab over the view with a command's values next to the cursor: the next value (the
        // label shows it, the first digit opens it), never Demote / Promote.
        let values_here = self.cv.step.is_none()
            && self.cv.in_view
            && !ctx.egui_wants_keyboard_input()
            && self.cursor_value_on(ctx);
        if values_here {
            raw_input.events.retain(|e| match e {
                egui::Event::Key {
                    key: Key::Tab,
                    pressed,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    if *pressed {
                        self.cv.tab += if modifiers.shift { -1 } else { 1 };
                    }
                    false
                }
                _ => true,
            });
        }
        // Tab / Shift+Tab in an assembly: Demote / Promote. Taken before egui, which would move
        // the keyboard focus to the File menu (the next Enter would open it). Not while a
        // command is open: Tab belongs to its values then (a scripted Tab over the Pattern
        // panel's view ran Demote).
        if self.cv.step.is_none()
            && !self.open_state().command_open()
            && self.is_assembly()
            && !ctx.egui_wants_keyboard_input()
            && !self.home.shown
        {
            raw_input.events.retain(|e| match e {
                egui::Event::Key {
                    key: Key::Tab,
                    pressed,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    if *pressed {
                        self.tab_structure = Some(modifiers.shift);
                    }
                    false
                }
                _ => true,
            });
        }
        if let Some(at) = self.inject_click.take() {
            raw_input.events.push(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                raw_input.events.push(egui::Event::PointerButton {
                    pos: at,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
        }
        // The value next to the cursor: Tab walks its fields, the first
        // digit typed over the view opens it (before egui or an alias sees it).
        if self.cv.step.is_some() {
            raw_input.events.retain(|e| match e {
                egui::Event::Key {
                    key: Key::Tab,
                    pressed,
                    modifiers,
                    ..
                } if !modifiers.command => {
                    if *pressed {
                        self.cv.tab += if modifiers.shift { -1 } else { 1 };
                    }
                    false
                }
                // Esc drops what was typed, never the whole command.
                egui::Event::Key {
                    key: Key::Escape,
                    pressed,
                    ..
                } => {
                    self.cv.esc |= *pressed;
                    false
                }
                _ => true,
            });
        } else if self.cv.in_view
            && !ctx.egui_wants_keyboard_input()
            && self.cursor_value_on(ctx)
            && let Some(k) = raw_input
                .events
                .iter()
                .position(|e| matches!(e, egui::Event::Text(t) if cursor_value::starts_value(t)))
            && let egui::Event::Text(t) = raw_input.events.remove(k)
        {
            self.cv.seed = Some(t);
        }
        // Ctrl+Tab / Ctrl+Shift+Tab: document tabs (`doc_tabs`).
        raw_input.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } if modifiers.command => {
                if *pressed {
                    self.tab_step += if modifiers.shift { -1 } else { 1 };
                }
                false
            }
            _ => true,
        });
        if self.hud_fields().is_empty() {
            return;
        }
        raw_input.events.retain(|e| match e {
            egui::Event::Key {
                key: Key::Tab,
                pressed,
                modifiers,
                ..
            } => {
                if *pressed {
                    self.hud.tab += if modifiers.shift { -1 } else { 1 };
                }
                false
            }
            _ => true,
        });
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let frame_start = std::time::Instant::now();
        theme::sync(&ctx);
        self.body_key_frame.replace((true, None));
        // Expression fields everywhere evaluate against the part's parameters.
        {
            let _t = frame_trace::span("parameter table");
            valuefield::set_frame_table(&ctx, self.part().parameter_table());
        }
        let early = frame_trace::span("before panels");
        self.layout_begin(&ctx);
        {
            let _t = frame_trace::span("in place adaptive");
            self.in_place_features_adaptive();
        }
        {
            let _t = frame_trace::span("home follow");
            self.home_follow_documents();
        }
        self.bg_tick(&ctx);
        self.ai_tick(&ctx);
        {
            let _t = frame_trace::span("shortcuts");
            self.shortcuts(&ctx);
        }
        {
            let _t = frame_trace::span("files and import windows");
            self.files_ui(&ctx);
            self.ai_window(&ctx);
            self.handbook_window(&ctx);
            self.import_ask_ui(&ctx);
            self.import_ui(&ctx);
            self.import_report_ui(&ctx);
        }
        self.confirm_delete_window(&ctx);
        self.rename_clash_window(&ctx);
        drop(early);
        egui::Panel::top("quick_access").show(ui, |ui| {
            let _t = frame_trace::span("quick access");
            self.quick_access(ui)
        });
        self.docked_panels(ui, frame);
        let _late = frame_trace::span("windows after panels");
        let windows_a = frame_trace::span("windows: options .. measure");

        self.options_window(&ctx);
        self.documents_windows(&ctx);
        self.parameters_window(&ctx);
        self.param_link_window(&ctx);
        self.suppress_if_window(&ctx);
        self.material_windows(&ctx);
        self.measure_window(&ctx);
        self.rotate_view_window(&ctx);
        self.recognize_window(&ctx);
        self.measure_requests(&ctx);
        self.measure_pick_window(&ctx);
        self.show_dims_requests(&ctx);
        self.show_dims_window(&ctx);
        valuefield::draw_whip(&ctx);
        drop(windows_a);
        let windows_b = frame_trace::span("windows: alias .. variants");
        self.alias_window(&ctx);
        self.place_window(&ctx);
        self.library_window(&ctx);
        self.calc_windows(&ctx);
        self.smart_drop_window(&ctx);
        self.change_size_window(&ctx);
        self.connections_window(&ctx);
        self.part_family_window(&ctx);
        self.variants_window(&ctx);
        self.part_variants_tick(ctx.input(|i| i.time));
        drop(windows_b);
        let _windows_c = frame_trace::span("windows: drawing .. diag");
        self.drawing_windows(&ctx);
        self.asm_sketch_tick();
        self.doc_settings_window(&ctx);
        self.iprops_window(&ctx);
        self.new_file_window(&ctx);
        self.projects_load();
        self.projects_editor_window(&ctx);
        self.pack_window(&ctx);
        self.sm_defaults_window(&ctx);
        if self.is_assembly() {
            self.bom_window(&ctx);
            self.asm_recognize_window(&ctx);
            self.drive_window(&ctx);
            self.motion_window(&ctx);
            self.reps_windows(&ctx);
            self.reps_tick();
            // Never during a drag: its solves are not done yet.
            if !self.asm.dragging() {
                self.gear_mesh_tick();
            }
            self.interference_poll(&ctx);
            self.interference_window(&ctx);
            self.pattern_preview_poll();
        }
        self.offset_window(&ctx);
        self.design_doctor_window(&ctx);
        self.keymap_frame(&ctx);
        self.customize_window(&ctx);
        self.dimension_windows(&ctx);
        self.layout_end(&ctx);
        drop(_windows_c);
        let _diag = frame_trace::span("diag frame");
        self.diag_frame(&ctx);
        drop(_diag);
        // The work of this frame (the status bar shows it next frame; the
        // time between frames grows while nothing happens).
        let work = frame_start.elapsed().as_secs_f32() * 1000.0;
        // A pause the user feels (a tab switch rebuilt every linked part
        // for 0.8 s) leaves a trace in the session log.
        drop(_late);
        let spans = frame_trace::take();
        if work > slow_frame_ms() {
            // What asked for this frame: a view that keeps painting while nothing changes shows
            // it here.
            let why: Vec<String> = ctx.repaint_causes().iter().map(|c| c.to_string()).collect();
            log::info!(
                "slow frame: {work:.0} ms ({spans}; repaint: {})",
                why.join(", ")
            );
        }
        ctx.memory_mut(|m| {
            let v: &mut f32 = m.data.get_temp_mut_or(egui::Id::new("frame_ms"), work);
            *v = *v * 0.8 + work * 0.2;
        });
    }

    fn on_exit(&mut self) {
        let options = self.options_snapshot();
        self.layout.flush(&options);
    }
}

/// Display name of a repeatable command (from the command registry).
fn command_label(a: Action) -> &'static str {
    commands::by_action(a).map_or("command", |c| c.name)
}

/// Has dimension `c` of sketch `i` a placed (non-default) text position?
fn sk_has_label(app: &CadCraftApp, i: usize, c: ConstraintId) -> bool {
    app.part().sketches[i].sketch.has_dimension_label(c)
}

/// The tolerance part of the dimension editor; returns whether it changed.
fn tolerance_editor(ui: &mut egui::Ui, tol: &mut crate::sketch::Tolerance, angle: bool) -> bool {
    use crate::sketch::{EvalSize, TolKind};
    let before = *tol;
    let to = |v: Real| if angle { v.to_degrees() } else { v };
    let from = |v: Real| if angle { v.to_radians() } else { v };
    egui::Grid::new("tol_grid").num_columns(2).show(ui, |ui| {
        ui.label("Type");
        egui::ComboBox::from_id_salt("tol_kind")
            .selected_text(tol.kind.label())
            .show_ui(ui, |ui| {
                for k in TolKind::ALL {
                    ui.selectable_value(&mut tol.kind, k, k.label());
                }
            });
        ui.end_row();
        let field = |ui: &mut egui::Ui, label: &str, v: &mut Real| {
            ui.label(label);
            let mut d = to(*v);
            if ui.add(valuefield::ExprValue::new(&mut d)).changed() {
                *v = from(d);
            }
            ui.end_row();
        };
        match tol.kind {
            TolKind::Symmetric => field(ui, "±", &mut tol.upper),
            TolKind::Deviation | TolKind::Limits => {
                field(ui, "Upper", &mut tol.upper);
                field(ui, "Lower", &mut tol.lower);
            }
            TolKind::Min => field(ui, "Upper", &mut tol.upper),
            TolKind::Max => field(ui, "Lower", &mut tol.lower),
            TolKind::Default | TolKind::Basic => {}
        }
        ui.label("Evaluated size");
        egui::ComboBox::from_id_salt("tol_eval")
            .selected_text(tol.eval.label())
            .show_ui(ui, |ui| {
                for e in EvalSize::ALL {
                    ui.selectable_value(&mut tol.eval, e, e.label());
                }
            });
        ui.end_row();
    });
    *tol != before
}

/// A frame slower than this is logged with its spans (`CADCRAFT3D_SLOW_FRAME_MS`, default 250).
fn slow_frame_ms() -> f32 {
    static MS: std::sync::OnceLock<f32> = std::sync::OnceLock::new();
    *MS.get_or_init(|| {
        std::env::var("CADCRAFT3D_SLOW_FRAME_MS")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(250.0)
    })
}

#[cfg(test)]
mod chip_tests {
    use eframe::egui::{Rect, pos2, vec2};

    /// The Select Other chip keeps off a floating window beside the cursor (spec 0.21 bug 1):
    /// right of the cursor by default, on its left when a window stands there.
    #[test]
    fn the_chip_keeps_clear_of_a_window() {
        let view = Rect::from_min_max(pos2(250.0, 187.0), pos2(1100.0, 875.0));
        let size = vec2(260.0, 30.0);
        let at = pos2(451.0, 521.0);
        let free = super::chip_place(view, at, size, &[]);
        assert_eq!(free, Some(pos2(465.0, 481.0)));
        // A window just right of the cursor: the chip goes to its left.
        let at = pos2(700.0, 521.0);
        let window = Rect::from_min_max(pos2(730.0, 190.0), pos2(1090.0, 610.0));
        let p = super::chip_place(view, at, size, &[window]);
        let p = p.unwrap_or_else(|| panic!("no place"));
        assert!(!window.intersects(Rect::from_min_size(p, size)), "{p:?}");
        assert!(p.x + size.x <= at.x);
        // No room on any side: no chip over the window.
        let at = pos2(451.0, 521.0);
        let window = Rect::from_min_max(pos2(480.0, 190.0), pos2(973.0, 610.0));
        let wide = Rect::from_min_max(pos2(250.0, 550.0), pos2(973.0, 875.0));
        assert_eq!(super::chip_place(view, at, size, &[window, wide]), None);
    }
}

#[cfg(test)]
mod pick_tests {
    use super::closest_on_segment;
    use super::{EdgeSet, PickCache, camera::OrbitCamera};
    use crate::kernel::{EdgeId, FaceId, Point3, Vector3};
    use eframe::egui::{Rect, pos2};

    /// A board of many small parts (an imported circuit board has 612): `n`×`n` boxes 2 mm wide
    /// whose top and bottom are 10×10 grids (400 triangles, one face a box), and their 8 edges
    /// sampled at 33 points.
    /// A board's triangles (with their faces) and its sampled edges.
    type Board = (Vec<(FaceId, [Point3; 3])>, Vec<Vec<Point3>>);

    fn board(n: usize) -> Board {
        let mut faces = slotmap::SlotMap::<FaceId, ()>::with_key();
        let (mut tris, mut edges) = (Vec::new(), Vec::new());
        let corners = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0), (0.0, 0.0)];
        for i in 0..n {
            for j in 0..n {
                let f = faces.insert(());
                let (x, y) = (i as f64 * 3.0, j as f64 * 3.0);
                for z in [0.0, 1.0] {
                    let p =
                        |u: usize, v: usize| Point3::new(x + u as f64 * 0.2, y + v as f64 * 0.2, z);
                    for a in 0..10 {
                        for b in 0..10 {
                            tris.push((f, [p(a, b), p(a + 1, b), p(a + 1, b + 1)]));
                            tris.push((f, [p(a, b), p(a + 1, b + 1), p(a, b + 1)]));
                        }
                    }
                    for w in corners.windows(2) {
                        let ((u0, v0), (u1, v1)) = (w[0], w[1]);
                        edges.push(
                            (0..=32)
                                .map(|k| {
                                    let t = k as f64 / 32.0;
                                    Point3::new(x + u0 + (u1 - u0) * t, y + v0 + (v1 - v0) * t, z)
                                })
                                .collect(),
                        );
                    }
                }
            }
        }
        (tris, edges)
    }

    fn median_ms(mut f: impl FnMut()) -> f64 {
        let mut runs: Vec<f64> = (0..15)
            .map(|_| {
                let t = std::time::Instant::now();
                f();
                t.elapsed().as_secs_f64() * 1e3
            })
            .collect();
        runs.sort_by(f64::total_cmp);
        runs[runs.len() / 2]
    }

    /// The boxed rays find what testing every triangle finds, and a ray over a board of 625
    /// parts (250 000 triangles) stays far inside a frame: through every triangle it took tens
    /// of ms, and a hover casts several.
    #[test]
    fn a_ray_tests_only_the_boxes_it_crosses() {
        let (tris, _) = board(25);
        let cache = PickCache::from_parts(tris.clone(), Default::default());
        let far = (Point3::new(-1e9, -1e9, -1e9), Point3::new(1e9, 1e9, 1e9));
        let all = PickCache {
            chunks: vec![(0..tris.len(), far.0, far.1)],
            groups: vec![(0..1, far.0, far.1)],
            tris,
            edge_faces: Default::default(),
        };
        let rays: Vec<(Point3, Vector3)> = (0..40)
            .map(|k| {
                let a = k as f64 * 0.37;
                let o = Point3::new(40.0 + 30.0 * a.cos(), 40.0 + 30.0 * a.sin(), 80.0);
                let t = Point3::new(1.0 + k as f64 * 1.81, 2.0 + k as f64 * 1.67, 0.5);
                (o, (t - o).normalize())
            })
            .collect();
        let mut hits = 0;
        for (o, d) in &rays {
            let (a, b) = (cache.pick(o, d), all.pick(o, d));
            assert_eq!(a.map(|x| x.0), b.map(|x| x.0), "ray from {o:?}");
            if let (Some(a), Some(b)) = (a, b) {
                assert!((a.1 - b.1).abs() < 1e-9);
                hits += 1;
            }
        }
        assert!(hits > 10, "{hits} rays hit");
        let ms = median_ms(|| {
            for (o, d) in &rays {
                std::hint::black_box(cache.pick(o, d));
            }
        }) / rays.len() as f64;
        eprintln!("one ray over 250 000 triangles: {ms:.3} ms");
        assert!(
            ms < 2.0 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
            "{ms} ms a ray"
        );
    }

    /// The edges near the cursor's ray come from their bounding spheres: every edge within the
    /// pick distance on screen is among them, and finding them among 5000 edges takes far less
    /// than projecting each of their points did.
    #[test]
    fn the_edges_near_the_ray_include_every_edge_under_the_cursor() {
        let (_, polys) = board(25);
        let mut ids = slotmap::SlotMap::<EdgeId, ()>::with_key();
        let set = EdgeSet::new(polys.into_iter().map(|p| (ids.insert(()), p)).collect());
        let mut cam = OrbitCamera::default();
        cam.fit(Point3::new(0.0, 0.0, 0.0), Point3::new(75.0, 75.0, 1.0));
        let rect = Rect::from_min_max(pos2(250.0, 110.0), pos2(1100.0, 875.0));
        let map = cam.screen(rect);
        let px = super::overlay::EDGE_PICK_PX;
        for at in [pos2(600.0, 500.0), pos2(400.0, 300.0), pos2(900.0, 700.0)] {
            let (o, d) = cam.ray(at, rect).unwrap_or_else(|| panic!("no ray"));
            let d = d.normalize();
            let near: Vec<EdgeId> = set.near_ray(&o, &d, &map, px).map(|(e, _)| *e).collect();
            for (e, pts) in set.iter() {
                let under = pts.windows(2).any(|w| {
                    let (Some(a), Some(b)) = (map.project(&w[0]), map.project(&w[1])) else {
                        return false;
                    };
                    let ab = b - a;
                    let t = ((at - a).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                    (a + ab * t).distance(at) <= px
                });
                assert!(
                    !under || near.contains(e),
                    "{at:?}: an edge under the cursor left out"
                );
            }
            assert!(
                near.len() < set.len() / 10,
                "{at:?}: {} of {}",
                near.len(),
                set.len()
            );
        }
        let (o, d) = cam
            .ray(pos2(600.0, 500.0), rect)
            .unwrap_or_else(|| panic!("no ray"));
        let d = d.normalize();
        let ms = median_ms(|| {
            std::hint::black_box(set.near_ray(&o, &d, &map, px).count());
        });
        eprintln!("edges near the ray among {}: {ms:.3} ms", set.len());
        assert!(
            ms < 2.0 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
            "{ms} ms"
        );
    }

    /// A whole hover on a board of 625 parts (250 000 triangles, 5000 edges), as
    /// `edge_under` does it: the face ray, the edges near the ray, their segments on screen
    /// (spec 0.20 §6.1, `docs/PERF.md`). Building the pick data from the triangles and edges
    /// stays under 300 ms, one hover under 3 ms (a frame is 16 ms). Run alone in `xtask heavy`.
    #[test]
    fn hover_on_a_board_of_625_parts_within_budget() {
        let budgets = std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_none();
        let (tris, polys) = board(25);
        let mut ids = slotmap::SlotMap::<EdgeId, ()>::with_key();
        let lines: Vec<(EdgeId, Vec<Point3>)> =
            polys.into_iter().map(|p| (ids.insert(()), p)).collect();
        let build = median_ms(|| {
            std::hint::black_box((
                PickCache::from_parts(tris.clone(), Default::default()),
                EdgeSet::new(lines.clone()),
            ));
        });
        let cache = PickCache::from_parts(tris, Default::default());
        let set = EdgeSet::new(lines);
        let mut cam = OrbitCamera::default();
        cam.fit(Point3::new(0.0, 0.0, 0.0), Point3::new(75.0, 75.0, 1.0));
        let rect = Rect::from_min_max(pos2(250.0, 110.0), pos2(1100.0, 875.0));
        let map = cam.screen(rect);
        // the cursor along a diagonal: over tops, over edges, between parts
        let at: Vec<_> = (0..40)
            .map(|k| pos2(300.0 + k as f32 * 19.7, 160.0 + k as f32 * 17.3))
            .collect();
        let rays: Vec<_> = at
            .iter()
            .map(|p| {
                let (o, d) = cam.ray(*p, rect).unwrap_or_else(|| panic!("no ray"));
                (*p, o, d.normalize())
            })
            .collect();
        let found = rays
            .iter()
            .filter(|(p, o, d)| super::hover_edge(&cache, &set, &map, *p, o, d).is_some())
            .count();
        assert!(found > 0 && found < rays.len(), "{found} hovers on an edge");
        let hover = median_ms(|| {
            for (p, o, d) in &rays {
                std::hint::black_box(super::hover_edge(&cache, &set, &map, *p, o, d));
            }
        }) / rays.len() as f64;
        eprintln!(
            "hover on a board of 625 parts: pick data {build:.1} ms (budget 300), one hover {hover:.3} ms (budget 3)"
        );
        if budgets {
            assert!(build < 300.0, "pick data {build} ms");
            assert!(hover < 3.0, "{hover} ms a hover");
        }
    }

    /// The view counts as moving during a navigation drag, the View Cube and a moment after the
    /// wheel, and not when a button goes down or up (a click must find what is under the cursor),
    /// nor on the wheel while a sketch is open (its tools follow the cursor).
    #[test]
    fn hover_rests_while_the_view_moves() {
        use super::{NavInput, WHEEL_REST_S, view_moving};
        let still = NavInput {
            since_wheel: f64::INFINITY,
            ..Default::default()
        };
        assert!(!view_moving(still));
        for n in [
            NavInput {
                middle_drag: true,
                ..still
            },
            NavInput {
                primary_drag: true,
                fkey: true,
                ..still
            },
            NavInput {
                primary_drag: true,
                was_dragging: true,
                ..still
            },
            NavInput {
                secondary_drag: true,
                was_dragging: true,
                ..still
            },
            NavInput {
                cube: true,
                ..still
            },
            NavInput {
                since_wheel: 0.05,
                ..still
            },
        ] {
            assert!(view_moving(n), "{n:?}");
        }
        // a left drag that is no navigation (a box selection, a dragged point)
        assert!(!view_moving(NavInput {
            primary_drag: true,
            ..still
        }));
        // the wheel at rest again, a click right after it, a sketch open
        for n in [
            NavInput {
                since_wheel: WHEEL_REST_S + 0.01,
                ..still
            },
            NavInput {
                since_wheel: 0.05,
                button_event: true,
                ..still
            },
            NavInput {
                since_wheel: 0.05,
                sketching: true,
                ..still
            },
        ] {
            assert!(!view_moving(n), "{n:?}");
        }
    }

    /// A still pointer over a still model asks nothing again: the hover's key is equal, and
    /// moving the pointer, the camera or changing the body changes it.
    #[test]
    fn the_hover_key_changes_with_pointer_camera_and_body() {
        use super::HoverKey;
        let rect = Rect::from_min_max(pos2(250.0, 110.0), pos2(1100.0, 875.0));
        let cam = OrbitCamera::default();
        let k = HoverKey::new(pos2(500.0, 400.0), rect, &cam, "b1".into());
        assert_eq!(
            k,
            HoverKey::new(pos2(500.0, 400.0), rect, &cam, "b1".into())
        );
        assert_ne!(
            k,
            HoverKey::new(pos2(501.0, 400.0), rect, &cam, "b1".into())
        );
        assert_ne!(
            k,
            HoverKey::new(pos2(500.0, 400.0), rect, &cam, "b2".into())
        );
        let mut moved = cam.clone();
        moved.yaw += 1e-6;
        assert_ne!(
            k,
            HoverKey::new(pos2(500.0, 400.0), rect, &moved, "b1".into())
        );
        let mut ortho = cam.clone();
        ortho.projection = match cam.projection {
            super::camera::Projection::Orthographic => super::camera::Projection::Perspective,
            _ => super::camera::Projection::Orthographic,
        };
        assert_ne!(
            k,
            HoverKey::new(pos2(500.0, 400.0), rect, &ortho, "b1".into())
        );
        let wider = Rect::from_min_max(pos2(250.0, 110.0), pos2(1200.0, 875.0));
        assert_ne!(
            k,
            HoverKey::new(pos2(500.0, 400.0), wider, &cam, "b1".into())
        );
    }

    /// The map taken once projects as the camera does, and its ray to a point passes through it.
    #[test]
    fn the_screen_map_projects_as_the_camera() {
        let mut cam = OrbitCamera::default();
        cam.fit(Point3::new(-10.0, -5.0, 0.0), Point3::new(30.0, 20.0, 15.0));
        let rect = Rect::from_min_max(pos2(250.0, 110.0), pos2(1100.0, 875.0));
        let map = cam.screen(rect);
        for k in 0..50 {
            let p = Point3::new(
                k as f64 * 0.7 - 10.0,
                (k * 7 % 25) as f64 - 5.0,
                (k % 15) as f64,
            );
            match (cam.project(&p, rect), map.project(&p)) {
                (Some(a), Some(b)) => assert!(a.distance(b) < 1e-3),
                (a, b) => assert_eq!(a.is_some(), b.is_some()),
            }
            if let Some((o, d)) = map.ray_to(&p) {
                let v = p - o;
                assert!((v - d * v.dot(&d)).norm() < 1e-6);
            }
        }
    }

    /// The eye ray crosses a long edge near one end: the occlusion test
    /// must use that 3D point, not the middle (perspective).
    #[test]
    fn closest_point_of_a_segment_to_a_ray() {
        let a = Point3::new(0.0, 0.0, 0.0);
        let b = Point3::new(100.0, 0.0, 0.0);
        let o = Point3::new(20.0, -50.0, 30.0);
        let d = Vector3::new(0.0, 50.0, -30.0).normalize();
        let q = closest_on_segment(&a, &b, &o, &d);
        assert!((q - Point3::new(20.0, 0.0, 0.0)).norm() < 1e-9, "{q:?}");
        // Past the end: clamped.
        let o2 = Point3::new(150.0, -50.0, 30.0);
        assert!((closest_on_segment(&a, &b, &o2, &d) - b).norm() < 1e-9);
    }
}
