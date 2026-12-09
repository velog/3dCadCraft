//! The drawing environment (`docs/spec/4-drawings.md`, stage D1): the sheet
//! in the view (pan, zoom, views with their lines), Base View and Projected
//! View, the Drawing View and Edit Sheet dialogs, the browser tree and the
//! properties of a drawing. The model lives in `crate::drawing`.
//!
//! A view's lines are computed on a worker thread (`hlr::view_lines` on a
//! copy of the part) and cached by model signature and view direction; the
//! frame only draws what is ready.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Shape, Stroke, Vec2,
};

use super::CadCraftApp;
use super::icons::Icon;
use super::valuefield::ExprValue;
use crate::document::iprops::SectionParticipation as Sp;
use crate::document::{DocRef, DocumentData, DocumentKind};
use crate::drawing::hlr::{self, ViewLines};
use crate::drawing::sheet::{self as fmt, Prim, TitleField};
use crate::drawing::{
    self as drw, DisplayOptions, DrawingDocument, LinesJob, Orientation, ProjectDir,
    RecoveryOptions, SheetSize, ViewFrame, ViewKind, ViewOrientation, ViewStyle,
};

/// The distance a section's Depth starts with when it is turned to Distance
/// (model mm).
const DEFAULT_SECTION_DEPTH: f64 = 10.0;

/// Drawing commands of the ribbon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrwCmd {
    /// Place Views › Overlay View.
    Overlay,
    /// Symbols › Surface Texture / Feature Control Frame / Datum Identifier.
    Mark(super::drawing_gdt::MarkKind),
    /// Place Views › Base View.
    BaseView,
    /// Place Views › Projected View.
    ProjectedView,
    /// Place Views › New Sheet.
    NewSheet,
    /// Place Views › Edit Sheet.
    EditSheet,
    /// Place Views › Section.
    Section,
    /// Place Views › Detail.
    Detail,
    /// Place Views › Break.
    Break,
    /// Place Views › Break Out.
    BreakOut,
    /// Place Views › Auxiliary.
    Auxiliary,
    /// Place Views › Draft View (spec 4.12).
    DraftView,
    /// Place Views / Annotate › New Sketch (spec 4.12).
    StartSketch,
    /// Annotate › Center Mark.
    CenterMark,
    /// Annotate › Centerline.
    Centerline,
    /// Annotate › Dimension.
    Dimension,
    /// Annotate › Text.
    Text,
    /// Annotate › Leader Text.
    LeaderText,
    /// Annotate › Hole and Thread.
    HoleNote,
    /// Annotate › Bend Notes.
    BendNote,
    /// Annotate › Chamfer Note.
    ChamferNote,
    /// Annotate › Parts List.
    PartsList,
    /// Annotate › Table (a bend table on a flat pattern view, an empty
    /// table or one from a CSV file).
    Table,
    /// Annotate › Revision Table.
    RevisionTable,
    /// Annotate › Revision Tag.
    RevisionTag,
    /// Annotate › Revision Cloud.
    RevisionCloud,
    /// Annotate › Arrange Dimensions.
    Arrange,
    /// Annotate › Hole Table (View / Selection / Selected Feature).
    HoleTable(super::drawing_holetable::HtMode),
    /// Baseline / Chain / Ordinate Dimension; `true`: kept as a set.
    DimSet(crate::drawing::dimset::SetKind, bool),
    /// Annotate › Balloon.
    Balloon,
    /// Annotate › Auto Balloon.
    AutoBalloon,
    /// File › Export › PDF.
    ExportPdf,
    /// Annotate › Format › Edit Layers (the Style Editor on Layers).
    EditLayers,
    /// A command with its dialog and no logic yet (`drawing_planned`).
    Planned(super::drawing_planned::Planned),
}

/// What the sheet view shows: the sheet point at the middle and the zoom.
#[derive(Clone, Copy, Debug)]
pub(super) struct SheetCam {
    /// Sheet mm at the middle of the view.
    center: [f64; 2],
    /// Pixels per sheet mm.
    pub(super) zoom: f64,
    /// Fit the sheet on the next frame (Zoom All, a new sheet).
    fit: bool,
}

impl Default for SheetCam {
    fn default() -> Self {
        Self {
            center: [0.0, 0.0],
            zoom: 2.0,
            fit: true,
        }
    }
}

impl SheetCam {
    /// A camera on sheet point `center` at `zoom` pixels per mm.
    pub(super) fn at(center: [f64; 2], zoom: f64) -> Self {
        Self {
            center,
            zoom,
            fit: false,
        }
    }

    pub(super) fn to_screen(self, rect: Rect, p: [f64; 2]) -> Pos2 {
        let c = rect.center();
        Pos2::new(
            c.x + ((p[0] - self.center[0]) * self.zoom) as f32,
            c.y - ((p[1] - self.center[1]) * self.zoom) as f32,
        )
    }

    pub(super) fn to_sheet(self, rect: Rect, q: Pos2) -> [f64; 2] {
        let c = rect.center();
        [
            self.center[0] + f64::from(q.x - c.x) / self.zoom,
            self.center[1] - f64::from(q.y - c.y) / self.zoom,
        ]
    }
}

/// A running placement or annotation command.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum DrwTool {
    /// The Drawing View dialog is open for a new base view: a click on the
    /// sheet places it.
    Base,
    /// Projected View: the parent (picked, or the base just placed).
    Projected(Option<u32>),
    /// Center Mark: click circles.
    CenterMark,
    /// Centerline: the first circle (view, edge), then the second.
    Centerline(Option<(u32, String)>),
    /// General Dimension.
    Dimension(Box<super::drawing_annot::DimDraft>),
    /// Text: click where it goes.
    Text,
    /// Leader Text: the arrow's tip, then the text's place.
    LeaderText(Option<[f64; 2]>),
    /// Hole and Thread note: the hole's circle (view, edge), then the place.
    HoleNote(Option<(u32, String)>),
    /// Section View: parent, then the line, then the place.
    Section(super::drawing_section::SectionDraft),
    /// Detail View: parent, centre, radius, place.
    Detail(super::drawing_section::DetailDraft),
    /// Break: the view, then the two break lines.
    Break(super::drawing_break::BreakDraft),
    /// Break Out: a click on the view (its profile sketch opens).
    BreakOutView,
    /// Break Out: the profile drawn, the depth being set.
    BreakOut(super::drawing_breakout::BoDraft),
    /// Auxiliary View: an edge, then the place.
    Auxiliary(super::drawing_section::AuxDraft),
    /// New Sketch: a click on a view (its sketch) or on the sheet.
    StartSketch,
    /// Draft View: the dialog's values; a click places the view.
    DraftView(super::drawing_sketch::DraftDraft),
    /// Parts List: the source view (dialog), then the place.
    PartsList,
    /// Balloon: a component's edge (view, edge, where along it), then the
    /// balloon's place.
    Balloon(Option<(u32, String, f64)>),
    /// Auto Balloon: view and components (dialog).
    AutoBalloon,
    /// Bend Notes: click bend lines of flat pattern views.
    BendNote,
    /// Table: pick a flat pattern view, then place the bend table.
    BendTable,
    /// Baseline / Chain / Ordinate Dimension (Set).
    DimSet(super::drawing_dimset::DsDraft),
    /// Arrange Dimensions: the picked dimensions.
    Arrange(Vec<u32>),
    /// Hole Table: view, origin, holes, place.
    HoleTable(super::drawing_holetable::HtDraft),
    /// Chamfer Note: chamfer edge, reference edge, place.
    ChamferNote(super::drawing_chamfer::ChDraft),
    /// Surface Texture, Feature Control Frame, Datum Identifier.
    Mark(Box<super::drawing_gdt::MarkDraft>),
    /// Overlay View: the parent, then the representation (window).
    Overlay(super::drawing_overlay::OverlayDraft),
    /// Table: the general table follows the cursor.
    GeneralTable(crate::drawing::table::GeneralTable),
    /// Revision Table: the table follows the cursor; `true`: Revision Tag
    /// continues after it.
    RevisionTable(crate::drawing::revision::RevisionTable, bool),
    /// Revision Tag: the leader's arrow (view, sheet point) once picked.
    RevisionTag(Option<(u32, [f64; 2])>),
    /// Revision Cloud: the corners so far (sheet mm).
    RevisionCloud(Vec<[f64; 2]>),
    /// Symbols: the dialog's values and the leader's arrow tip once clicked.
    Symbol(Box<super::drawing_symbols::SymbolDialog>, Option<[f64; 2]>),
}

/// Tabs of the Drawing View dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DlgTab {
    Component,
    Model,
    Display,
    Recovery,
}

/// The Drawing View dialog (Base View, Edit View).
#[derive(Clone, Debug)]
pub(super) struct ViewDialog {
    /// `Some(id)`: Edit View of that view.
    pub(super) edit: Option<u32>,
    /// The view is a projected one (orientation from its parent).
    pub(super) projected: bool,
    tab: DlgTab,
    pub(super) model: Option<DocRef>,
    pub(super) orientation: ViewOrientation,
    pub(super) style: ViewStyle,
    style_from_base: bool,
    pub(super) scale: f64,
    scale_from_base: bool,
    /// The scale follows the model size until the user sets one.
    pub(super) auto_scale: bool,
    identifier: String,
    label_visible: bool,
    display: DisplayOptions,
    recovery: RecoveryOptions,
    /// Sheet Metal View (sheet metal parts).
    pub(super) sheet_metal: drw::SheetView,
    /// An assembly's representations.
    pub(super) reps: drw::ViewReps,
    /// The preview on the sheet: place, ViewCube, Custom View.
    pub(super) orient: super::drawing_orient::OrientUi,
}

/// The Edit Sheet dialog.
#[derive(Clone, Debug)]
pub(super) struct SheetDialog {
    index: usize,
    name: String,
    size: SheetSize,
    width: f64,
    height: f64,
    orientation: Orientation,
    revision: String,
    exclude_count: bool,
    exclude_print: bool,
    border: bool,
    title_block: bool,
}

/// Cache key of a view's lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct LinesKey {
    model: DocRef,
    signature: u64,
    frame: [i64; 6],
    /// Section / auxiliary alignment and cut (hash, 0 for plain views).
    aligned: u64,
    /// The flat pattern.
    flat: bool,
}

/// A broken view's lines and what they were made from.
struct BrokenLines {
    from: Arc<ViewLines>,
    breaks: Vec<crate::drawing::brk::ViewBreak>,
    scale: f64,
    lines: Arc<ViewLines>,
}

/// Drawing UI state of the app.
/// Mass, volume, area by model and body.
type PhysicalCache =
    std::cell::RefCell<HashMap<(crate::document::DocRef, String), (f64, f64, f64)>>;

/// An assembly's parts for section participation: the assembly's signature,
/// when they were read, the parts.
pub(super) type SecLeaves = (
    u64,
    std::time::Instant,
    Arc<Vec<super::drawing_participation::SecLeaf>>,
);

#[derive(Default)]
pub(super) struct DrwUi {
    /// Section participation: each assembly model's parts with their own
    /// settings, by the assembly's signature (spec 4.15).
    pub(super) sec_leaves: HashMap<(DocRef, drw::ViewReps), SecLeaves>,
    /// Overlay views' lines turned phantom, by view (from, to).
    pub(super) phantom: HashMap<u32, (Arc<ViewLines>, Arc<ViewLines>)>,
    pub cam: SheetCam,
    /// Selected view.
    pub sel: Option<u32>,
    pub(super) hover: Option<u32>,
    /// Dragged view and the grab offset (view centre − pointer, sheet mm).
    drag: Option<(u32, [f64; 2])>,
    pub tool: Option<DrwTool>,
    pub dialog: Option<ViewDialog>,
    pub sheet_dialog: Option<SheetDialog>,
    /// Edit Drawing Border Parameters (spec 4.13).
    pub border_dialog: Option<super::drawing_resources::BorderDialog>,
    /// The Sketch Symbols dialog.
    pub symbol_dialog: Option<super::drawing_symbols::SymbolDialog>,
    /// Save Title Block's name window.
    pub title_save: Option<super::drawing_resources::TitleSave>,
    /// Edit Property Fields of a sheet's title block.
    pub prompt_dialog: Option<super::drawing_resources::PromptDialog>,
    /// Mass, volume, area of a model by body (fields of drawing texts).
    pub physical: PhysicalCache,
    /// A definition's Rename window.
    pub res_rename: Option<super::drawing_resources::ResRename>,
    /// The Insert waiting for "replace what is on the sheet?".
    pub replace_ask: Option<super::drawing_resources::ResAction>,
    /// Finished lines.
    done: Arc<Mutex<HashMap<LinesKey, Arc<ViewLines>>>>,
    /// Jobs started (finished ones stay until the cache is cleared).
    running: HashSet<LinesKey>,
    /// Selected annotation.
    pub sel_ann: Option<u32>,
    /// This frame's orphaned annotations of the active sheet (id, why) for the Design Doctor.
    pub orphans: Vec<(u32, String)>,
    /// Annotation under the pointer.
    pub hover_ann: Option<u32>,
    /// Dragged annotation and the last pointer point (sheet mm).
    pub ann_drag: Option<(u32, [f64; 2])>,
    /// Which part of it the drag holds.
    pub ann_part: super::drawing_annot::DragPart,
    /// A section line's grip being dragged.
    pub section_drag: Option<super::drawing_section::SectionGrip>,
    /// Points the pointer rested on while drawing or dragging a section
    /// line (sheet mm, newest last): the cursor then snaps to the
    /// horizontal / vertical through them (point tracking).
    pub section_track: Vec<[f64; 2]>,
    /// The view sketch being edited (a section line).
    pub sketch: Option<Box<super::drawing_sketch::DrwSketch>>,
    /// A detail fence being dragged on its parent.
    pub fence_drag: Option<super::drawing_section::FenceGrip>,
    /// Broken views' lines: the computed lines, the breaks and the scale
    /// they were made from, and the result.
    broken: HashMap<u32, BrokenLines>,
    /// A break's lines being dragged.
    pub break_drag: Option<super::drawing_break::BreakGrip>,
    /// Edit Break is open.
    pub break_edit: Option<super::drawing_break::BreakEdit>,
    /// The break under the pointer at the last right click (view, break).
    menu_break: Option<(u32, usize)>,
    /// The break out under the pointer at the last right click.
    menu_break_out: Option<(u32, usize)>,
    /// The component of an assembly section view under the right click
    /// (its view and instance prefix, spec 4.15).
    menu_comp: Option<(u32, String)>,
    /// The Text window.
    pub text_dialog: Option<super::drawing_annot::TextDialog>,
    /// The PDF options window (kept until the file is written).
    pub pdf_dialog: Option<super::drawing_annot::PdfDialog>,
    /// The Style and Standard Editor.
    pub styles_editor: Option<super::drawing_styles::StylesEditor>,
    /// The dialog of a command without logic yet.
    pub planned: Option<super::drawing_planned::PlannedDialog>,
    /// Parts List, Balloon and Auto Balloon.
    pub bom: super::drawing_bom::BomUi,
    /// The Table dialog of a bend table.
    pub bend_table: Option<super::drawing_bend::BtDialog>,
    /// Edit Dimension.
    pub dim_edit: Option<super::drawing_dim::DimDialog>,
    /// Edit Hole Table.
    pub hole_table_edit: Option<super::drawing_holetable::HtEdit>,
    /// Edit Chamfer Note.
    pub chamfer_edit: Option<super::drawing_chamfer::ChEdit>,
    /// General tables and revisions.
    pub rev: super::drawing_revision::RevUi,
    /// This frame's measured values of the dimensions (id, mm).
    pub dim_values: Vec<(u32, f64)>,
    /// This frame's BOM tables of the active sheet.
    pub tables: Arc<crate::drawing::parts::Tables>,
    /// This frame's annotation look (from the drawing's styles).
    pub look: crate::drawing::style::AnnotationLook,
    /// This frame's visible and hidden line weights (mm).
    pub weights: [f64; 2],
    /// The sheet the camera was fitted to (index, size in µm): another
    /// sheet or a new size (Edit Sheet, Undo) fits again.
    fitted: Option<(usize, [i64; 2])>,
}

impl DrwUi {
    /// Forgets the running command and the selection (document change).
    pub(super) fn reset(&mut self) {
        self.sel = None;
        self.hover = None;
        self.drag = None;
        self.tool = None;
        self.dialog = None;
        self.sheet_dialog = None;
        self.sel_ann = None;
        self.hover_ann = None;
        self.ann_drag = None;
        self.text_dialog = None;
        self.pdf_dialog = None;
        self.styles_editor = None;
        self.planned = None;
        self.bom = Default::default();
        self.bend_table = None;
        self.dim_edit = None;
        self.hole_table_edit = None;
        self.chamfer_edit = None;
        self.rev = Default::default();
        self.cam.fit = true;
        self.fitted = None;
    }
}

const PAPER: Color32 = Color32::from_rgb(252, 252, 250);
const BACKDROP: Color32 = Color32::from_rgb(112, 118, 126);
const INK: Color32 = Color32::from_rgb(20, 20, 24);
const HIDDEN_INK: Color32 = Color32::from_rgb(70, 70, 80);
const SEL: Color32 = Color32::from_rgb(40, 120, 230);
const HOVER: Color32 = Color32::from_rgb(230, 120, 40);
const PREVIEW: Color32 = Color32::from_rgb(60, 140, 90);

fn quant(f: &ViewFrame) -> [i64; 6] {
    let q = |v: f64| (v * 1e6).round() as i64;
    [
        q(f.toward.x),
        q(f.toward.y),
        q(f.toward.z),
        q(f.up.x),
        q(f.up.y),
        q(f.up.z),
    ]
}

pub(super) fn hash_str(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// A view row of the browser: id, identifier, parent, model name, its
/// breaks and break outs, its sketches.
type TreeView = (
    u32,
    String,
    Option<u32>,
    String,
    Vec<TreeOp>,
    Vec<TreeSketch>,
);

/// The model column of a Draft View's browser row.
const DRAFT_ROW: &str = "Draft View";

/// A drawing sketch row of the browser: id, name, visible.
type TreeSketch = (u32, String, bool);

/// What a sketch row of the browser asks for.
#[derive(Clone, Copy)]
enum SketchAction {
    Edit,
    Visible(bool),
    Delete,
}

/// A sketch row (spec 4.12): double-click edits it; its menu has Edit
/// Sketch, Visibility and Delete.
fn sketch_row(
    ui: &mut egui::Ui,
    depth: usize,
    k: &TreeSketch,
    act: &mut Option<(u32, SketchAction)>,
) {
    ui.horizontal(|ui| {
        ui.add_space(depth as f32 * 14.0);
        super::panels::tree_icon(ui, Icon::StartSketch);
        let text = RichText::new(&k.1);
        let text = if k.2 { text } else { text.weak() };
        let r = ui.selectable_label(false, text);
        let r = if k.2 {
            r
        } else {
            r.on_hover_text("Hidden: right-click > Visibility shows it")
        };
        if r.double_clicked() {
            *act = Some((k.0, SketchAction::Edit));
        }
        r.context_menu(|ui| {
            if ui.button("Edit Sketch").clicked() {
                *act = Some((k.0, SketchAction::Edit));
                ui.close();
            }
            let mut on = k.2;
            if ui.checkbox(&mut on, "Visibility").clicked() {
                *act = Some((k.0, SketchAction::Visible(on)));
                ui.close();
            }
            if ui.button("Delete").clicked() {
                *act = Some((k.0, SketchAction::Delete));
                ui.close();
            }
        });
    });
}

/// A sheet in the browser: name, size, views, its own sketches, border and
/// title block shown.
type TreeSheet = (
    String,
    String,
    Vec<TreeView>,
    Vec<TreeSketch>,
    super::drawing_resources::SheetFormat,
);

/// A Break (`out` false) or Break Out under a view in the browser: its index
/// and whether it is suppressed.
#[derive(Clone, Copy)]
struct TreeOp {
    out: bool,
    k: usize,
    suppressed: bool,
}

/// What a Break / Break Out row of the browser asks for.
#[derive(Clone, Copy)]
enum OpAction {
    Edit,
    EditSketch,
    Suppress(bool),
    Delete,
}

/// A view drawn this frame.
pub(super) struct ShownView {
    pub id: u32,
    /// Sheet rectangle (lower left, upper right).
    pub lo: [f64; 2],
    pub hi: [f64; 2],
    pub lines: Option<Arc<ViewLines>>,
    pub position: [f64; 2],
    pub scale: f64,
    pub style: ViewStyle,
}

impl CadCraftApp {
    // ---- document access ---------------------------------------------------

    /// The active drawing.
    pub(super) fn drawing(&self) -> Option<&DrawingDocument> {
        match self.project.document(self.part_id).map(|d| &d.data) {
            Some(DocumentData::Drawing(d)) => Some(d),
            _ => None,
        }
    }

    /// Makes sheet `i` the active one.
    pub(super) fn activate_sheet(&mut self, i: usize) {
        if let Some(d) = self.drawing_mut() {
            d.active_sheet = i.min(d.sheets.len().saturating_sub(1));
        }
    }

    fn drawing_mut(&mut self) -> Option<&mut DrawingDocument> {
        match self.project.document_mut(self.part_id).map(|d| &mut d.data) {
            Some(DocumentData::Drawing(d)) => Some(d),
            _ => None,
        }
    }

    /// The active document is a drawing.
    pub(super) fn is_drawing(&self) -> bool {
        self.drawing().is_some()
    }

    /// Changes the active drawing after an Undo checkpoint `label`.
    pub(super) fn edit_drawing<R>(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut DrawingDocument) -> R,
    ) -> Option<R> {
        if !self.is_drawing() {
            return None;
        }
        self.checkpoint(label);
        let r = self.drawing_mut().map(f);
        self.scene_dirty = true;
        r
    }

    /// File → New Drawing: a drawing document in the open project (its
    /// parts are offered to the Base View); it becomes the active document.
    pub(super) fn new_drawing(&mut self) {
        self.checkpoint("New Drawing");
        let n = (1..)
            .find(|k| {
                let name = format!("Drawing{k}");
                !self.project.documents().iter().any(|d| d.name == name)
            })
            .unwrap_or(1);
        let name = format!("Drawing{n}");
        // The standard drawing template (spec 0.6c §3.3: New in this file).
        let n = self.standard_new_document(crate::document::DocumentKind::Drawing);
        let id = self.project.add_document(&name, n.data);
        if let Some(d) = self.project.document_mut(id) {
            d.properties = n.properties;
        }
        self.open_document_in_tab(id);
        self.file_status = Some(Ok(format!(
            "{name}: Place Views > Base View (BV) places a view of a part"
        )));
    }

    // ---- commands ------------------------------------------------------------

    /// Runs a drawing command.
    pub(super) fn drw_apply(&mut self, cmd: DrwCmd) {
        if !self.is_drawing() {
            return;
        }
        match cmd {
            DrwCmd::BaseView => self.open_base_view(),
            DrwCmd::ProjectedView => {
                self.drw.dialog = None;
                let parent = self.drw.sel;
                self.drw.tool = Some(DrwTool::Projected(parent));
            }
            DrwCmd::NewSheet => {
                self.edit_drawing("New Sheet", |d| d.new_sheet());
                self.drw.sel = None;
                self.drw.cam.fit = true;
            }
            DrwCmd::EditSheet => {
                let i = self.drawing().map_or(0, |d| d.active_sheet);
                self.open_sheet_dialog(i);
            }
            DrwCmd::Section => self.start_annotation(DrwTool::Section(Default::default())),
            DrwCmd::Detail => {
                let parent = self.drw.sel;
                self.start_annotation(DrwTool::Detail(Default::default()));
                if let Some(p) = parent {
                    self.drw.tool = Some(DrwTool::Detail(
                        super::drawing_section::DetailDraft::with_parent(p),
                    ));
                }
            }
            DrwCmd::Break => {
                let view = self.drw.sel;
                self.start_annotation(DrwTool::Break(
                    view.map(super::drawing_break::BreakDraft::with_view)
                        .unwrap_or_default(),
                ));
                self.drw.sel = view;
            }
            DrwCmd::BreakOut => match self.drw.sel {
                Some(view) => self.open_break_out_sketch(view),
                None => self.start_annotation(DrwTool::BreakOutView),
            },
            DrwCmd::Auxiliary => self.start_annotation(DrwTool::Auxiliary(Default::default())),
            DrwCmd::StartSketch => match self.drw.sel {
                Some(view) => self.new_drawing_sketch(Some(view)),
                None => self.start_annotation(DrwTool::StartSketch),
            },
            DrwCmd::Overlay => self.start_overlay(),
            DrwCmd::DraftView => {
                let draft = self.draft_view_defaults();
                self.start_annotation(DrwTool::DraftView(draft));
            }
            DrwCmd::CenterMark => self.start_annotation(DrwTool::CenterMark),
            DrwCmd::Centerline => self.start_annotation(DrwTool::Centerline(None)),
            DrwCmd::Dimension => self.start_annotation(DrwTool::Dimension(Default::default())),
            DrwCmd::Text => self.start_annotation(DrwTool::Text),
            DrwCmd::LeaderText => self.start_annotation(DrwTool::LeaderText(None)),
            DrwCmd::HoleNote => self.start_annotation(DrwTool::HoleNote(None)),
            DrwCmd::BendNote => self.start_annotation(DrwTool::BendNote),
            DrwCmd::ChamferNote => self.start_annotation(DrwTool::ChamferNote(Default::default())),
            DrwCmd::Mark(k) => self.start_mark(k),
            DrwCmd::PartsList => self.open_parts_list(),
            DrwCmd::Table => self.open_table(),
            DrwCmd::RevisionTable => self.open_revision_table(false),
            DrwCmd::RevisionTag => self.start_revision_tag(),
            DrwCmd::RevisionCloud => self.start_revision_cloud(),
            DrwCmd::Arrange => self.start_arrange(),
            DrwCmd::HoleTable(mode) => self.start_hole_table(mode),
            DrwCmd::DimSet(kind, set) => self.start_annotation(DrwTool::DimSet(
                super::drawing_dimset::DsDraft::new(kind, set),
            )),
            DrwCmd::Balloon => self.open_balloon(),
            DrwCmd::AutoBalloon => self.open_auto_balloon(),
            DrwCmd::ExportPdf => self.open_pdf_export(),
            DrwCmd::EditLayers => {
                let first = self
                    .drawing()
                    .and_then(|d| d.styles.layers.first().map(|l| l.name.clone()))
                    .unwrap_or_default();
                let mut ed = super::drawing_styles::StylesEditor::new();
                ed.kind = Some(crate::drawing::style::StyleType::Layers);
                ed.name = first;
                self.drw.styles_editor = Some(ed);
            }
            DrwCmd::Planned(super::drawing_planned::Planned::DefineTitleBlock) => {
                self.drw.tool = None;
                self.drw.dialog = None;
                self.define_title_block();
            }
            DrwCmd::Planned(super::drawing_planned::Planned::DefineBorder) => {
                self.drw.tool = None;
                self.drw.dialog = None;
                self.define_border(false);
            }
            DrwCmd::Planned(super::drawing_planned::Planned::DefineSymbol) => {
                self.drw.tool = None;
                self.drw.dialog = None;
                self.define_symbol();
            }
            DrwCmd::Planned(super::drawing_planned::Planned::SketchedSymbols) => {
                self.open_symbols(None);
            }
            DrwCmd::Planned(p) => {
                self.drw.tool = None;
                self.drw.dialog = None;
                self.drw.planned = Some(super::drawing_planned::PlannedDialog::new(p));
            }
        }
    }

    fn start_annotation(&mut self, tool: DrwTool) {
        self.drw.dialog = None;
        self.drw.sel = None;
        self.drw.sel_ann = None;
        self.drw.tool = Some(tool);
    }

    /// The parts a view can show: those of this project, then those of
    /// linked files already used by the drawing.
    fn drawing_models(&self) -> Vec<(DocRef, String)> {
        let mut out: Vec<(DocRef, String)> = self
            .project
            .documents()
            .iter()
            .filter(|d| matches!(d.data.kind(), DocumentKind::Part | DocumentKind::Assembly))
            .map(|d| (DocRef::local(d.id), d.name.clone()))
            .collect();
        if let Some(d) = self.drawing() {
            for r in d.references() {
                if r.library.is_some() && !out.iter().any(|(x, _)| *x == r) {
                    out.push((r, self.model_name(r)));
                }
            }
        }
        out
    }

    /// Display name of a model reference.
    fn model_name(&self, r: DocRef) -> String {
        match r.library {
            None => self
                .project
                .document(r.document)
                .map_or_else(|| "(missing)".into(), |d| d.name.clone()),
            Some(lib) => self
                .project
                .library(lib)
                .map_or_else(|| "(missing link)".into(), |l| l.path.clone()),
        }
    }

    fn open_base_view(&mut self) {
        let models = self.drawing_models();
        let model = self
            .drw
            .dialog
            .as_ref()
            .and_then(|d| d.model)
            .or_else(|| models.first().map(|m| m.0));
        let identifier = self.drawing().map_or_else(String::new, |d| {
            let used: Vec<&str> = d
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .map(|v| v.identifier.as_str())
                .collect();
            (1..)
                .map(|k| format!("VIEW{k}"))
                .find(|s| !used.contains(&s.as_str()))
                .unwrap_or_default()
        });
        self.drw.dialog = Some(ViewDialog {
            edit: None,
            projected: false,
            tab: DlgTab::Component,
            model,
            orientation: ViewOrientation::Front,
            style: ViewStyle::HiddenShown,
            style_from_base: false,
            scale: 1.0,
            scale_from_base: false,
            auto_scale: true,
            identifier,
            label_visible: true,
            display: DisplayOptions::default(),
            recovery: RecoveryOptions::default(),
            sheet_metal: drw::SheetView::Folded,
            reps: Default::default(),
            orient: Default::default(),
        });
        self.drw.tool = Some(DrwTool::Base);
        if model.is_none() {
            self.file_status = Some(Err(
                "Base View: this project has no part; Browse... links a part file".into(),
            ));
        }
    }

    /// Edit View of view `id` of the active sheet.
    fn open_edit_view(&mut self, id: u32) {
        let Some(d) = self.drawing() else {
            return;
        };
        let Some(sheet) = d.sheet() else {
            return;
        };
        let Some(v) = sheet.view(id) else {
            return;
        };
        if v.kind == ViewKind::Draft {
            self.open_draft_edit(id);
            return;
        }
        let (model, orientation) = match &v.kind {
            ViewKind::Base { model, orientation } => (Some(*model), *orientation),
            _ => (d.model_of(sheet, id), ViewOrientation::Front),
        };
        self.drw.dialog = Some(ViewDialog {
            edit: Some(id),
            projected: v.parent().is_some(),
            tab: DlgTab::Component,
            model,
            orientation,
            style: v.style,
            style_from_base: v.style_from_base,
            scale: v.scale,
            scale_from_base: v.scale_from_base,
            auto_scale: false,
            identifier: v.identifier.clone(),
            label_visible: v.label_visible,
            display: v.display,
            recovery: v.recovery,
            sheet_metal: v.sheet_metal,
            reps: v.reps,
            orient: Default::default(),
        });
        self.drw.tool = None;
    }

    fn open_sheet_dialog(&mut self, index: usize) {
        let Some(s) = self.drawing().and_then(|d| d.sheets.get(index)) else {
            return;
        };
        let (w, h) = s.size.landscape();
        self.drw.sheet_dialog = Some(SheetDialog {
            index,
            name: s.name.clone(),
            size: s.size,
            width: w,
            height: h,
            orientation: s.orientation,
            revision: s.revision.clone(),
            exclude_count: s.exclude_from_count,
            exclude_print: s.exclude_from_printing,
            border: s.border,
            title_block: s.title_block,
        });
    }

    /// Esc: closes the running drawing command.
    pub(super) fn drw_cancel(&mut self) -> bool {
        // Esc in a dimension with picks drops the picks first.
        if let Some(DrwTool::Dimension(d)) = &self.drw.tool
            && *d != Default::default()
        {
            self.drw.tool = Some(DrwTool::Dimension(Default::default()));
            return true;
        }
        // Esc in Custom View goes back to the orientation before it.
        if let Some(dlg) = &mut self.drw.dialog
            && let Some(cv) = dlg.orient.custom.take()
        {
            dlg.orientation = cv.before;
            return true;
        }
        if self.drw_open() {
            self.drw.tool = None;
            self.drw.sketch = None;
            self.drw.dialog = None;
            self.drw.sheet_dialog = None;
            self.drw.text_dialog = None;
            self.drw.pdf_dialog = None;
            self.drw.planned = None;
            self.drw.bend_table = None;
            self.drw.dim_edit = None;
            self.drw.hole_table_edit = None;
            self.drw.chamfer_edit = None;
            self.drw.rev.close();
            self.bom_cancel();
            true
        } else {
            false
        }
    }

    /// A drawing command or dialog is open.
    pub(super) fn drw_open(&self) -> bool {
        self.drw.tool.is_some()
            || self.drw.sketch.is_some()
            || self.drw.dialog.is_some()
            || self.drw.sheet_dialog.is_some()
            || self.drw.text_dialog.is_some()
            || self.drw.pdf_dialog.is_some()
            || self.drw.planned.is_some()
            || self.drw.bom.open()
            || self.drw.bend_table.is_some()
            || self.drw.dim_edit.is_some()
            || self.drw.hole_table_edit.is_some()
            || self.drw.chamfer_edit.is_some()
            || self.drw.rev.open()
    }

    /// Status-bar prompt.
    pub(super) fn drw_prompt(&self) -> String {
        if let Some(s) = &self.drw.sketch {
            return s.prompt();
        }
        if let Some(p) = &self.drw.planned {
            return p.prompt();
        }
        if let Some(p) = self.bom_prompt() {
            return p;
        }
        if let Some(p) = self.bend_table_prompt() {
            return p;
        }
        if let Some(p) = self.symbol_prompt() {
            return p;
        }
        if let Some(p) = self.rev_prompt() {
            return p;
        }
        if self.drw.chamfer_edit.is_some() {
            return "Edit Chamfer Note: the note's text with its values, then OK".into();
        }
        if self.drw.dim_edit.is_some() {
            return "Edit Dimension: the text, precision and tolerance of the dimension, then OK"
                .into();
        }
        match &self.drw.tool {
            Some(DrwTool::DimSet(d)) => d.prompt(),
            Some(DrwTool::Arrange(p)) => Self::arrange_prompt(p),
            Some(DrwTool::HoleTable(d)) => d.prompt(),
            Some(DrwTool::ChamferNote(d)) => d.prompt(),
            Some(DrwTool::Mark(d)) => d.prompt(),
            Some(DrwTool::Overlay(d)) => d.prompt().into(),
            Some(DrwTool::CenterMark) => "Center Mark: click circles or arcs (Esc ends)".into(),
            Some(DrwTool::Centerline(None)) => "Centerline: click the first circle".into(),
            Some(DrwTool::Centerline(Some(_))) => {
                "Centerline: click the second circle of the same view".into()
            }
            Some(DrwTool::Dimension(d)) if d.crossing() => {
                "Dimension: click the second line of the intersection".into()
            }
            Some(DrwTool::Dimension(_)) => "Dimension: click an edge, a circle, two points, three points or two edges for an angle, then click where the dimension goes; right click: Dimension Type, Intersection (Esc ends)".into(),
            Some(DrwTool::Text) => "Text: click where the text goes".into(),
            Some(DrwTool::LeaderText(None)) => "Leader Text: click where the arrow points".into(),
            Some(DrwTool::LeaderText(Some(_))) => "Leader Text: click where the text goes".into(),
            Some(DrwTool::HoleNote(None)) => "Hole and Thread: click a hole's circle in a view".into(),
            Some(DrwTool::HoleNote(Some(_))) => "Hole and Thread: click where the note goes (Esc ends)".into(),
            Some(DrwTool::Section(d)) => d.prompt().into(),
            Some(DrwTool::Detail(d)) => d.prompt().into(),
            Some(DrwTool::Break(d)) => d.prompt().into(),
            Some(DrwTool::BreakOutView) => {
                "Break Out: click the view (a sketch opens for the profile)".into()
            }
            Some(DrwTool::BreakOut(d)) => d.prompt().into(),
            Some(DrwTool::Auxiliary(d)) => d.prompt().into(),
            Some(DrwTool::StartSketch) => {
                "New Sketch: click a view (the sketch moves and scales with it) or the sheet".into()
            }
            Some(DrwTool::DraftView(d)) if d.edit.is_some() => {
                "Edit View: the draft view's identifier, scale and label, then OK".into()
            }
            Some(DrwTool::DraftView(_)) => {
                "Draft View: set the identifier and scale, then click where the view goes".into()
            }
            Some(DrwTool::BendNote) => {
                "Bend Notes: click bend lines of a flat pattern view (Esc ends)".into()
            }
            // Their prompts come from `bom_prompt` above.
            Some(
                DrwTool::PartsList | DrwTool::Balloon(_) | DrwTool::AutoBalloon | DrwTool::BendTable,
            ) => String::new(),
            // Their prompts come from `rev_prompt` above.
            Some(
                DrwTool::GeneralTable(_)
                | DrwTool::RevisionTable(..)
                | DrwTool::RevisionTag(_)
                | DrwTool::RevisionCloud(_)
                | DrwTool::Symbol(..),
            ) => String::new(),
            Some(DrwTool::Base) => {
                if self.drw.dialog.as_ref().is_some_and(|d| d.orient.custom.is_some()) {
                    "Custom View: drag on the sheet to orbit, Rotate at Angle turns by steps, Finish Custom View ends".into()
                } else {
                    "Base View: drag the preview to move it, the View Cube turns it, a corner scales it, the triangles add projected views; OK places it".into()
                }
            }
            Some(DrwTool::Projected(None)) => "Projected View: select the parent view".into(),
            Some(DrwTool::Projected(Some(_))) => {
                "Projected View: click beside the view for an orthographic view, diagonally for an isometric one (Esc ends)".into()
            }
            None if self.orient_active() => {
                "Edit View: the View Cube turns the view, a corner scales it; OK applies".into()
            }
            None if self.drw.sel_ann.is_some() => {
                "Drag a dimension, note, parts list or balloon to move it, Delete removes it, double-click edits it".into()
            }
            None if self.drw.sel.is_some() => {
                "Drag the view to move it, double-click to edit it, Delete removes it".into()
            }
            None => "Place Views > Base View (BV) places a view of a part or an assembly".into(),
        }
    }

    // ---- view lines ------------------------------------------------------------

    /// The lines of `model` seen in `frame` (aligned / cut for section and
    /// auxiliary views): from the cache, else computed — on a worker when
    /// `ctx` is given (`None` until it is done), here when it is `None`
    /// (export).
    pub(super) fn view_lines(
        &mut self,
        ctx: Option<&egui::Context>,
        model: DocRef,
        frame: &ViewFrame,
        aligned: Option<Box<hlr::Aligned>>,
        flat: bool,
        reps: drw::ViewReps,
    ) -> Option<Arc<ViewLines>> {
        let sig = match self.assembly_signature(model, reps) {
            Some(s) => s,
            None => self.with_part(model, |p| p.body_signature())?,
        };
        let key = LinesKey {
            model,
            signature: hash_str(&sig),
            frame: quant(frame),
            aligned: aligned
                .as_ref()
                .map_or(0, |a| hash_str(&format!("{a:.6?}"))),
            flat,
        };
        if let Ok(done) = self.drw.done.lock()
            && let Some(l) = done.get(&key)
        {
            return Some(l.clone());
        }
        let Some(ctx) = ctx else {
            let job = self.model_job(model, flat, reps)?;
            let lines = Arc::new(hlr::view_lines_with(
                &job.model(),
                frame,
                aligned.as_deref(),
            ));
            if let Ok(mut done) = self.drw.done.lock() {
                done.insert(key, lines.clone());
            }
            self.drw.running.insert(key);
            return Some(lines);
        };
        if self.drw.running.insert(key) {
            let job = self.model_job(model, flat, reps)?;
            let done = self.drw.done.clone();
            let ctx = ctx.clone();
            let frame = *frame;
            let spawned = std::thread::Builder::new()
                .name("drawing-view".into())
                .spawn(move || {
                    let t = std::time::Instant::now();
                    let lines = job.lines(&frame, aligned.as_deref());
                    log::info!(
                        "drawing view: {} visible, {} hidden pieces, {} cut faces in {:.0} ms",
                        lines.visible.len(),
                        lines.hidden.len(),
                        lines.section.len(),
                        t.elapsed().as_secs_f64() * 1e3
                    );
                    if let Ok(mut d) = done.lock() {
                        if d.len() > 256 {
                            d.clear();
                        }
                        d.insert(key, Arc::new(lines));
                    }
                    ctx.request_repaint();
                });
            if let Err(e) = spawned {
                log::error!("drawing view: no worker thread: {e}");
            }
        }
        None
    }

    /// The lines of a job (detail views from their parent's lines).
    pub(super) fn job_lines(
        &mut self,
        ctx: Option<&egui::Context>,
        job: &LinesJob,
        done: &HashMap<u32, Arc<ViewLines>>,
    ) -> Option<Arc<ViewLines>> {
        match job {
            LinesJob::Model {
                model,
                frame,
                aligned,
                flat,
                reps,
            } => self.view_lines(ctx, *model, frame, aligned.clone(), *flat, *reps),
            LinesJob::Detail { parent, fence } => done
                .get(parent)
                .map(|l| Arc::new(hlr::clip_fence(l, fence))),
        }
    }

    /// The lines of every view of sheet `i` that has them now (parents
    /// before their detail views).
    pub(super) fn sheet_lines(
        &mut self,
        ctx: Option<&egui::Context>,
        doc: &DrawingDocument,
        i: usize,
    ) -> HashMap<u32, Arc<ViewLines>> {
        let mut out = HashMap::new();
        let Some(sheet) = doc.sheets.get(i) else {
            return out;
        };
        // Draft views: no model, the extent of their sketches (spec 4.12).
        for v in &sheet.views {
            if let Some(l) = doc.draft_lines(sheet, v.id) {
                out.insert(v.id, Arc::new(l));
            }
        }
        let mut jobs: Vec<(u32, LinesJob)> = sheet
            .views
            .iter()
            .filter_map(|v| Some((v.id, doc.lines_job(sheet, v.id)?)))
            .collect();
        for (id, job) in &mut jobs {
            self.fill_participation(sheet, *id, job);
        }
        // Detail views wait for their parent (a few rounds for chains).
        for _ in 0..8 {
            let mut left = Vec::new();
            for (id, job) in jobs {
                match self.job_lines(ctx, &job, &out) {
                    Some(l) => {
                        // An overlay is centred where its parent is (its own
                        // extent differs: the parts stand elsewhere).
                        let parent = sheet.view(id).and_then(|v| match v.kind {
                            ViewKind::Overlay { parent, .. } => Some(parent),
                            _ => None,
                        });
                        match parent {
                            None => {
                                out.insert(id, l);
                            }
                            Some(p) => match out.get(&p).map(|pl| pl.center()) {
                                Some(c) => {
                                    let l = self.overlay_lines(id, l, c);
                                    out.insert(id, l);
                                }
                                None => left.push((id, job)),
                            },
                        }
                    }
                    None => left.push((id, job)),
                }
            }
            if left.is_empty() {
                break;
            }
            jobs = left;
        }
        // Break views: the removed stretches clipped out (after the jobs,
        // so children are made from the whole view).
        for v in &sheet.views {
            if v.breaks.is_empty() {
                continue;
            }
            let Some(l) = out.get(&v.id).cloned() else {
                continue;
            };
            let scale = doc.effective(sheet, v.id).map_or(v.scale, |(s, _)| s);
            let hit =
                self.drw.broken.get(&v.id).filter(|b| {
                    Arc::ptr_eq(&b.from, &l) && b.breaks == v.breaks && b.scale == scale
                });
            let lines = match hit {
                Some(b) => b.lines.clone(),
                None => {
                    let lines = Arc::new(crate::drawing::brk::apply(&l, &v.breaks, scale));
                    self.drw.broken.insert(
                        v.id,
                        BrokenLines {
                            from: l,
                            breaks: v.breaks.clone(),
                            scale,
                            lines: lines.clone(),
                        },
                    );
                    lines
                }
            };
            out.insert(v.id, lines);
        }
        out
    }

    /// Every view of the active sheet with its lines and sheet rectangle.
    pub(super) fn shown_views(&mut self, ctx: &egui::Context) -> Vec<ShownView> {
        let Some(d) = self.drawing().cloned() else {
            return Vec::new();
        };
        let i = d.active_sheet;
        let lines = self.sheet_lines(Some(ctx), &d, i);
        // Section lines follow the model edges their points are tied to
        // (derived from the model, like a sketch's projected geometry).
        if let Some(dm) = self.drawing_mut()
            && dm.follow_section_lines(i, &|id| lines.get(&id).cloned())
        {
            ctx.request_repaint();
        }
        let Some(sheet) = d.sheet() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for v in &sheet.views {
            let (scale, style) = d.effective(sheet, v.id).unwrap_or((v.scale, v.style));
            let l = lines.get(&v.id).cloned();
            let m = 3.0;
            let (lo, hi) = match &l {
                Some(l) => {
                    let pl = crate::drawing::annot::Placement {
                        position: v.position,
                        scale,
                        center: l.center(),
                        breaks: l.breaks,
                    };
                    let (a, b) = (pl.to_sheet(l.min), pl.to_sheet(l.max));
                    ([a[0] - m, a[1] - m], [b[0] + m, b[1] + m])
                }
                None => (
                    [v.position[0] - 20.0, v.position[1] - 15.0],
                    [v.position[0] + 20.0, v.position[1] + 15.0],
                ),
            };
            out.push(ShownView {
                id: v.id,
                lo,
                hi,
                lines: l,
                position: v.position,
                scale,
                style,
            });
        }
        out
    }

    // ---- the sheet view ----------------------------------------------------------

    /// The central area while a drawing is active.
    pub(super) fn drawing_viewport(&mut self, ui: &mut egui::Ui) {
        let (rect, response) = ui.allocate_exact_size(ui.available_size(), Sense::click_and_drag());
        self.viewport_rect = rect;
        let ctx = ui.ctx().clone();
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, BACKDROP);
        let Some((sheet_w, sheet_h, active)) = self
            .drawing()
            .and_then(|d| d.sheet().map(|s| (s.dims(), d.active_sheet)))
            .map(|((w, h), i)| (w, h, i))
        else {
            return;
        };
        // This frame's look and line weights from the drawing's styles.
        if let Some(d) = self.drawing() {
            let st = &d.styles;
            let look = st.look();
            let weights = [
                st.layer(&st.defaults.visible_layer).weight,
                st.layer(&st.defaults.hidden_layer).weight,
            ];
            self.drw.look = look;
            self.drw.weights = weights;
        }
        // Fit on request and when another sheet becomes active.
        let fit_key = (active, [(sheet_w * 1e3) as i64, (sheet_h * 1e3) as i64]);
        if self.drw.cam.fit || self.drw.fitted != Some(fit_key) {
            let z =
                (f64::from(rect.width()) / sheet_w).min(f64::from(rect.height()) / sheet_h) * 0.94;
            self.drw.cam = SheetCam {
                center: [sheet_w * 0.5, sheet_h * 0.5],
                zoom: z.max(0.05),
                fit: false,
            };
            self.drw.fitted = Some(fit_key);
        }
        // Zoom at the pointer, pan with the middle button.
        let pointer = response.hover_pos();
        if let Some(p) = pointer {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                let before = self.drw.cam.to_sheet(rect, p);
                self.drw.cam.zoom =
                    (self.drw.cam.zoom * f64::from((scroll * 0.0015).exp())).clamp(0.05, 200.0);
                let after = self.drw.cam.to_sheet(rect, p);
                self.drw.cam.center[0] += before[0] - after[0];
                self.drw.cam.center[1] += before[1] - after[1];
            }
        }
        if response.dragged_by(egui::PointerButton::Middle) {
            let d = response.drag_delta();
            self.drw.cam.center[0] -= f64::from(d.x) / self.drw.cam.zoom;
            self.drw.cam.center[1] += f64::from(d.y) / self.drw.cam.zoom;
        }
        let cam = self.drw.cam;
        let to = |p: [f64; 2]| cam.to_screen(rect, p);

        // Paper with a shadow.
        let paper = Rect::from_two_pos(to([0.0, 0.0]), to([sheet_w, sheet_h]));
        painter.rect_filled(
            paper.translate(Vec2::new(4.0, 4.0)),
            0.0,
            Color32::from_black_alpha(70),
        );
        painter.rect_filled(paper, 0.0, PAPER);

        // Border and title block, on the border layer.
        let inks = self.layer_inks();
        if let Some(ink) = inks.border {
            let prims = self.format_prims_active();
            super::drawing_annot::paint_prims(&painter, &cam, rect, &prims, ink);
        }

        // Views.
        let views = self.shown_views(&ctx);
        let at_sheet = pointer.map(|p| cam.to_sheet(rect, p));
        let hit = |q: [f64; 2]| {
            views
                .iter()
                .rev()
                .find(|v| q[0] >= v.lo[0] && q[0] <= v.hi[0] && q[1] >= v.lo[1] && q[1] <= v.hi[1])
                .map(|v| v.id)
        };
        self.drw.hover = at_sheet.and_then(hit);
        for v in &views {
            draw_view_inks(
                &painter,
                &cam,
                rect,
                v,
                inks.visible,
                inks.hidden,
                self.drw.weights,
            );
            let frame_color = if self.drw.sel == Some(v.id) {
                Some(SEL)
            } else if self.drw.hover == Some(v.id)
                && self.drw.drag.is_none()
                && !self.orient_active()
            {
                Some(HOVER)
            } else {
                None
            };
            if let Some(c) = frame_color {
                dashed_rect(&painter, to(v.lo), to(v.hi), c);
            }
            if v.lines.is_none() {
                painter.text(
                    to(v.position),
                    Align2::CENTER_CENTER,
                    "Computing view...",
                    FontId::proportional(13.0),
                    HIDDEN_INK,
                );
            }
        }
        // Hatching, section lines, detail fences, labels (as on paper).
        if let Some(d) = self.drawing() {
            let map: HashMap<u32, (crate::drawing::annot::Placement, &ViewLines)> = views
                .iter()
                .filter_map(|v| {
                    let l = v.lines.as_deref()?;
                    Some((
                        v.id,
                        (
                            crate::drawing::annot::Placement {
                                position: v.position,
                                scale: v.scale,
                                center: l.center(),
                                breaks: l.breaks,
                            },
                            l,
                        ),
                    ))
                })
                .collect();
            let extras =
                crate::drawing::render::view_extras(d, d.active_sheet, &|id| map.get(&id).copied());
            super::drawing_annot::paint_prims_styled(&painter, &cam, rect, &extras, INK);
            // Drawing sketches (the one being edited draws itself).
            let editing = self.drw.sketch.as_ref().and_then(|s| s.editing());
            let props = self.field_props(d, d.active_sheet);
            let sketches = crate::drawing::render::sketch_prims_with(
                d,
                d.active_sheet,
                &|id| map.get(&id).copied(),
                editing,
                &|f| props.get(f),
            );
            super::drawing_annot::paint_prims_styled(&painter, &cam, rect, &sketches, INK);
        }

        // Annotations (parts lists and balloons read this frame's BOM).
        if let Some(d) = self.drawing().cloned() {
            self.drw.tables = Arc::new(self.bom_tables(&d, d.active_sheet));
        }
        let anns = self.shown_annotations(&views);
        self.drw.orphans = anns
            .iter()
            .filter_map(|a| a.why.clone().map(|w| (a.id(), w)))
            .collect();
        self.bend_table_sync(&views);
        self.drw.dim_values = anns
            .iter()
            .filter_map(|a| a.value.map(|v| (a.id(), v)))
            .collect();
        self.paint_annotations(&painter, rect, &anns);

        // A planned command's selector takes the clicks.
        let planned_sel = self
            .drw
            .planned
            .as_ref()
            .is_some_and(|d| d.active.is_some());
        if planned_sel
            && response.clicked()
            && let Some(p) = pointer
        {
            let wants_view = self.drw.planned.as_ref().is_some_and(|d| d.wants_view());
            let geo = if wants_view {
                None
            } else {
                self.geometry_under(&views, rect, p)
            };
            let what = match geo {
                Some(g) => g.describe(),
                None => match self.drw.hover {
                    Some(id) => format!("View {id}"),
                    None => {
                        let q = cam.to_sheet(rect, p);
                        format!("Sheet ({:.1}, {:.1})", q[0], q[1])
                    }
                },
            };
            if let Some(dlg) = &mut self.drw.planned {
                dlg.pick(what);
            }
        }
        // A view sketch takes the sheet view while it is open.
        self.break_edit_ui(&ctx);
        let sketching = self.drw.sketch.is_some();
        if sketching {
            self.view_sketch_ui(&painter, rect, &response, &views);
        }
        // The running command.
        match self.drw.tool.clone() {
            _ if sketching => {}
            Some(DrwTool::Base) => self.orient_tool(&ctx, &painter, rect, &response),
            Some(DrwTool::Projected(parent)) => {
                self.projected_place(&ctx, &painter, rect, &response, at_sheet, parent, &views)
            }
            Some(DrwTool::Section(_) | DrwTool::Detail(_) | DrwTool::Auxiliary(_)) => {
                self.child_view_tool(&ctx, &painter, rect, &response, &views)
            }
            Some(DrwTool::Break(_)) => self.break_tool(&ctx, &painter, rect, &response, &views),
            Some(DrwTool::BreakOutView) => {
                if response.clicked()
                    && let Some(id) = self.drw.hover
                {
                    self.open_break_out_sketch(id);
                }
            }
            Some(DrwTool::StartSketch) => {
                if response.clicked() {
                    self.new_drawing_sketch(self.drw.hover);
                }
            }
            Some(DrwTool::DraftView(_)) => self.draft_view_tool(&ctx, &painter, rect, &response),
            Some(DrwTool::BreakOut(_)) => {
                self.break_out_tool(&ctx, &painter, rect, &response, &views)
            }
            Some(DrwTool::PartsList | DrwTool::Balloon(_) | DrwTool::AutoBalloon) => {
                self.bom_tool(&painter, rect, &response, &views)
            }
            Some(DrwTool::BendNote) => self.bend_note_tool(&painter, rect, &response, &views),
            Some(DrwTool::BendTable) => self.bend_table_tool(&painter, rect, &response, &views),
            Some(DrwTool::DimSet(_)) => self.dim_set_tool(&painter, rect, &response, &views),
            Some(DrwTool::Arrange(_)) => self.arrange_tool(&painter, rect, &response, &views),
            Some(DrwTool::HoleTable(_)) => self.hole_table_tool(&painter, rect, &response, &views),
            Some(DrwTool::ChamferNote(_)) => {
                self.chamfer_note_tool(&painter, rect, &response, &views)
            }
            Some(DrwTool::GeneralTable(_) | DrwTool::RevisionTable(..)) => {
                self.rev_table_tool(&painter, rect, &response)
            }
            Some(DrwTool::RevisionTag(_)) => {
                self.revision_tag_tool(&painter, rect, &response, &views)
            }
            Some(DrwTool::RevisionCloud(_)) => {
                self.revision_cloud_tool(&painter, rect, &response, &views)
            }
            Some(DrwTool::Symbol(..)) => self.symbol_tool(&painter, rect, &response),
            Some(DrwTool::Overlay(_)) => self.overlay_tool(&response),
            Some(DrwTool::Mark(_)) => self.mark_tool(&painter, rect, &response, &views),
            Some(_) => self.annotation_tool(&painter, rect, &response, &views),
            None if planned_sel => {}
            // Edit View of a base view: its preview and ViewCube.
            None if self.orient_active() => self.orient_tool(&ctx, &painter, rect, &response),
            None => {
                if !self.break_grips(&painter, rect, &response, &views)
                    && !self.detail_fence_grips(&painter, rect, &response, &views)
                    && !self.section_line_grips(&painter, rect, &response, &views)
                    && !self.annotation_select(rect, &response, &anns, &views)
                {
                    self.sheet_select(rect, &response, at_sheet, &views);
                }
            }
        }
        // Rule 21: a command with inputs opens Next / Back on the right click,
        // its old right-click action being the menu's Done / Restart; the
        // others act at once. A dimension with a pick has its own menu.
        let stepped = self.drw.tool.as_ref().is_some_and(|t| {
            super::drawing_steps::tool_steps(t).is_some()
                && !matches!(t, DrwTool::Dimension(d) if **d != Default::default())
        }) && !sketching;
        if response.secondary_clicked() && self.drw.tool.is_some() && !stepped {
            self.drw_right_click(&views);
        }
        if stepped {
            let label = match &self.drw.tool {
                Some(
                    DrwTool::Centerline(Some(_))
                    | DrwTool::HoleNote(Some(_))
                    | DrwTool::LeaderText(Some(_))
                    | DrwTool::Balloon(Some(_)),
                ) => "Restart",
                _ => "Done",
            };
            let mut done = false;
            response.context_menu(|ui| done = self.drw_step_menu(ui, label));
            if done {
                self.drw_right_click(&views);
            }
        }
        // Keys over the sheet (a view sketch reads its own).
        if !sketching && (response.hovered() || response.has_focus()) {
            let (del, esc) = ui.input(|i| {
                (
                    i.key_pressed(egui::Key::Delete),
                    i.key_pressed(egui::Key::Escape),
                )
            });
            if esc {
                if !self.drw_cancel() {
                    self.drw.sel = None;
                }
            } else if del && self.drw.tool.is_none() {
                if let Some(id) = self.drw.sel_ann {
                    self.delete_annotation(id);
                } else if let Some(id) = self.drw.sel {
                    self.delete_drawing_view(id);
                }
            }
        }
    }

    fn format_prims_active(&self) -> Vec<Prim> {
        let Some(d) = self.drawing() else {
            return Vec::new();
        };
        let i = d.active_sheet;
        let values = self.title_values(d, i);
        let get = |f: TitleField| {
            values
                .iter()
                .find(|(k, _)| *k == f)
                .map(|(_, v)| v.clone())
                .unwrap_or_default()
        };
        let mut out = fmt::format_prims(d, i, &get);
        // A definition being edited draws itself.
        let editing = self.drw.sketch.as_ref().map(|s| s.owner);
        let props = self.field_props(d, i);
        if editing != Some(super::drawing_sketch::SketchFor::Border) {
            out.extend(crate::drawing::resources::border_def_prims(d, i, &|f| {
                props.get(f)
            }));
        }
        if editing != Some(super::drawing_sketch::SketchFor::TitleBlock) {
            out.extend(crate::drawing::resources::title_prims(d, i, &|f| {
                props.get(f)
            }));
        }
        out
    }

    /// The title block's fields of sheet `i`: the drawing's Properties and
    /// those of the model of the sheet's first view.
    pub(super) fn title_values(&self, d: &DrawingDocument, i: usize) -> Vec<(TitleField, String)> {
        let model = d.sheets.get(i).and_then(|s| d.source_model(s));
        let drawing_props = self
            .project
            .document(self.part_id)
            .map(|x| x.properties.clone());
        let model_props = model.and_then(|m| self.model_properties(m));
        let material = model.map(|m| {
            self.with_part(m, |p| p.material.clone())
                .flatten()
                .unwrap_or_else(|| "Generic".to_string())
        });
        let dp = |k: &str| {
            drawing_props
                .as_ref()
                .map_or(String::new(), |p| p.get(k).to_string())
        };
        let mp = |k: &str| {
            model_props
                .as_ref()
                .map_or(String::new(), |(p, _)| p.get(k).to_string())
        };
        let name = model_props
            .as_ref()
            .map_or(String::new(), |(_, n)| n.clone());
        let first = |a: String, b: String| if a.is_empty() { b } else { a };
        TitleField::ALL
            .into_iter()
            .map(|f| {
                let v = match f {
                    TitleField::Title => first(first(mp("title"), mp("description")), name.clone()),
                    TitleField::PartNumber => first(mp("part_number"), name.clone()),
                    TitleField::Designer => first(dp("designer"), dp("author")),
                    TitleField::CheckedBy => dp("checked_by"),
                    TitleField::Date => dp("creation_date"),
                    TitleField::Material => material.clone().unwrap_or_default(),
                    TitleField::Company => dp("company"),
                    TitleField::Revision => mp("revision"),
                    TitleField::ApprovedBy => dp("eng_approved_by"),
                    TitleField::ApprovedDate => dp("eng_approved_date"),
                };
                (f, v)
            })
            .collect()
    }

    /// Places the dialog's base view at `at` and continues with Projected
    /// View from it.
    fn place_base_view(&mut self, dlg: &ViewDialog, at: [f64; 2], scale: f64) {
        let Some(model) = dlg.model else {
            return;
        };
        let id = self.edit_drawing("Base View", |d| {
            let id = d.add_base_view(model, dlg.orientation, snap(at), scale, dlg.style)?;
            if let Some(v) = d.sheet_mut().and_then(|s| s.view_mut(id)) {
                v.identifier = dlg.identifier.clone();
                v.label_visible = dlg.label_visible;
                v.display = dlg.display;
                v.recovery = dlg.recovery;
                v.sheet_metal = dlg.sheet_metal;
                v.reps = dlg.reps;
            }
            // Projected views added with the preview's triangles.
            let base = d.sheet()?.view(id)?.position;
            for t in &dlg.orient.targets {
                let off = [t[0] - at[0], t[1] - at[1]];
                d.add_projected_view(id, snap([base[0] + off[0], base[1] + off[1]]));
            }
            Some(id)
        });
        if let Some(Some(id)) = id {
            self.drw.dialog = None;
            self.drw.sel = Some(id);
            self.drw.tool = Some(DrwTool::Projected(Some(id)));
            self.file_status = Some(Ok(
                "Base View placed: click beside it for projected views, Esc or right-click ends"
                    .into(),
            ));
        } else {
            self.history.cancel();
        }
    }

    /// Projected View: pick the parent, then each click places a view.
    #[allow(clippy::too_many_arguments)]
    fn projected_place(
        &mut self,
        ctx: &egui::Context,
        painter: &egui::Painter,
        rect: Rect,
        response: &egui::Response,
        at: Option<[f64; 2]>,
        parent: Option<u32>,
        views: &[ShownView],
    ) {
        let Some(parent) = parent else {
            if response.clicked()
                && let Some(id) = self.drw.hover
            {
                self.drw.tool = Some(DrwTool::Projected(Some(id)));
                self.drw.sel = Some(id);
            }
            return;
        };
        let Some(at) = at else {
            return;
        };
        let Some(pv) = views.iter().find(|v| v.id == parent) else {
            self.drw.tool = Some(DrwTool::Projected(None));
            return;
        };
        let Some((frame, model, projection, flat, reps)) = self.drawing().and_then(|d| {
            let s = d.sheet()?;
            Some((
                d.frame_of(s, parent)?,
                d.model_of(s, parent)?,
                d.standard.projection,
                d.flat_of(s, parent),
                d.reps_of(s, parent),
            ))
        }) else {
            return;
        };
        let Some(dir) = ProjectDir::from_offset(at[0] - pv.position[0], at[1] - pv.position[1])
        else {
            return;
        };
        // Not over the parent itself.
        if at[0] >= pv.lo[0] && at[0] <= pv.hi[0] && at[1] >= pv.lo[1] && at[1] <= pv.hi[1] {
            return;
        }
        let mut pos = at;
        match dir {
            ProjectDir::Left | ProjectDir::Right => pos[1] = pv.position[1],
            ProjectDir::Up | ProjectDir::Down => pos[0] = pv.position[0],
            ProjectDir::Iso(..) => {}
        }
        let f = frame.projected(dir, projection);
        let to = |p| self.drw.cam.to_screen(rect, p);
        painter.line_segment(
            [to(pv.position), to(pos)],
            Stroke::new(1.0, PREVIEW.gamma_multiply(0.6)),
        );
        if let Some(lines) = self.view_lines(Some(ctx), model, &f, None, flat, reps) {
            let v = ShownView {
                id: 0,
                lo: pos,
                hi: pos,
                lines: Some(lines),
                position: pos,
                scale: pv.scale,
                style: pv.style,
            };
            draw_view_colored(painter, &self.drw.cam, rect, &v, PREVIEW, self.drw.weights);
        }
        if response.clicked() {
            let placed =
                self.edit_drawing("Projected View", |d| d.add_projected_view(parent, snap(at)));
            if let Some(Some(id)) = placed {
                self.drw.sel = Some(id);
            } else {
                self.history.cancel();
            }
        }
    }

    /// No command: select, drag, double-click to edit, right-click menu.
    fn sheet_select(
        &mut self,
        rect: Rect,
        response: &egui::Response,
        at: Option<[f64; 2]>,
        views: &[ShownView],
    ) {
        let cam = self.drw.cam;
        if response.drag_started_by(egui::PointerButton::Primary) {
            let origin = response
                .ctx
                .input(|i| i.pointer.press_origin())
                .map(|p| cam.to_sheet(rect, p));
            let id = origin.and_then(|q| {
                views
                    .iter()
                    .rev()
                    .find(|v| {
                        q[0] >= v.lo[0] && q[0] <= v.hi[0] && q[1] >= v.lo[1] && q[1] <= v.hi[1]
                    })
                    .map(|v| (v.id, [v.position[0] - q[0], v.position[1] - q[1]]))
            });
            if let Some((id, off)) = id {
                self.drw.drag = Some((id, off));
                self.drw.sel = Some(id);
            }
        }
        if let (Some((id, off)), Some(q)) = (self.drw.drag, at)
            && response.dragged_by(egui::PointerButton::Primary)
        {
            let to = snap([q[0] + off[0], q[1] + off[1]]);
            let moved = self
                .drawing()
                .and_then(|d| d.sheet()?.view(id))
                .is_some_and(|v| (v.position[0] - to[0]).hypot(v.position[1] - to[1]) > 1e-6);
            if moved {
                // Alt moves the view alone (Inventor 2027.2, spec 0.21 W1).
                if response.ctx.input(|i| i.modifiers.alt) {
                    self.edit_drawing("Move View", |d| d.move_view_alone(id, to));
                } else {
                    self.edit_drawing("Move View", |d| d.move_view(id, to));
                }
            }
        }
        if response.drag_stopped() && self.drw.drag.take().is_some() {
            self.history.break_coalescing();
        }
        if response.double_clicked() {
            if let Some(id) = self.drw.hover {
                self.open_edit_view(id);
            }
        } else if response.clicked() {
            self.drw.sel = self.drw.hover;
        }
        if response.secondary_clicked() {
            self.drw.sel = self.drw.hover;
            self.drw.menu_comp = response.interact_pointer_pos().and_then(|p| {
                let g = self.geometry_under(views, rect, p)?;
                let pre = crate::drawing::participation::prefix_of(&g.edge)?;
                Some((g.view, pre.to_string()))
            });
            self.drw.menu_break = at
                .and_then(|q| self.break_near(views, q))
                .map(|(v, k, _)| (v, k));
            // The break out under the pointer, else the view's last one.
            self.drw.menu_break_out = self.drw.hover.and_then(|id| {
                let outs = &self.drawing()?.sheet()?.view(id)?.break_outs;
                let pl = views
                    .iter()
                    .find(|v| v.id == id)
                    .and_then(super::drawing_break::placement);
                let k = at
                    .zip(pl)
                    .and_then(|(q, pl)| crate::drawing::BreakOut::under(outs, pl.to_view(q)))
                    .or_else(|| outs.len().checked_sub(1))?;
                Some((id, k))
            });
        }
        let target = self.drw.sel;
        let menu_break = self.drw.menu_break;
        let menu_out = self.drw.menu_break_out;
        if response.secondary_clicked() {
            self.shift_rmb = response.ctx.input(|i| i.modifiers.shift);
        }
        response.context_menu(|ui| {
            // Shift + right click: Inventor's Select modes of a drawing.
            if self.shift_rmb {
                ui.label(RichText::new("Selection").strong());
                for label in [
                    "Edge Priority",
                    "Feature Priority",
                    "Part Priority",
                    "All Inventor Dimensions",
                    "All Model Dimensions",
                    "All Overridden Dimensions",
                    "Edit Select Filters...",
                ] {
                    super::icons::menu_item(ui, None, label, false).on_disabled_hover_text(
                        "Interface only: the logic comes later (spec 0.9a §6a)",
                    );
                }
                ui.separator();
                if super::icons::menu_item(
                    ui,
                    Some(super::icons::Icon::SelClear),
                    "Clear Selection (Esc)",
                    target.is_some(),
                )
                .clicked()
                {
                    self.drw.sel = None;
                    ui.close();
                }
                return;
            }
            // The sketches of the view (or of the sheet), and New Sketch.
            let sketches: Vec<(u32, String)> = self
                .drawing()
                .and_then(|d| d.sketches(target))
                .map(|l| l.iter().map(|k| (k.id, k.name.clone())).collect())
                .unwrap_or_default();
            let sketch_items = |app: &mut Self, ui: &mut egui::Ui| {
                if ui.button("New Sketch (DS)").clicked() {
                    app.new_drawing_sketch(target);
                    ui.close();
                }
                for (k, name) in &sketches {
                    if ui.button(format!("Edit {name}")).clicked() {
                        app.edit_drawing_sketch(*k);
                        ui.close();
                    }
                }
            };
            let symbol = self.drw.sel_ann.and_then(|id| {
                let a = self
                    .drawing()?
                    .sheet()?
                    .annotations
                    .iter()
                    .find(|a| a.id == id)?;
                match &a.kind {
                    crate::drawing::AnnotationKind::Symbol(s) => Some((id, s.name.clone())),
                    _ => None,
                }
            });
            if let Some((id, name)) = symbol {
                if ui.button("Edit Symbol...").clicked() {
                    self.open_symbol_edit(id);
                    ui.close();
                }
                if ui.button("Edit Definition...").clicked() {
                    self.edit_symbol_definition(&name);
                    ui.close();
                }
                ui.separator();
                if ui.button("Delete").clicked() {
                    self.delete_annotation(id);
                    ui.close();
                }
                return;
            }
            if self.dimension_menu_items(ui, views) {
                return;
            }
            let draft = target
                .and_then(|id| self.drawing()?.sheet()?.view(id))
                .is_some_and(|v| v.kind == ViewKind::Draft);
            if let Some(id) = target {
                if ui.button("Edit View...").clicked() {
                    self.open_edit_view(id);
                    ui.close();
                }
                sketch_items(self, ui);
                if draft {
                    if ui.button("Delete").clicked() {
                        self.delete_drawing_view(id);
                        ui.close();
                    }
                    return;
                }
                if ui.button("Projected View (PV)").clicked() {
                    self.drw.tool = Some(DrwTool::Projected(Some(id)));
                    ui.close();
                }
                let section = self
                    .drawing()
                    .and_then(|d| d.sheet()?.view(id))
                    .is_some_and(|v| matches!(v.kind, ViewKind::Section { .. }));
                if section && ui.button("Edit Section Line").clicked() {
                    self.edit_section_line(id);
                    ui.close();
                }
                // The component under the click (spec 4.15).
                if section
                    && let Some((_, pre)) = self.drw.menu_comp.clone().filter(|(v, _)| *v == id)
                {
                    let i = self.drawing().map_or(0, |d| d.active_sheet);
                    let row = self
                        .participation_tree_rows()
                        .remove(&(i, id))
                        .and_then(|rows| {
                            rows.into_iter().find(|r| {
                                crate::drawing::participation::prefix(
                                    r.leaf.occurrence,
                                    &r.leaf.sub,
                                ) == pre
                            })
                        });
                    if let Some(r) = row {
                        ui.label(RichText::new(&r.text).weak());
                        if let Some(p) = super::drawing_participation::participation_menu(ui, r.own)
                        {
                            self.set_view_participation(i, id, r.leaf.occurrence, r.leaf.sub, p);
                        }
                    }
                }
                if ui.button("Break (BRK)").clicked() {
                    self.drw_apply(DrwCmd::Break);
                    ui.close();
                }
                if ui.button("Break Out (BO)").clicked() {
                    self.drw_apply(DrwCmd::BreakOut);
                    ui.close();
                }
                if let Some((v, k)) = menu_out.filter(|(v, _)| *v == id) {
                    if ui.button("Edit Break Out").clicked() {
                        self.open_break_out_edit(v, k);
                        ui.close();
                    }
                    if ui.button("Edit Break Out Sketch").clicked() {
                        self.open_break_out_sketch_edit(v, k);
                        ui.close();
                    }
                    if ui.button("Delete Break Out").clicked() {
                        self.delete_break_out(v, k);
                        ui.close();
                    }
                }
                if let Some((v, k)) = menu_break.filter(|(v, _)| *v == id) {
                    if ui.button("Edit Break").clicked() {
                        self.open_break_edit(v, k);
                        ui.close();
                    }
                    if ui.button("Delete Break").clicked() {
                        self.delete_break(v, k);
                        ui.close();
                    }
                }
                if ui.button("Delete").clicked() {
                    self.delete_drawing_view(id);
                    ui.close();
                }
                ui.separator();
            }
            if ui.button("Base View (BV)...").clicked() {
                self.open_base_view();
                ui.close();
            }
            if target.is_none() {
                sketch_items(self, ui);
            }
            if ui.button("Edit Sheet...").clicked() {
                self.drw_apply(DrwCmd::EditSheet);
                ui.close();
            }
            if ui.button("New Sheet (NS)").clicked() {
                self.drw_apply(DrwCmd::NewSheet);
                ui.close();
            }
            if ui.button("Zoom All").clicked() {
                self.drw.cam.fit = true;
                ui.close();
            }
        });
    }

    /// Deletes view `id` and the views projected from it (one Undo step).
    fn delete_drawing_view(&mut self, id: u32) {
        if let Some(gone) = self.edit_drawing("Delete View", |d| d.delete_view(id)) {
            let n = gone.len();
            if n == 0 {
                self.history.cancel();
            } else {
                self.drw.sel = None;
                self.file_status = Some(Ok(if n > 1 {
                    format!("Delete View: {n} views removed (with the views projected from it)")
                } else {
                    "Delete View: the view was removed".into()
                }));
            }
        }
    }

    // ---- windows -------------------------------------------------------------------

    /// The Drawing View and Edit Sheet windows.
    pub(super) fn drawing_windows(&mut self, ctx: &egui::Context) {
        if !self.is_drawing() {
            return;
        }
        self.view_dialog_window(ctx);
        self.custom_view_window(ctx);
        self.bend_table_window(ctx);
        self.dim_edit_window(ctx);
        self.hole_table_window(ctx);
        self.rev_windows(ctx);
        self.mark_window(ctx);
        self.overlay_window(ctx);
        if self.drw.chamfer_edit.is_some() {
            let views = self.shown_views(ctx);
            self.chamfer_window(ctx, &views);
        }
        self.sheet_dialog_window(ctx);
        self.drawing_text_window(ctx);
        self.border_dialog_window(ctx);
        self.resource_windows(ctx);
        self.symbol_window(ctx);
        self.annotation_windows(ctx);
        self.drawing_styles_window(ctx);
        self.planned_window(ctx);
        self.bom_windows(ctx);
    }

    /// The dialog of a command without logic yet.
    fn planned_window(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.drw.planned.take() else {
            return;
        };
        let mut open = true;
        let mut cancel = false;
        let win = egui::Window::new(dlg.kind.title())
            .id(egui::Id::new("drw_planned_window"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(440.0);
        self.layout
            .place("drawing_planned", ctx.content_rect(), false, win)
            .show(ctx, |ui| {
                cancel = dlg.ui(ui);
            });
        if open && !cancel {
            self.drw.planned = Some(dlg);
        }
    }

    fn view_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.drw.dialog.clone() else {
            return;
        };
        let models = self.drawing_models();
        let rep_lists = dlg.model.map(|m| self.rep_lists(m)).unwrap_or_default();
        // A sheet metal part offers the flat pattern.
        let sheet = dlg
            .model
            .and_then(|m| self.with_part(m, |p| !p.sheet_models.is_empty()))
            .unwrap_or(false);
        if !sheet {
            dlg.sheet_metal = drw::SheetView::Folded;
        }
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let mut browse = false;
        let title = if dlg.edit.is_some() {
            "Drawing View (Edit)"
        } else {
            "Drawing View"
        };
        let win = egui::Window::new(title)
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_width(460.0);
        self.layout
            .place("drawing_view", ctx.content_rect(), false, win)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (t, name) in [
                        (DlgTab::Component, "Component"),
                        (DlgTab::Model, "Model"),
                        (DlgTab::Display, "Display Options"),
                        (DlgTab::Recovery, "Recovery Options"),
                    ] {
                        ui.selectable_value(&mut dlg.tab, t, name);
                    }
                });
                ui.separator();
                match dlg.tab {
                    DlgTab::Component => {
                        component_tab(ui, &mut dlg, &models, &mut browse, sheet, &rep_lists)
                    }
                    DlgTab::Model => model_tab(ui),
                    DlgTab::Display => display_tab(ui, &mut dlg),
                    DlgTab::Recovery => recovery_tab(ui, &mut dlg),
                }
                ui.separator();
                ui.horizontal(|ui| {
                    let ready = dlg.model.is_some();
                    if ui
                        .add_enabled(ready, super::theme::ok_button("OK"))
                        .clicked()
                        || (ready && super::keys::panel_ok_key(ui, false))
                    {
                        ok = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                    if dlg.edit.is_none() {
                        ui.weak("drag the preview to move it");
                    }
                });
            });
        if browse {
            self.drw.dialog = Some(dlg);
            self.open_place_dialog();
            return;
        }
        if cancel || !open {
            self.drw.dialog = None;
            if self.drw.tool == Some(DrwTool::Base) {
                self.drw.tool = None;
            }
            return;
        }
        if ok {
            match dlg.edit {
                Some(id) => self.apply_view_edit(id, &dlg),
                None => {
                    // Where the preview is (the upper left of the sheet
                    // until it is moved).
                    let at = dlg.orient.at.unwrap_or_else(|| {
                        self.drawing()
                            .and_then(|d| d.sheet().map(|s| s.dims()))
                            .map_or([100.0, 150.0], |(w, h)| [w * 0.3, h * 0.62])
                    });
                    let scale = dlg.scale;
                    self.place_base_view(&dlg, at, scale);
                }
            }
            return;
        }
        self.drw.dialog = Some(dlg);
    }

    /// OK of Edit View.
    fn apply_view_edit(&mut self, id: u32, dlg: &ViewDialog) {
        let dlg = dlg.clone();
        self.edit_drawing("Edit View", |d| {
            let Some(v) = d.sheet_mut().and_then(|s| s.view_mut(id)) else {
                return;
            };
            if let ViewKind::Base { model, orientation } = &mut v.kind {
                if let Some(m) = dlg.model {
                    *model = m;
                }
                *orientation = dlg.orientation;
            }
            v.style = dlg.style;
            v.style_from_base = dlg.style_from_base && dlg.projected;
            v.scale = dlg.scale;
            v.scale_from_base = dlg.scale_from_base && dlg.projected;
            v.identifier = dlg.identifier.clone();
            v.label_visible = dlg.label_visible;
            v.display = dlg.display;
            v.recovery = dlg.recovery;
            if !dlg.projected {
                v.sheet_metal = dlg.sheet_metal;
                v.reps = dlg.reps;
            }
        });
        self.drw.dialog = None;
    }

    /// A part file linked by the Place browser for the Base View.
    pub(super) fn drw_linked(&mut self, r: DocRef) {
        if let Some(d) = self.drw.dialog.as_mut() {
            d.model = Some(r);
            d.auto_scale = d.edit.is_none();
        }
        if self.drw.dialog.as_ref().is_some_and(|d| d.edit.is_none()) {
            self.drw.tool = Some(DrwTool::Base);
        }
    }

    fn sheet_dialog_window(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = self.drw.sheet_dialog.clone() else {
            return;
        };
        let mut open = true;
        let mut ok = false;
        let mut cancel = false;
        let win = egui::Window::new("Edit Sheet")
            .open(&mut open)
            .resizable(false)
            .collapsible(false);
        self.layout
            .place("edit_sheet", ctx.content_rect(), false, win)
            .show(ctx, |ui| {
                egui::Grid::new("edit_sheet_grid")
                    .num_columns(2)
                    .spacing([12.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut dlg.name);
                        ui.end_row();
                        ui.label("Size");
                        let custom = matches!(dlg.size, SheetSize::Custom { .. });
                        egui::ComboBox::from_id_salt("sheet_size")
                            .selected_text(dlg.size.label())
                            .show_ui(ui, |ui| {
                                for s in SheetSize::NAMED {
                                    ui.selectable_value(&mut dlg.size, s, s.label());
                                }
                                let c = SheetSize::Custom {
                                    width: dlg.width,
                                    height: dlg.height,
                                };
                                if ui.selectable_label(custom, "Custom Size").clicked() {
                                    dlg.size = c;
                                }
                            });
                        ui.end_row();
                        // Height and width are editable only for a custom size.
                        let custom = matches!(dlg.size, SheetSize::Custom { .. });
                        if !custom {
                            (dlg.width, dlg.height) = dlg.size.landscape();
                        }
                        ui.label("Width");
                        ui.add_enabled(
                            custom,
                            ExprValue::new(&mut dlg.width)
                                .range(50.0..=5000.0)
                                .suffix(" mm"),
                        );
                        ui.end_row();
                        ui.label("Height");
                        ui.add_enabled(
                            custom,
                            ExprValue::new(&mut dlg.height)
                                .range(50.0..=5000.0)
                                .suffix(" mm"),
                        );
                        ui.end_row();
                        if custom {
                            dlg.size = SheetSize::Custom {
                                width: dlg.width,
                                height: dlg.height,
                            };
                        }
                        ui.label("Orientation");
                        ui.horizontal(|ui| {
                            ui.radio_value(
                                &mut dlg.orientation,
                                Orientation::Landscape,
                                "Landscape",
                            );
                            ui.radio_value(&mut dlg.orientation, Orientation::Portrait, "Portrait");
                        });
                        ui.end_row();
                        ui.label("Revision");
                        ui.text_edit_singleline(&mut dlg.revision);
                        ui.end_row();
                    });
                ui.add_space(4.0);
                ui.checkbox(&mut dlg.border, "Border");
                ui.checkbox(&mut dlg.title_block, "Title Block");
                ui.checkbox(&mut dlg.exclude_count, "Exclude from count");
                ui.checkbox(&mut dlg.exclude_print, "Exclude from printing");
                ui.add_enabled(false, egui::Label::new("Title block location: lower right"))
                    .on_disabled_hover_text("Other corners: planned (spec 4 §3.1)");
                ui.separator();
                ui.horizontal(|ui| {
                    if ui.add(super::theme::ok_button("OK")).clicked()
                        || super::keys::panel_ok_key(ui, false)
                    {
                        ok = true;
                    }
                    if ui.button("Cancel").clicked() {
                        cancel = true;
                    }
                });
            });
        if cancel || !open {
            self.drw.sheet_dialog = None;
            return;
        }
        if ok {
            let d2 = dlg.clone();
            self.edit_drawing("Edit Sheet", |d| {
                if let Some(s) = d.sheets.get_mut(d2.index) {
                    s.name = d2.name.trim().to_string();
                    s.size = d2.size;
                    s.orientation = d2.orientation;
                    s.revision = d2.revision.clone();
                    s.exclude_from_count = d2.exclude_count;
                    s.exclude_from_printing = d2.exclude_print;
                    s.border = d2.border;
                    s.title_block = d2.title_block;
                }
            });
            self.drw.sheet_dialog = None;
            self.drw.cam.fit = true;
            return;
        }
        self.drw.sheet_dialog = Some(dlg);
    }

    // ---- browser and properties ------------------------------------------------------

    /// The browser tree of the active drawing.
    pub(super) fn drawing_tree(&mut self, ui: &mut egui::Ui, name: &str) {
        // Assembly section views list their components (spec 4.15).
        let comp_rows = self.participation_tree_rows();
        let mut part_action: Option<(usize, u32, crate::drawing::participation::Leaf, Sp)> = None;
        let Some(d) = self.drawing() else {
            return;
        };
        let active = d.active_sheet;
        let title_name = d.standard.kind.label().to_string();
        let blocks: Vec<String> = d
            .resources
            .title_blocks
            .iter()
            .map(|b| b.name.clone())
            .collect();
        let borders: Vec<String> = d
            .resources
            .borders
            .iter()
            .map(|b| b.def.name.clone())
            .collect();
        let symbols: Vec<String> = d.resources.symbols.iter().map(|b| b.name.clone()).collect();
        let tree_sketches = |l: &[crate::drawing::view_sketch::DrawingSketch]| -> Vec<TreeSketch> {
            l.iter()
                .map(|k| (k.id, k.name.clone(), k.visible))
                .collect()
        };
        let sheets: Vec<TreeSheet> = d
            .sheets
            .iter()
            .map(|s| {
                let views = s
                    .views
                    .iter()
                    .map(|v| {
                        let model = if v.kind == ViewKind::Draft {
                            DRAFT_ROW.to_string()
                        } else {
                            d.model_of(s, v.id)
                                .map_or_else(String::new, |m| self.model_name(m))
                        };
                        let ops = v
                            .breaks
                            .iter()
                            .enumerate()
                            .map(|(k, b)| TreeOp {
                                out: false,
                                k,
                                suppressed: b.suppressed,
                            })
                            .chain(v.break_outs.iter().enumerate().map(|(k, b)| TreeOp {
                                out: true,
                                k,
                                suppressed: b.suppressed,
                            }))
                            .collect();
                        let sk = tree_sketches(&v.sketches);
                        (v.id, v.identifier.clone(), v.parent(), model, ops, sk)
                    })
                    .collect();
                (
                    s.name.clone(),
                    s.size.label(),
                    views,
                    tree_sketches(&s.sketches),
                    super::drawing_resources::SheetFormat::of(d, s),
                )
            })
            .collect();
        let mut activate = None;
        let mut edit_sheet = None;
        let mut format_action = None;
        let mut res_action = None;
        let mut delete_sheet = None;
        let mut new_sheet = false;
        let mut select = None;
        let mut edit_view = None;
        let mut delete_view = None;
        let mut op_action: Option<(usize, u32, TreeOp, OpAction)> = None;
        let mut sk_action: Option<(usize, (u32, SketchAction))> = None;
        let mut new_sketch: Option<(usize, Option<u32>)> = None;
        ui.horizontal(|ui| {
            super::panels::tree_icon(ui, Icon::Drawing);
            ui.label(RichText::new(name).strong());
        });
        ui.indent("drw_tree", |ui| {
            egui::CollapsingHeader::new("Drawing Resources")
                .id_salt("drw_resources")
                .default_open(false)
                .show(ui, |ui| {
                    res_action = super::drawing_resources::resources_tree(
                        ui,
                        &title_name,
                        &blocks,
                        &borders,
                        &symbols,
                    );
                });
            for (i, (sname, size, views, sheet_sketches, format)) in sheets.iter().enumerate() {
                let label = RichText::new(format!("{sname} ({size})"));
                let label = if i == active { label.strong() } else { label };
                let header = egui::CollapsingHeader::new(label)
                    .id_salt(("drw_sheet", i))
                    .default_open(i == active)
                    .show(ui, |ui| {
                        // Base views, then the views projected from each.
                        let mut stack: Vec<(u32, usize)> = views
                            .iter()
                            .filter(|v| v.2.is_none())
                            .rev()
                            .map(|v| (v.0, 0))
                            .collect();
                        let mut seen = HashSet::new();
                        while let Some((id, depth)) = stack.pop() {
                            if !seen.insert(id) {
                                continue;
                            }
                            let Some(v) = views.iter().find(|v| v.0 == id) else {
                                continue;
                            };
                            ui.horizontal(|ui| {
                                ui.add_space(depth as f32 * 14.0);
                                let icon = if v.3 == DRAFT_ROW && v.2.is_none() {
                                    Icon::DraftView
                                } else if v.2.is_none() {
                                    Icon::BaseView
                                } else {
                                    Icon::ProjectedView
                                };
                                super::panels::tree_icon(ui, icon);
                                let text = format!("{}: {}", v.1, v.3);
                                let r = ui.selectable_label(
                                    i == active && self.drw.sel == Some(id),
                                    text,
                                );
                                if r.double_clicked() {
                                    edit_view = Some((i, id));
                                } else if r.clicked() {
                                    select = Some((i, id));
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Edit View...").clicked() {
                                        edit_view = Some((i, id));
                                        ui.close();
                                    }
                                    if ui.button("New Sketch (DS)").clicked() {
                                        new_sketch = Some((i, Some(id)));
                                        ui.close();
                                    }
                                    if ui.button("Delete").clicked() {
                                        delete_view = Some((i, id));
                                        ui.close();
                                    }
                                });
                            });
                            // Its breaks and break outs (spec 4.10, 4.11).
                            for op in &v.4 {
                                ui.horizontal(|ui| {
                                    ui.add_space((depth + 1) as f32 * 14.0);
                                    let icon = if op.out {
                                        Icon::BreakOut
                                    } else {
                                        Icon::BreakView
                                    };
                                    super::panels::tree_icon(ui, icon);
                                    let name = if op.out { "Break Out" } else { "Break" };
                                    let text = RichText::new(format!("{name}{}", op.k + 1));
                                    let text = if op.suppressed {
                                        text.weak().strikethrough()
                                    } else {
                                        text
                                    };
                                    let r = ui.selectable_label(false, text);
                                    let r = if op.suppressed {
                                        r.on_hover_text("Suppressed: the view is drawn without it")
                                    } else {
                                        r
                                    };
                                    let mut act = |a| op_action = Some((i, id, *op, a));
                                    if r.double_clicked() {
                                        act(OpAction::Edit);
                                    } else if r.clicked() {
                                        select = Some((i, id));
                                    }
                                    r.context_menu(|ui| {
                                        let edit = if op.out {
                                            "Edit Break Out"
                                        } else {
                                            "Edit Break"
                                        };
                                        if ui.button(edit).clicked() {
                                            act(OpAction::Edit);
                                            ui.close();
                                        }
                                        if op.out && ui.button("Edit Break Out Sketch").clicked() {
                                            act(OpAction::EditSketch);
                                            ui.close();
                                        }
                                        let mut on = op.suppressed;
                                        if ui.checkbox(&mut on, "Suppress").clicked() {
                                            act(OpAction::Suppress(on));
                                            ui.close();
                                        }
                                        if ui.button("Delete").clicked() {
                                            act(OpAction::Delete);
                                            ui.close();
                                        }
                                    });
                                });
                            }
                            // Its components and whether the section cuts
                            // them (spec 4.15).
                            if let Some(rows) = comp_rows.get(&(i, id)) {
                                ui.horizontal(|ui| {
                                    ui.add_space((depth + 1) as f32 * 14.0);
                                    egui::CollapsingHeader::new(format!(
                                        "Components ({})",
                                        rows.len()
                                    ))
                                    .id_salt(("drw_sec_comps", i, id))
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        for r in rows {
                                            let text = RichText::new(&r.text);
                                            let text = if r.cut { text } else { text.italics() };
                                            let resp = ui
                                                .horizontal(|ui| {
                                                    let icon =
                                                        if r.cut { Icon::Part } else { Icon::Bolt };
                                                    super::panels::tree_icon(ui, icon);
                                                    ui.selectable_label(false, text).on_hover_text(&r.text)
                                                })
                                                .inner;
                                            resp.context_menu(|ui| {
                                                if let Some(p) =
                                                    super::drawing_participation::participation_menu(
                                                        ui, r.own,
                                                    )
                                                {
                                                    part_action =
                                                        Some((i, id, r.leaf.clone(), p));
                                                }
                                            });
                                        }
                                    });
                                });
                            }
                            // Its sketches (spec 4.12).
                            for k in &v.5 {
                                let mut a = None;
                                sketch_row(ui, depth + 1, k, &mut a);
                                if let Some(a) = a {
                                    sk_action = Some((i, a));
                                }
                            }
                            for c in views.iter().filter(|c| c.2 == Some(id)).rev() {
                                stack.push((c.0, depth + 1));
                            }
                        }
                        // The sheet's own sketches.
                        for k in sheet_sketches {
                            let mut a = None;
                            sketch_row(ui, 0, k, &mut a);
                            if let Some(a) = a {
                                sk_action = Some((i, a));
                            }
                        }
                        // Its border and title block (spec 4.13: instances of
                        // Drawing Resources).
                        if let Some(a) = super::drawing_resources::sheet_format_rows(ui, format) {
                            format_action = Some((i, a));
                        }
                    });
                if header.header_response.clicked() && i != active {
                    activate = Some(i);
                }
                header.header_response.context_menu(|ui| {
                    if ui.button("Activate").clicked() {
                        activate = Some(i);
                        ui.close();
                    }
                    if ui.button("Edit Sheet...").clicked() {
                        edit_sheet = Some(i);
                        ui.close();
                    }
                    if ui.button("New Sketch (DS)").clicked() {
                        new_sketch = Some((i, None));
                        ui.close();
                    }
                    if ui
                        .add_enabled(sheets.len() > 1, egui::Button::new("Delete Sheet"))
                        .clicked()
                    {
                        delete_sheet = Some(i);
                        ui.close();
                    }
                    if ui.button("New Sheet").clicked() {
                        new_sheet = true;
                        ui.close();
                    }
                });
            }
        });
        let switch = |app: &mut Self, i: usize| {
            if let Some(d) = app.drawing_mut() {
                d.active_sheet = i.min(d.sheets.len().saturating_sub(1));
            }
            app.drw.sel = None;
            app.drw.tool = None;
        };
        if let Some(i) = activate {
            switch(self, i);
        }
        if let Some((i, id)) = select {
            switch(self, i);
            self.drw.sel = Some(id);
        }
        if let Some((i, id)) = edit_view {
            switch(self, i);
            self.drw.sel = Some(id);
            self.open_edit_view(id);
        }
        if let Some((i, id)) = delete_view {
            switch(self, i);
            self.delete_drawing_view(id);
        }
        if let Some((i, id, op, a)) = op_action {
            switch(self, i);
            self.drw.sel = Some(id);
            match (a, op.out) {
                (OpAction::Edit, false) => self.open_break_edit(id, op.k),
                (OpAction::Edit, true) => self.open_break_out_edit(id, op.k),
                (OpAction::EditSketch, _) => self.open_break_out_sketch_edit(id, op.k),
                (OpAction::Delete, false) => self.delete_break(id, op.k),
                (OpAction::Delete, true) => self.delete_break_out(id, op.k),
                (OpAction::Suppress(on), out) => {
                    let label = if on { "Suppress" } else { "Unsuppress" };
                    if self.edit_drawing(label, move |d| d.suppress_break(id, out, op.k, on))
                        != Some(true)
                    {
                        self.history.cancel();
                    }
                    self.history.break_coalescing();
                }
            }
        }
        if let Some((i, view)) = new_sketch {
            switch(self, i);
            self.new_drawing_sketch(view);
        }
        if let Some((i, id, leaf, p)) = part_action {
            self.set_view_participation(i, id, leaf.occurrence, leaf.sub, p);
        }
        if let Some((i, (id, a))) = sk_action {
            // The sheet was drawn before the browser this frame: draw it again.
            ui.ctx().request_repaint();
            switch(self, i);
            match a {
                SketchAction::Edit => self.edit_drawing_sketch(id),
                SketchAction::Visible(on) => {
                    let label = if on { "Show Sketch" } else { "Hide Sketch" };
                    if self.edit_drawing(label, |d| d.set_sketch_visible(id, on)) != Some(true) {
                        self.history.cancel();
                    }
                    self.history.break_coalescing();
                }
                SketchAction::Delete => {
                    if self.edit_drawing("Delete Sketch", |d| d.remove_sketch(id)) != Some(true) {
                        self.history.cancel();
                    }
                    self.history.break_coalescing();
                }
            }
        }
        if let Some(i) = edit_sheet {
            self.open_sheet_dialog(i);
        }
        if let Some((i, a)) = format_action {
            self.format_action(i, a);
        }
        if let Some(a) = res_action {
            self.res_action(a);
        }
        if let Some(i) = delete_sheet {
            let deleted = self.edit_drawing("Delete Sheet", |d| d.delete_sheet(i));
            if deleted != Some(true) {
                self.history.cancel();
            }
            self.drw.sel = None;
        }
        if new_sheet {
            self.drw_apply(DrwCmd::NewSheet);
        }
    }

    /// Properties of the selected view, else of the active sheet.
    pub(super) fn drawing_properties(&mut self, ui: &mut egui::Ui) {
        let Some(d) = self.drawing() else {
            return;
        };
        let Some(sheet) = d.sheet() else {
            return;
        };
        let label_w = super::panels::label_width(ui.ctx());
        if let Some(a) = self
            .drw
            .sel_ann
            .and_then(|id| sheet.annotations.iter().find(|a| a.id == id))
            .cloned()
        {
            self.annotation_properties(ui, &a, label_w);
            return;
        }
        let view = self.drw.sel.and_then(|id| sheet.view(id)).cloned();
        let Some(v) = view else {
            let (w, h) = sheet.dims();
            let (n, m) = d.sheet_number(d.active_sheet);
            let source_view = sheet.source_view;
            let source = d.source_model(sheet);
            let model_label = source.map_or_else(
                || "(no view on this sheet)".to_string(),
                |m| self.model_name(m),
            );
            let source_label = |v: &drw::DrawingView| {
                let model = d
                    .model_of(sheet, v.id)
                    .map_or_else(String::new, |m| self.model_name(m));
                format!("{}: {model}", v.identifier)
            };
            let mut pick_source = None;
            egui::Grid::new("drw_sheet_props")
                .num_columns(2)
                .min_col_width(label_w)
                .show(ui, |ui| {
                    super::panels::plabel(ui, "Sheet");
                    ui.label(&sheet.name);
                    ui.end_row();
                    super::panels::plabel(ui, "Size");
                    ui.label(format!("{} ({w:.0} × {h:.0} mm)", sheet.size.label()));
                    ui.end_row();
                    super::panels::plabel(ui, "Standard");
                    ui.label(format!(
                        "{} ({})",
                        d.standard.kind.label(),
                        match d.standard.projection {
                            drw::Projection::FirstAngle => "first angle",
                            drw::Projection::ThirdAngle => "third angle",
                        }
                    ));
                    ui.end_row();
                    super::panels::plabel(ui, "Number");
                    ui.label(if n == 0 {
                        "not counted".to_string()
                    } else {
                        format!("{n} of {m}")
                    });
                    ui.end_row();
                    super::panels::plabel(ui, "Views");
                    ui.label(sheet.views.len().to_string());
                    ui.end_row();
                    super::panels::plabel(ui, "Properties From");
                    let shown = sheet
                        .views
                        .iter()
                        .find(|v| Some(v.id) == source_view)
                        .or_else(|| sheet.views.first())
                        .map_or_else(String::new, source_label);
                    egui::ComboBox::from_id_salt("drw_source_view")
                        .selected_text(shown)
                        .show_ui(ui, |ui| {
                            for v in &sheet.views {
                                if ui
                                    .selectable_label(
                                        Some(v.id) == source_view,
                                        source_label(v),
                                    )
                                    .clicked()
                                {
                                    pick_source = Some(v.id);
                                }
                            }
                        })
                        .response
                        .on_hover_text(
                            "The view whose model fills the title block, the border and the symbols",
                        );
                    ui.end_row();
                    super::panels::plabel(ui, "Model");
                    ui.label(model_label);
                    ui.end_row();
                });
            ui.add_space(6.0);
            if ui.button("Edit Sheet...").clicked() {
                self.drw_apply(DrwCmd::EditSheet);
            }
            if ui
                .add_enabled(source.is_some(), egui::Button::new("Model Properties..."))
                .clicked()
                && let Some(m) = source
            {
                self.open_model_iproperties(m);
            }
            if let Some(id) = pick_source {
                self.edit_drawing("Properties From", |d| {
                    if let Some(s) = d.sheet_mut() {
                        s.source_view = Some(id);
                    }
                });
            }
            return;
        };
        let kind = match v.kind {
            ViewKind::Base { .. } => "Base View".to_string(),
            ViewKind::Projected { dir, .. } => format!(
                "Projected View ({})",
                match dir {
                    ProjectDir::Up => "above",
                    ProjectDir::Down => "below",
                    ProjectDir::Left => "left",
                    ProjectDir::Right => "right",
                    ProjectDir::Iso(..) => "isometric",
                }
            ),
            ViewKind::Section { .. } => "Section View".to_string(),
            ViewKind::Auxiliary { .. } => "Auxiliary View".to_string(),
            ViewKind::Detail { .. } => "Detail View".to_string(),
            ViewKind::Draft => "Draft View".to_string(),
            ViewKind::Overlay { .. } => "Overlay View".to_string(),
        };
        let model = d
            .model_of(sheet, v.id)
            .map_or_else(String::new, |m| self.model_name(m));
        let parent = v.parent();
        let flat = d.flat_of(sheet, v.id);
        let part_src = d.model_of(sheet, v.id).map(|m| (m, d.reps_of(sheet, v.id)));
        let mut nv = v.clone();
        egui::Grid::new("drw_view_props")
            .num_columns(2)
            .min_col_width(label_w)
            .show(ui, |ui| {
                super::panels::plabel(ui, "View");
                ui.text_edit_singleline(&mut nv.identifier);
                ui.end_row();
                super::panels::plabel(ui, "Type");
                ui.label(kind);
                ui.end_row();
                let draft = nv.kind == ViewKind::Draft;
                if !draft {
                    super::panels::plabel(ui, "Model");
                    ui.label(model);
                    ui.end_row();
                }
                if let ViewKind::Detail {
                    radius,
                    rect,
                    jagged,
                    full_boundary,
                    connection,
                    ..
                } = &mut nv.kind
                {
                    super::panels::plabel(ui, "Fence Shape");
                    let mut rectangular = rect.is_some();
                    egui::ComboBox::from_id_salt("drw_detail_fence")
                        .selected_text(if rectangular { "Rectangular" } else { "Circular" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut rectangular, false, "Circular");
                            ui.selectable_value(&mut rectangular, true, "Rectangular");
                        });
                    if rectangular != rect.is_some() {
                        // The same size: the circle's box, or the
                        // rectangle's larger side.
                        *rect = rectangular.then_some([*radius, *radius]);
                    }
                    ui.end_row();
                    match rect {
                        Some(h) => {
                            let mut w = h[0] * 2.0;
                            let mut t = h[1] * 2.0;
                            super::panels::plabel(ui, "Width");
                            ui.add(ExprValue::new(&mut w).suffix(" mm").range(0.01..=1.0e6));
                            ui.end_row();
                            super::panels::plabel(ui, "Height");
                            ui.add(ExprValue::new(&mut t).suffix(" mm").range(0.01..=1.0e6));
                            ui.end_row();
                            *h = [w * 0.5, t * 0.5];
                            *radius = h[0].max(h[1]);
                        }
                        None => {
                            super::panels::plabel(ui, "Radius");
                            ui.add(ExprValue::new(radius).suffix(" mm").range(0.01..=1.0e6));
                            ui.end_row();
                        }
                    }
                    super::panels::plabel(ui, "Cutout Shape");
                    egui::ComboBox::from_id_salt("drw_detail_cutout")
                        .selected_text(if *jagged { "Jagged" } else { "Smooth" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(jagged, true, "Jagged");
                            ui.selectable_value(jagged, false, "Smooth");
                        });
                    ui.end_row();
                    super::panels::plabel(ui, "Full Detail Boundary");
                    ui.add_enabled(!*jagged, egui::Checkbox::new(full_boundary, ""))
                        .on_disabled_hover_text("Needs the Smooth cutout");
                    ui.end_row();
                    super::panels::plabel(ui, "Connection Line");
                    ui.add_enabled(
                        !*jagged && *full_boundary,
                        egui::Checkbox::new(connection, ""),
                    )
                    .on_disabled_hover_text("Needs the full detail boundary");
                    ui.end_row();
                    if *jagged {
                        *full_boundary = false;
                    }
                    if !*full_boundary {
                        *connection = false;
                    }
                }
                if let ViewKind::Section { depth, .. } = &mut nv.kind {
                    super::panels::plabel(ui, "Section Depth");
                    let mut distance = depth.is_some();
                    egui::ComboBox::from_id_salt("drw_section_depth")
                        .selected_text(if distance { "Distance" } else { "Full" })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut distance, false, "Full");
                            ui.selectable_value(&mut distance, true, "Distance");
                        })
                        .response
                        .on_hover_text(
                            "Full: the whole model behind the cut; Distance: only what lies within the distance behind it",
                        );
                    if distance != depth.is_some() {
                        *depth = distance.then_some(DEFAULT_SECTION_DEPTH);
                    }
                    ui.end_row();
                    if let Some(d) = depth {
                        super::panels::plabel(ui, "Distance");
                        ui.add(ExprValue::new(d).suffix(" mm").range(0.001..=1.0e6));
                        ui.end_row();
                    }
                }
                if let ViewKind::Section { mid, aligned, .. } = &mut nv.kind {
                    // Aligned needs a line of several segments.
                    let bent = !mid.is_empty();
                    super::panels::plabel(ui, "Method");
                    ui.add_enabled_ui(bent, |ui| {
                        egui::ComboBox::from_id_salt("drw_section_method")
                            .selected_text(if *aligned { "Aligned" } else { "Projected" })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(aligned, false, "Projected");
                                ui.selectable_value(aligned, true, "Aligned");
                            })
                    })
                    .response
                    .on_disabled_hover_text(
                        "Aligned turns inclined segments into the view: draw a line of several segments",
                    );
                    ui.end_row();
                }
                if let ViewKind::Base { orientation, .. } = &mut nv.kind {
                    super::panels::plabel(ui, "Orientation");
                    egui::ComboBox::from_id_salt("drw_orient")
                        .selected_text(orientation.label())
                        .show_ui(ui, |ui| {
                            for o in ViewOrientation::ALL {
                                ui.selectable_value(orientation, o, o.label());
                            }
                        });
                    ui.end_row();
                }
                // One narrow value per row, so the panel keeps its width.
                let from_scale = parent.is_some() && nv.scale_from_base;
                super::panels::plabel(ui, "Scale");
                ui.add_enabled_ui(!from_scale, |ui| {
                    egui::ComboBox::from_id_salt("drw_scale_prop")
                        .selected_text(drw::scale_text(nv.scale))
                        .show_ui(ui, |ui| {
                            for s in drw::SCALES {
                                ui.selectable_value(&mut nv.scale, s, drw::scale_text(s));
                            }
                        });
                });
                ui.end_row();
                super::panels::plabel(ui, "Scale value");
                ui.add_enabled(
                    !from_scale,
                    ExprValue::new(&mut nv.scale).range(0.001..=1000.0),
                );
                ui.end_row();
                if parent.is_some() {
                    super::panels::plabel(ui, "Scale from Base");
                    ui.checkbox(&mut nv.scale_from_base, "");
                    ui.end_row();
                }
                super::panels::plabel(ui, "Style");
                ui.add_enabled_ui(!draft && !(parent.is_some() && nv.style_from_base), |ui| {
                    egui::ComboBox::from_id_salt("drw_style_prop")
                        .selected_text(nv.style.label())
                        .show_ui(ui, |ui| {
                            for s in ViewStyle::ALL {
                                ui.selectable_value(&mut nv.style, s, s.label());
                            }
                        });
                });
                ui.end_row();
                if parent.is_some() {
                    super::panels::plabel(ui, "Style from Base");
                    ui.checkbox(&mut nv.style_from_base, "");
                    ui.end_row();
                }
                super::panels::plabel(ui, "Label visible");
                ui.checkbox(&mut nv.label_visible, "");
                ui.end_row();
                if flat {
                    super::panels::plabel(ui, "Bend Centerlines");
                    ui.checkbox(&mut nv.display.bend_centerlines, "");
                    ui.end_row();
                    super::panels::plabel(ui, "Bend Extents");
                    ui.checkbox(&mut nv.display.bend_extents, "");
                    ui.end_row();
                }
                super::panels::plabel(ui, "Position X");
                ui.add(ExprValue::new(&mut nv.position[0]).suffix(" mm"));
                ui.end_row();
                super::panels::plabel(ui, "Position Y");
                ui.add(ExprValue::new(&mut nv.position[1]).suffix(" mm"));
                ui.end_row();
            });
        self.representation_rows(ui, part_src.map(|(m, _)| m), &mut nv);
        self.participation_rows(ui, part_src, &mut nv);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("Edit View...").clicked() {
                self.open_edit_view(v.id);
            }
            if ui.button("Delete").clicked() {
                self.delete_drawing_view(v.id);
            }
        });
        if nv != v {
            let id = v.id;
            let moved = nv.position != v.position;
            let to = nv.position;
            self.edit_drawing("Edit View", move |d| {
                if let Some(s) = d.sheet_mut()
                    && let Some(x) = s.view_mut(id)
                {
                    nv.position = x.position;
                    *x = nv;
                }
                if moved {
                    d.move_view(id, to);
                }
            });
        }
    }
}

/// Sheet positions are kept to 0.1 mm (readable in Properties).
pub(super) fn snap(p: [f64; 2]) -> [f64; 2] {
    p.map(|v| (v * 10.0).round() / 10.0)
}

// ---- dialog tabs ---------------------------------------------------------------------

/// A disabled check box with the reason in its tooltip.
fn planned_check(ui: &mut egui::Ui, text: &str, why: &str) {
    let mut v = false;
    ui.add_enabled(false, egui::Checkbox::new(&mut v, text))
        .on_disabled_hover_text(why);
}

pub(super) fn scale_combo(ui: &mut egui::Ui, id: &str, scale: &mut f64) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(drw::scale_text(*scale))
        .width(70.0)
        .show_ui(ui, |ui| {
            for s in drw::SCALES {
                ui.selectable_value(scale, s, drw::scale_text(s));
            }
        });
    ui.add(ExprValue::new(scale).range(0.001..=1000.0))
        .on_hover_text("Any scale as a number (0.5 = 1 : 2)");
}

fn style_buttons(ui: &mut egui::Ui, style: &mut ViewStyle) {
    for s in ViewStyle::ALL {
        let r = ui.selectable_label(*style == s, s.label());
        if r.clicked() {
            *style = s;
        }
        if s == ViewStyle::Shaded {
            r.on_hover_text(
                "Shaded: drawn as Hidden Line Removed for now (shading planned, spec 4 §3.2)",
            );
        }
    }
}

fn component_tab(
    ui: &mut egui::Ui,
    d: &mut ViewDialog,
    models: &[(DocRef, String)],
    browse: &mut bool,
    sheet: bool,
    lists: &[Vec<(u32, String)>; 3],
) {
    let why = "Planned (spec 4 §3.2)";
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label(RichText::new("File").strong());
        ui.horizontal(|ui| {
            let name = d
                .model
                .and_then(|m| models.iter().find(|x| x.0 == m))
                .map_or("(choose a part)", |x| x.1.as_str())
                .to_string();
            ui.add_enabled_ui(d.edit.is_none() || !d.projected, |ui| {
                egui::ComboBox::from_id_salt("drw_file")
                    .selected_text(name)
                    .width(170.0)
                    .show_ui(ui, |ui| {
                        for (r, n) in models {
                            if ui.selectable_label(d.model == Some(*r), n).clicked() {
                                d.model = Some(*r);
                                d.auto_scale = d.edit.is_none();
                            }
                        }
                    });
                if ui
                    .button("Browse...")
                    .on_hover_text(
                        "Link a part file (the drawing is saved first: the link is relative to it)",
                    )
                    .clicked()
                {
                    *browse = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Representation").strong());
        ui.add_enabled_ui(lists.iter().any(|l| !l.is_empty()) && !d.projected, |ui| {
            let row =
                |ui: &mut egui::Ui, label: &str, list: &[(u32, String)], sel: &mut Option<u32>| {
                    ui.horizontal(|ui| {
                        ui.label(label);
                        let shown = sel
                            .and_then(|id| list.iter().find(|x| x.0 == id))
                            .map_or("(active in the assembly)", |x| x.1.as_str())
                            .to_owned();
                        egui::ComboBox::from_id_salt(("drw_rep", label))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(sel, None, "(active in the assembly)");
                                for (id, n) in list {
                                    ui.selectable_value(sel, Some(*id), n);
                                }
                            });
                    });
                };
            row(ui, "Variant", &lists[2], &mut d.reps.variant);
            row(ui, "Design View", &lists[0], &mut d.reps.view);
            row(ui, "Position", &lists[1], &mut d.reps.position);
            ui.add_enabled(false, egui::Checkbox::new(&mut true, "Associative"))
                .on_disabled_hover_text(
                    "The view always follows later changes of the design view (a snapshot is not kept yet)",
                );
        })
        .response
        .on_disabled_hover_text(if d.projected {
            "A projected view follows its base view"
        } else {
            "The model is not an assembly"
        });
        planned_check(ui, "Camera View", why);
        planned_check(ui, "Include 3D Annotations", why);
        ui.add_space(4.0);
        ui.label(RichText::new("Sheet Metal View").strong());
        ui.add_enabled_ui(sheet && !d.projected, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut d.sheet_metal, drw::SheetView::Folded, "Folded Model");
                if ui
                    .radio_value(&mut d.sheet_metal, drw::SheetView::Flat, "Flat Pattern")
                    .clicked()
                {
                    // The flat seen on its top face.
                    d.orientation = ViewOrientation::Top;
                    d.auto_scale = d.edit.is_none();
                }
            });
        })
        .response
        .on_disabled_hover_text(if d.projected {
            "A projected view follows its base view"
        } else {
            "The model is not a sheet metal part"
        });
        ui.add_space(4.0);
        ui.label(RichText::new("Orientation").strong());
        if d.projected {
            ui.weak("From the parent view");
        } else {
            // Inventor sets it with the ViewCube beside the preview.
            ui.label(d.orientation.label());
            ui.weak("View Cube at the preview's upper right corner");
            if ui
                .add_enabled(
                    d.orient.custom.is_none(),
                    egui::Button::new("Change View Orientation"),
                )
                .on_hover_text("Custom View: orbit freely, Rotate at Angle")
                .clicked()
            {
                d.orient.custom = Some(super::drawing_orient::CustomView {
                    before: d.orientation,
                    axis: super::drawing_orient::Axis::Vertical,
                    step: 15.0,
                });
            }
        }
        let ui = &mut cols[1];
        ui.label(RichText::new("Style").strong());
        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(!(d.projected && d.style_from_base), |ui| {
                style_buttons(ui, &mut d.style)
            });
        });
        if d.projected {
            ui.checkbox(&mut d.style_from_base, "Style from Base");
        }
        planned_check(
            ui,
            "Raster View",
            "Raster views: planned for large assemblies (spec 4 §3.2)",
        );
        ui.add_space(4.0);
        ui.label(RichText::new("Scale").strong());
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!(d.projected && d.scale_from_base), |ui| {
                let before = d.scale;
                scale_combo(ui, "drw_scale_dlg", &mut d.scale);
                if d.scale != before {
                    d.auto_scale = false;
                }
            });
        });
        if d.projected {
            ui.checkbox(&mut d.scale_from_base, "Scale from Base");
        } else if d.auto_scale {
            ui.weak("Fitted to the sheet until you choose one");
        }
        ui.add_space(4.0);
        ui.label(RichText::new("Label").strong());
        ui.horizontal(|ui| {
            ui.label("View Identifier");
            ui.add(egui::TextEdit::singleline(&mut d.identifier).desired_width(90.0));
        });
        ui.checkbox(&mut d.label_visible, "Show label");
        ui.add_space(4.0);
        planned_check(ui, "Hide small parts", "Assemblies: planned (spec 4 §3.2)");
    });
}

fn model_tab(ui: &mut egui::Ui) {
    ui.label("Options of part and assembly families, reference data and weldments.");
    ui.add_enabled_ui(false, |ui| {
        ui.horizontal(|ui| {
            ui.label("Member");
            egui::ComboBox::from_id_salt("drw_member")
                .selected_text("-")
                .show_ui(ui, |_| {});
        });
        ui.label(RichText::new("Reference Data").strong());
        ui.horizontal(|ui| {
            ui.label("Hidden Line Calculation");
            egui::ComboBox::from_id_salt("drw_refhlr")
                .selected_text("All Bodies")
                .show_ui(ui, |_| {});
        });
        ui.horizontal(|ui| {
            ui.label("Margin");
            ui.label("0 mm");
        });
        ui.label(RichText::new("Weldment").strong());
        let mut v = false;
        ui.checkbox(&mut v, "Model Welding Symbols");
        ui.checkbox(&mut v, "Weld Annotations");
    })
    .response
    .on_disabled_hover_text("Planned: part families, reference data and weldments (spec 4 §3.2)");
}

fn display_tab(ui: &mut egui::Ui, d: &mut ViewDialog) {
    let why = "Planned (spec 4 §3.2)";
    ui.columns(2, |cols| {
        let ui = &mut cols[0];
        ui.label(RichText::new("Standard Parts").strong());
        ui.add_enabled_ui(false, |ui| {
            ui.horizontal(|ui| {
                ui.label("Hidden Lines");
                egui::ComboBox::from_id_salt("drw_std_hidden")
                    .selected_text("Obey Browser")
                    .show_ui(ui, |_| {});
            });
        })
        .response
        .on_disabled_hover_text("Assemblies: planned (spec 4 §3.2)");
        ui.horizontal(|ui| {
            ui.label("Section");
            egui::ComboBox::from_id_salt("drw_std_section")
                .selected_text(d.display.standard_section.label())
                .show_ui(ui, |ui| {
                    for s in crate::drawing::participation::StandardSection::ALL {
                        ui.selectable_value(&mut d.display.standard_section, s, s.label());
                    }
                })
                .response
                .on_hover_text(
                    "Section views of assemblies: Obey Browser follows each component's Section Participation; Never / Always for library parts and generated shafts (spec 4.15)",
                );
        });
        planned_check(
            ui,
            "Cut Inheritance",
            "With section and break views (stage D2)",
        );
        ui.checkbox(&mut d.display.thread_feature, "Thread Feature")
            .on_hover_text("Cosmetic threads in narrow lines: the other diameter along the thread, 3/4 of a circle seen end-on (ISO 6410)");
        let mut te = d.display.tangent_edges;
        ui.add_enabled(false, egui::Checkbox::new(&mut te, "Tangent Edges"))
            .on_disabled_hover_text("Tangent edges are always shown for now (stage D1 follow-up)");
        planned_check(ui, "Foreshortened", why);
        planned_check(ui, "Interference Edges", "Assemblies: planned (stage D4)");
        let flat = d.sheet_metal == drw::SheetView::Flat;
        for (on, text) in [
            (&mut d.display.bend_centerlines, "Bend Centerlines"),
            (&mut d.display.bend_extents, "Bend Extents"),
        ] {
            ui.add_enabled(flat, egui::Checkbox::new(on, text))
                .on_disabled_hover_text("Flat pattern views only");
        }
        let ui = &mut cols[1];
        ui.add_enabled(
            d.projected,
            egui::Checkbox::new(&mut d.display.align_to_base, "Align to Base"),
        )
        .on_disabled_hover_text("Projected views only");
        planned_check(
            ui,
            "Definition in Base View",
            "With section and detail views (stage D2)",
        );
        let mut ob = true;
        ui.add_enabled(false, egui::Checkbox::new(&mut ob, "Orientation from Base"))
            .on_disabled_hover_text("Projected views always take the parent's orientation for now");
        planned_check(ui, "Hatching", "Section views (stage D2)");
        ui.add_space(4.0);
        ui.add_enabled_ui(false, |ui| {
            ui.horizontal(|ui| {
                let mut c = d.display.center_justified;
                ui.radio_value(&mut c, true, "Centered");
                ui.radio_value(&mut c, false, "Fixed");
            });
        })
        .response
        .on_disabled_hover_text("Views stay centred on their geometry for now");
    });
}

fn recovery_tab(ui: &mut egui::Ui, _d: &mut ViewDialog) {
    planned_check(
        ui,
        "Include Surface Bodies",
        "Surface bodies in views: planned (spec 4 §3.2)",
    );
    planned_check(ui, "Include Mesh Bodies", "Planned (spec 4 §3.2)");
    planned_check(
        ui,
        "All Model Dimensions",
        "Retrieve model dimensions: stage D3",
    );
    planned_check(
        ui,
        "Use Work Features",
        "Work features as reference lines: planned",
    );
}

// ---- painting -------------------------------------------------------------------------

fn dashed_rect(p: &egui::Painter, a: Pos2, b: Pos2, c: Color32) {
    let r = Rect::from_two_pos(a, b);
    let pts = [
        r.left_top(),
        r.right_top(),
        r.right_bottom(),
        r.left_bottom(),
        r.left_top(),
    ];
    p.extend(Shape::dashed_line(&pts, Stroke::new(1.2, c), 6.0, 4.0));
}

impl CadCraftApp {
    /// Properties of the selected annotation: its kind and its layer (By
    /// Standard = the Object Defaults' layer of its kind; Inventor's Format
    /// › Layer list).
    fn annotation_properties(
        &mut self,
        ui: &mut egui::Ui,
        a: &crate::drawing::annot::Annotation,
        label_w: f32,
    ) {
        let Some(d) = self.drawing() else {
            return;
        };
        let layers: Vec<String> = d.styles.layers.iter().map(|l| l.name.clone()).collect();
        let by_standard = {
            let mut plain = a.clone();
            plain.layer = None;
            plain.layer_name(&d.styles.defaults).to_owned()
        };
        let mut layer = a.layer.clone();
        let mut dim = match &a.kind {
            crate::drawing::AnnotationKind::Dimension(d) => Some(d.clone()),
            _ => None,
        };
        let dim_before = dim.clone();
        let mark = match &a.kind {
            crate::drawing::AnnotationKind::Mark(m) => Some(m.clone()),
            _ => None,
        };
        egui::Grid::new("drw_ann_props")
            .num_columns(2)
            .min_col_width(label_w)
            .show(ui, |ui| {
                super::panels::plabel(ui, "Annotation");
                ui.label(annotation_kind_name(&a.kind));
                ui.end_row();
                super::panels::plabel(ui, "Layer");
                let shown = match &layer {
                    Some(l) => l.clone(),
                    None => format!("By Standard ({by_standard})"),
                };
                egui::ComboBox::from_id_salt("drw_ann_layer")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut layer,
                            None,
                            format!("By Standard ({by_standard})"),
                        );
                        for l in &layers {
                            ui.selectable_value(&mut layer, Some(l.clone()), l);
                        }
                    });
                ui.end_row();
                if let Some(d) = &mut dim {
                    dimension_rows(ui, d);
                }
            });
        if let Some(m) = mark {
            ui.add_space(6.0);
            self.mark_properties(ui, a.id, &m);
        }
        if dim != dim_before
            && let Some(d) = dim
        {
            let id = a.id;
            self.edit_drawing("Edit Dimension", move |doc| {
                if let Some(x) = doc
                    .sheet_mut()
                    .and_then(|s| s.annotations.iter_mut().find(|x| x.id == id))
                {
                    x.kind = crate::drawing::AnnotationKind::Dimension(d);
                }
            });
        }
        if layer != a.layer {
            let id = a.id;
            self.edit_drawing("Layer", move |d| {
                if let Some(x) = d
                    .sheet_mut()
                    .and_then(|s| s.annotations.iter_mut().find(|x| x.id == id))
                {
                    x.layer = layer;
                }
            });
        }
    }
}

/// The types a placed dimension can switch between.
pub(super) fn dimension_kinds(
    k: crate::drawing::DimKind,
) -> &'static [(crate::drawing::DimKind, &'static str)] {
    use crate::drawing::DimKind;
    match k {
        DimKind::Diameter | DimKind::Radius => {
            &[(DimKind::Diameter, "Diameter"), (DimKind::Radius, "Radius")]
        }
        DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned => &[
            (DimKind::Horizontal, "Horizontal"),
            (DimKind::Vertical, "Vertical"),
            (DimKind::Aligned, "Aligned"),
        ],
        DimKind::Angle => &[(DimKind::Angle, "Angle")],
        DimKind::AngleThree => &[(DimKind::AngleThree, "Angle")],
        DimKind::ArcLength | DimKind::ArcAngle => &[
            (DimKind::ArcLength, "Arc Length"),
            (DimKind::ArcAngle, "Angular"),
        ],
        DimKind::LinearDiameter => &[(DimKind::LinearDiameter, "Linear Diametric")],
    }
}

/// The Properties rows of a dimension: its type (radius / diameter for a
/// circle, horizontal / vertical / aligned for a distance; Inventor's
/// Dimension Type menu), the arrowheads at each end and the text's place.
fn dimension_rows(ui: &mut egui::Ui, d: &mut crate::drawing::Dimension) {
    use crate::drawing::DimKind;
    use crate::drawing::annot::ArrowSide;
    let kinds = dimension_kinds(d.dim);
    super::panels::plabel(ui, "Dimension Type");
    let name = kinds
        .iter()
        .find(|(k, _)| *k == d.dim)
        .map_or("", |(_, n)| *n);
    egui::ComboBox::from_id_salt("drw_dim_type")
        .selected_text(name)
        .show_ui(ui, |ui| {
            for (k, n) in kinds {
                ui.selectable_value(&mut d.dim, *k, *n);
            }
        });
    ui.end_row();
    if !matches!(
        d.dim,
        DimKind::Horizontal | DimKind::Vertical | DimKind::Aligned
    ) {
        return;
    }
    for (k, label) in [(0, "Arrowhead 1"), (1, "Arrowhead 2")] {
        super::panels::plabel(ui, label);
        ui.horizontal(|ui| {
            for (s, n) in [
                (ArrowSide::Auto, "Auto"),
                (ArrowSide::Inside, "Inside"),
                (ArrowSide::Outside, "Outside"),
            ] {
                ui.selectable_value(&mut d.arrows[k], s, n);
            }
        });
        ui.end_row();
    }
    super::panels::plabel(ui, "Text");
    ui.add_enabled_ui(d.shift != 0.0, |ui| {
        if ui
            .button("Center Text")
            .on_hover_text("Back to the middle of the dimension line")
            .clicked()
        {
            d.shift = 0.0;
        }
    });
    ui.end_row();
}

/// Display name of an annotation kind.
fn annotation_kind_name(k: &crate::drawing::AnnotationKind) -> &'static str {
    match k {
        crate::drawing::AnnotationKind::CenterMark { .. } => "Center Mark",
        crate::drawing::AnnotationKind::Centerline { .. } => "Centerline",
        crate::drawing::AnnotationKind::Dimension(_) => "Dimension",
        crate::drawing::AnnotationKind::HoleNote { .. } => "Hole and Thread Note",
        crate::drawing::AnnotationKind::ChamferNote(_) => "Chamfer Note",
        crate::drawing::AnnotationKind::LeaderText { .. } => "Leader Text",
        crate::drawing::AnnotationKind::BendNote { .. } => "Bend Note",
        crate::drawing::AnnotationKind::PartsList(_) => "Parts List",
        crate::drawing::AnnotationKind::BendTable(_) => "Bend Table",
        crate::drawing::AnnotationKind::DimSet(_) => "Dimension Set",
        crate::drawing::AnnotationKind::HoleTable(_) => "Hole Table",
        crate::drawing::AnnotationKind::Balloon(_) => "Balloon",
        crate::drawing::AnnotationKind::Table(_) => "Table",
        crate::drawing::AnnotationKind::RevisionTable(_) => "Revision Table",
        crate::drawing::AnnotationKind::RevisionTag(_) => "Revision Tag",
        crate::drawing::AnnotationKind::RevisionCloud(_) => "Revision Cloud",
        crate::drawing::AnnotationKind::Symbol(_) => "Sketched Symbol",
        crate::drawing::AnnotationKind::Mark(m) => match m.mark {
            crate::drawing::gdt::Mark::SurfaceTexture(_) => "Surface Texture Symbol",
            crate::drawing::gdt::Mark::ControlFrame(_) => "Feature Control Frame",
            crate::drawing::gdt::Mark::Datum { .. } => "Datum Identifier Symbol",
        },
        crate::drawing::AnnotationKind::Text { .. } => "Text",
    }
}

/// The colours of the sheet's layers this frame (`None`: the layer is off).
pub(super) struct LayerInks {
    pub border: Option<Color32>,
    pub visible: Option<Color32>,
    pub hidden: Option<Color32>,
}

impl CadCraftApp {
    /// The border, visible and hidden layers' colours of the drawing.
    pub(super) fn layer_inks(&self) -> LayerInks {
        let ink = |name: &str| {
            self.drawing().and_then(|d| match d.styles.pen(name) {
                Some(Prim::Pen { color, .. }) => {
                    Some(Color32::from_rgb(color[0], color[1], color[2]))
                }
                _ => None,
            })
        };
        let Some(d) = self.drawing() else {
            return LayerInks {
                border: Some(INK),
                visible: Some(INK),
                hidden: Some(HIDDEN_INK),
            };
        };
        let o = &d.styles.defaults;
        LayerInks {
            border: ink(&o.border_layer),
            visible: ink(&o.visible_layer),
            hidden: ink(&o.hidden_layer),
        }
    }
}

/// A view's lines in its layers' colours; a layer that is off is left out.
fn draw_view_inks(
    p: &egui::Painter,
    cam: &SheetCam,
    rect: Rect,
    v: &ShownView,
    visible: Option<Color32>,
    hidden: Option<Color32>,
    weights: [f64; 2],
) {
    paint_view(p, cam, rect, v, visible, hidden, weights);
}

/// A view's lines: visible solid (0.5 mm), hidden dashed (0.35 mm) when the
/// style shows them.
pub(super) fn draw_view_colored(
    p: &egui::Painter,
    cam: &SheetCam,
    rect: Rect,
    v: &ShownView,
    ink: Color32,
    weights: [f64; 2],
) {
    let hidden = if ink == INK {
        HIDDEN_INK
    } else {
        ink.gamma_multiply(0.7)
    };
    paint_view(p, cam, rect, v, Some(ink), Some(hidden), weights);
}

fn paint_view(
    p: &egui::Painter,
    cam: &SheetCam,
    rect: Rect,
    v: &ShownView,
    ink: Option<Color32>,
    hidden: Option<Color32>,
    weights: [f64; 2],
) {
    let Some(lines) = &v.lines else {
        return;
    };
    let pl = crate::drawing::annot::Placement {
        position: v.position,
        scale: v.scale,
        center: lines.center(),
        breaks: lines.breaks,
    };
    let map = |q: &[f64; 2]| cam.to_screen(rect, pl.to_sheet(*q));
    let w = ((weights[0] * cam.zoom) as f32).clamp(1.0, 4.0);
    let hw = ((weights[1] * cam.zoom) as f32).clamp(0.8, 3.0);
    if v.style == ViewStyle::HiddenShown
        && let Some(hidden) = hidden
    {
        let dash = ((3.0 * cam.zoom) as f32).clamp(3.0, 40.0);
        let gap = ((1.5 * cam.zoom) as f32).clamp(2.0, 20.0);
        for l in &lines.hidden {
            let pts: Vec<Pos2> = l.iter().map(map).collect();
            p.extend(Shape::dashed_line(&pts, Stroke::new(hw, hidden), dash, gap));
        }
    }
    let Some(ink) = ink else {
        return;
    };
    for l in &lines.visible {
        let pts: Vec<Pos2> = l.iter().map(map).collect();
        p.add(Shape::line(pts, Stroke::new(w, ink)));
    }
}

impl CadCraftApp {
    /// What a right click does to the running drawing command (Inventor's
    /// Done / Create): it ends, or a command with a first pick starts over.
    fn drw_right_click(&mut self, views: &[ShownView]) {
        match &self.drw.tool {
            // With a pick: the tool's menu (`dimension_menu`).
            Some(DrwTool::Dimension(d)) if *d != Default::default() => {}
            Some(DrwTool::Centerline(Some(_))) => {
                self.drw.tool = Some(DrwTool::Centerline(None));
            }
            Some(DrwTool::HoleNote(Some(_))) => {
                self.drw.tool = Some(DrwTool::HoleNote(None));
            }
            Some(DrwTool::LeaderText(Some(_))) => {
                self.drw.tool = Some(DrwTool::LeaderText(None));
            }
            Some(DrwTool::Balloon(Some(_))) => {
                self.drw.tool = Some(DrwTool::Balloon(None));
            }
            Some(DrwTool::Base | DrwTool::PartsList | DrwTool::AutoBalloon) => {}
            // Continue: the dimensions follow the cursor.
            Some(DrwTool::DimSet(d)) if !d.placing && d.ready() => {
                let mut d = d.clone();
                d.cont();
                self.drw.tool = Some(DrwTool::DimSet(d));
            }
            Some(DrwTool::DimSet(d)) if d.placing => {}
            // The tool itself arranges on the right click.
            Some(DrwTool::Arrange(_)) => {}
            // With a leader's end: pick again (`mark_tool`).
            Some(DrwTool::Mark(_)) => {}
            Some(DrwTool::ChamferNote(d)) if *d != Default::default() => {
                let mut d = d.clone();
                d.back();
                self.drw.tool = Some(DrwTool::ChamferNote(d));
            }
            Some(DrwTool::HoleTable(d)) => {
                let mut d = d.clone();
                d.cont();
                self.drw.tool = Some(DrwTool::HoleTable(d));
            }
            // Ends the section line (Inventor's Continue); a line not
            // started yet ends the command.
            Some(DrwTool::Section(d)) if d.clone().finish() => {
                let mut d = d.clone();
                d.finish();
                self.drw.tool = Some(DrwTool::Section(d));
            }
            Some(DrwTool::RevisionTag(Some(_))) => {
                self.drw.tool = Some(DrwTool::RevisionTag(None));
            }
            Some(DrwTool::Symbol(d, Some(_))) => {
                self.drw.tool = Some(DrwTool::Symbol(d.clone(), None));
            }
            // Closes the cloud; with no corners the command ends.
            Some(DrwTool::RevisionCloud(p)) if !p.is_empty() => {
                self.finish_revision_cloud(views);
            }
            _ => {
                self.drw.tool = None;
                self.bom_cancel();
            }
        }
    }
}
