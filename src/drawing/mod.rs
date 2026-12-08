//! Drawings (`docs/spec/4-drawings.md`): a drawing document holds sheets with
//! views of parts. GUI-free, like `assembly`, so the API can make and export
//! drawings headless.
//!
//! - [`DrawingDocument`]: the standard and the sheets.
//! - [`Sheet`]: size, orientation, border, title block and the views.
//! - [`DrawingView`]: what a view shows (a model and an orientation, or a
//!   parent and a direction), where it sits on the sheet, scale and style.
//! - [`hlr`]: the lines of a view (visible / hidden edges and silhouettes).
//!
//! Sheet coordinates are millimetres from the sheet's lower left corner.
//! View results (curves) are never stored: they are recomputed from the
//! model (spec §6.3 h).

pub mod annot;
pub mod arrange;
pub mod bend_table;
pub mod brk;
pub mod chamfer_note;
pub mod dimset;
pub mod dimtext;
pub mod dxf_out;
pub mod fields;
pub mod fits;
pub mod gdt;
pub mod hlr;
pub mod hole_table;
pub mod participation;
pub mod parts;
pub mod pat;
pub mod pdf;
pub mod render;
pub mod resources;
pub mod revision;
pub mod rich;
pub mod sheet;
pub mod style;
pub mod table;
pub mod view_sketch;

use serde::{Deserialize, Serialize};

use crate::document::DocRef;
use crate::kernel::Vector3;

pub use annot::{Annotation, AnnotationKind, DimKind, Dimension, PointRef, PointRole};
pub use sheet::{Orientation, SheetSize, TitleField};

/// A drawing document.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct DrawingDocument {
    /// The drafting standard (projection type, defaults).
    #[serde(default)]
    pub standard: DrawingStandard,
    /// The sheets, in browser order (at least one).
    pub sheets: Vec<Sheet>,
    /// The sheet shown (index into `sheets`).
    #[serde(default)]
    pub active_sheet: usize,
    /// The next view id (ids are never reused).
    #[serde(default = "one")]
    pub next_view_id: u32,
    /// The next annotation id (never reused).
    #[serde(default = "one")]
    pub next_annotation_id: u32,
    /// The drawing's styles (Style and Standard Editor).
    #[serde(default)]
    pub styles: style::DrawingStyles,
    /// The next drawing sketch id (never reused; spec 4.12).
    #[serde(default = "one")]
    pub next_sketch_id: u32,
    /// Drawing Resources: the user's title blocks (spec 4.13); old builds
    /// ignore them.
    #[serde(default, skip_serializing_if = "resources::Resources::is_empty")]
    pub resources: resources::Resources,
}

fn one() -> u32 {
    1
}

impl Default for DrawingDocument {
    fn default() -> Self {
        Self::new(DrawingStandard::default())
    }
}

/// The drafting standard of a drawing (Style and Standard Editor ›
/// Standard): only what the views need so far.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DrawingStandard {
    /// The standard's family.
    pub kind: StandardKind,
    /// First angle (ISO) or third angle (ANSI) projection.
    pub projection: Projection,
}

impl Default for DrawingStandard {
    fn default() -> Self {
        Self::of(StandardKind::Iso)
    }
}

impl DrawingStandard {
    /// The defaults of a standard family.
    pub fn of(kind: StandardKind) -> Self {
        Self {
            kind,
            projection: match kind {
                StandardKind::Ansi => Projection::ThirdAngle,
                _ => Projection::FirstAngle,
            },
        }
    }
}

/// Standard families of the New Drawing templates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandardKind {
    /// ISO (the default).
    Iso,
    /// ANSI (inch-based sheets, third angle).
    Ansi,
    /// DIN.
    Din,
}

impl StandardKind {
    /// Every family, for the UI.
    pub const ALL: [StandardKind; 3] = [StandardKind::Iso, StandardKind::Ansi, StandardKind::Din];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            StandardKind::Iso => "ISO",
            StandardKind::Ansi => "ANSI",
            StandardKind::Din => "DIN",
        }
    }
}

/// Where projected views go relative to their parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Projection {
    /// ISO: the view of the right side is placed on the left.
    FirstAngle,
    /// ANSI: the view of the right side is placed on the right.
    ThirdAngle,
}

/// One sheet of a drawing.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Sheet {
    /// Name shown in the browser ("Sheet:1").
    pub name: String,
    /// Paper size.
    pub size: SheetSize,
    /// Landscape or portrait.
    pub orientation: Orientation,
    /// Revision text (Edit Sheet).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub revision: String,
    /// Not counted in "Sheet n of m".
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_count: bool,
    /// Skipped when printing / exporting all sheets.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclude_from_printing: bool,
    /// Draw the border (with zones).
    #[serde(default = "yes")]
    pub border: bool,
    /// Draw the title block (lower right corner).
    #[serde(default = "yes")]
    pub title_block: bool,
    /// The views.
    #[serde(default)]
    pub views: Vec<DrawingView>,
    /// Dimensions, centre marks, centrelines, texts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<Annotation>,
    /// Sketches on the sheet itself (sheet mm; spec 4.12; old builds leave
    /// them out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketches: Vec<view_sketch::DrawingSketch>,
    /// This sheet's border parameters (zones, labels, margins; spec 4.13
    /// §3.3); `None` = the standard's default border. Old builds ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_params: Option<resources::ZoneParams>,
    /// The user's title block on this sheet (spec 4.13 §3.2); `None` = the
    /// standard's. Old builds ignore it and show the standard's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_def: Option<resources::PlacedTitle>,
    /// The user's border on this sheet (spec 4.13 §3.3; name and prompted
    /// values); `None` = the default border. Old builds ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub border_def: Option<resources::PlacedTitle>,
    /// The view whose model feeds this sheet's model fields; `None` or a
    /// view that is gone: the first view. Old builds ignore it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_view: Option<u32>,
}

fn yes() -> bool {
    true
}

impl Sheet {
    /// A sheet with a border and a title block.
    pub fn new(name: impl Into<String>, size: SheetSize, orientation: Orientation) -> Self {
        Self {
            name: name.into(),
            size,
            orientation,
            revision: String::new(),
            exclude_from_count: false,
            exclude_from_printing: false,
            border: true,
            title_block: true,
            views: Vec::new(),
            annotations: Vec::new(),
            sketches: Vec::new(),
            border_params: None,
            title_def: None,
            border_def: None,
            source_view: None,
        }
    }

    /// Width and height in mm.
    pub fn dims(&self) -> (f64, f64) {
        self.size.dims(self.orientation)
    }

    /// The view with `id`.
    pub fn view(&self, id: u32) -> Option<&DrawingView> {
        self.views.iter().find(|v| v.id == id)
    }

    /// The view with `id`, mutable.
    pub fn view_mut(&mut self, id: u32) -> Option<&mut DrawingView> {
        self.views.iter_mut().find(|v| v.id == id)
    }
}

/// Orientations of a base view (model Z up, front looks along +Y): the
/// standard ones and any other set with the ViewCube or Custom View.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum ViewOrientation {
    /// From −Y.
    Front,
    /// From +Y.
    Back,
    /// From +Z.
    Top,
    /// From −Z.
    Bottom,
    /// From −X.
    Left,
    /// From +X.
    Right,
    /// Isometric from front, right, top.
    IsoTopRight,
    /// Isometric from front, left, top.
    IsoTopLeft,
    /// Isometric from front, right, bottom.
    IsoBottomRight,
    /// Isometric from front, left, bottom.
    IsoBottomLeft,
    /// Any other direction (format revision 27): towards the viewer and up
    /// on the sheet, unit vectors in model coordinates.
    Custom {
        /// Towards the viewer.
        toward: [f64; 3],
        /// Up on the sheet.
        up: [f64; 3],
    },
}

impl ViewOrientation {
    /// Every orientation, in the dialog's order.
    pub const ALL: [ViewOrientation; 10] = [
        ViewOrientation::Front,
        ViewOrientation::Top,
        ViewOrientation::Right,
        ViewOrientation::Back,
        ViewOrientation::Bottom,
        ViewOrientation::Left,
        ViewOrientation::IsoTopRight,
        ViewOrientation::IsoTopLeft,
        ViewOrientation::IsoBottomRight,
        ViewOrientation::IsoBottomLeft,
    ];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            ViewOrientation::Front => "Front",
            ViewOrientation::Back => "Back",
            ViewOrientation::Top => "Top",
            ViewOrientation::Bottom => "Bottom",
            ViewOrientation::Left => "Left",
            ViewOrientation::Right => "Right",
            ViewOrientation::IsoTopRight => "Iso Top Right",
            ViewOrientation::IsoTopLeft => "Iso Top Left",
            ViewOrientation::IsoBottomRight => "Iso Bottom Right",
            ViewOrientation::IsoBottomLeft => "Iso Bottom Left",
            ViewOrientation::Custom { .. } => "Custom",
        }
    }

    /// The orientation showing `frame`: a standard one when it is that
    /// (within 1e-6), else `Custom`.
    pub fn from_frame(frame: &ViewFrame) -> Self {
        let near = |a: Vector3, b: Vector3| (a - b).norm() < 1e-6;
        Self::ALL
            .into_iter()
            .find(|o| {
                let f = o.frame();
                near(f.toward, frame.toward) && near(f.up, frame.up)
            })
            .unwrap_or(ViewOrientation::Custom {
                toward: frame.toward.into(),
                up: frame.up.into(),
            })
    }

    /// The view's frame.
    pub fn frame(self) -> ViewFrame {
        let (x, y, z) = (Vector3::x(), Vector3::y(), Vector3::z());
        // (towards the viewer, up on the sheet)
        let (toward, up) = match self {
            ViewOrientation::Front => (-y, z),
            ViewOrientation::Back => (y, z),
            ViewOrientation::Top => (z, y),
            ViewOrientation::Bottom => (-z, -y),
            ViewOrientation::Left => (-x, z),
            ViewOrientation::Right => (x, z),
            ViewOrientation::IsoTopRight => (x - y + z, z),
            ViewOrientation::IsoTopLeft => (-x - y + z, z),
            ViewOrientation::IsoBottomRight => (x - y - z, -z),
            ViewOrientation::IsoBottomLeft => (-x - y - z, -z),
            ViewOrientation::Custom { toward, up } => (toward.into(), up.into()),
        };
        ViewFrame::new(toward, up)
    }
}

/// Where a projected view lies from its parent on the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProjectDir {
    /// Above.
    Up,
    /// Below.
    Down,
    /// Left.
    Left,
    /// Right.
    Right,
    /// Diagonal: an isometric view (signs of sheet x and y).
    Iso(i8, i8),
}

impl ProjectDir {
    /// The direction of a sheet offset `(dx, dy)` from the parent: within
    /// ±30° of an axis it is orthographic, otherwise isometric.
    pub fn from_offset(dx: f64, dy: f64) -> Option<Self> {
        if dx.hypot(dy) < 1e-9 {
            return None;
        }
        let a = dy.atan2(dx).to_degrees();
        let near = |c: f64| {
            let d = (a - c + 540.0).rem_euclid(360.0) - 180.0;
            d.abs() <= 30.0
        };
        Some(if near(0.0) {
            ProjectDir::Right
        } else if near(90.0) {
            ProjectDir::Up
        } else if near(180.0) {
            ProjectDir::Left
        } else if near(-90.0) {
            ProjectDir::Down
        } else {
            ProjectDir::Iso(dx.signum() as i8, dy.signum() as i8)
        })
    }

    /// Orthographic (aligned with the parent).
    pub fn is_ortho(self) -> bool {
        !matches!(self, ProjectDir::Iso(..))
    }
}

/// A view's projection frame: unit vectors in model space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewFrame {
    /// Sheet right.
    pub right: Vector3,
    /// Sheet up.
    pub up: Vector3,
    /// Towards the viewer (the eye looks along `-toward`).
    pub toward: Vector3,
}

impl ViewFrame {
    /// The frame looking along `-toward`, with `up` projected square to it.
    pub fn new(toward: Vector3, up: Vector3) -> Self {
        let n = toward.normalize();
        let mut u = up - n * up.dot(&n);
        if u.norm() < 1e-9 {
            u = Vector3::z() - n * n.z;
            if u.norm() < 1e-9 {
                u = Vector3::y();
            }
        }
        let u = u.normalize();
        Self {
            right: u.cross(&n),
            up: u,
            toward: n,
        }
    }

    /// The frame of a view projected from this one in `dir`.
    pub fn projected(&self, dir: ProjectDir, projection: Projection) -> ViewFrame {
        // Third angle: the view on the right shows the right side.
        let s = match projection {
            Projection::ThirdAngle => 1.0,
            Projection::FirstAngle => -1.0,
        };
        let (r, u, n) = (self.right, self.up, self.toward);
        match dir {
            ProjectDir::Right => ViewFrame::new(r * s, u),
            ProjectDir::Left => ViewFrame::new(-r * s, u),
            // Third angle: the parent's near side faces the parent; first
            // angle: away from it.
            ProjectDir::Up => ViewFrame::new(u * s, -n * s),
            ProjectDir::Down => ViewFrame::new(-u * s, n * s),
            ProjectDir::Iso(dx, dy) => {
                let toward = n + r * (s * f64::from(dx)) + u * (s * f64::from(dy));
                ViewFrame::new(toward, u)
            }
        }
    }

    /// A model point on the view plane (unscaled mm).
    pub fn project(&self, p: &crate::kernel::Point3) -> [f64; 2] {
        let v = p.coords;
        [v.dot(&self.right), v.dot(&self.up)]
    }

    /// The depth of a model point (larger = nearer the viewer).
    pub fn depth(&self, p: &crate::kernel::Point3) -> f64 {
        p.coords.dot(&self.toward)
    }
}

/// What a view shows.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum ViewKind {
    /// Base View: a model in a standard orientation.
    Base {
        /// The part (same project or a linked file).
        model: DocRef,
        /// Its orientation.
        orientation: ViewOrientation,
    },
    /// Projected View from another view.
    Projected {
        /// The parent view's id.
        parent: u32,
        /// Where it lies from the parent.
        dir: ProjectDir,
    },
    /// Section View: the parent cut along a line (full depth or to a
    /// distance).
    Section {
        /// The parent view's id.
        parent: u32,
        /// The section line's ends in the parent's view plane (model mm,
        /// unscaled, as `ViewFrame::project`).
        a: [f64; 2],
        /// Second end.
        b: [f64; 2],
        /// The side of the line the view lies on (+1: left of a → b).
        side: i8,
        /// Points between `a` and `b` of a line of several segments (an
        /// offset section; format revision 39); the view looks square to
        /// the first segment.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        mid: Vec<[f64; 2]>,
        /// Method Aligned (a line of several segments): the material behind
        /// the later segments is turned about the bends into the first
        /// segment's plane; false: Projected. Old builds read it as
        /// Projected.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aligned: bool,
        /// The model geometry each point of the line (`a`, `mid`, `b`) was
        /// snapped to, so the line follows the model when it changes;
        /// `None`: a free point. Old builds keep the points where they are.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        anchors: Vec<Option<LineAnchor>>,
        /// Section Depth Distance (model mm behind the cut: what lies
        /// farther is left out); `None`: Full. Old builds draw it Full.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        depth: Option<f64>,
        /// The line's sketch in the parent's view plane (its lines end to
        /// end are `a`, `mid`, `b`); `None`: drawn before sketches (made
        /// from the points when edited). Old builds keep the points.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sketch: Option<Box<view_sketch::ViewSketch>>,
    },
    /// Auxiliary View: square to a line (an edge) of the parent.
    Auxiliary {
        /// The parent view's id.
        parent: u32,
        /// The edge's ends in the parent's view plane.
        a: [f64; 2],
        /// Second end.
        b: [f64; 2],
        /// The side of the line the view lies on.
        side: i8,
    },
    /// Detail View: an enlarged circle or rectangle of the parent.
    Detail {
        /// The parent view's id.
        parent: u32,
        /// Fence centre in the parent's view plane.
        center: [f64; 2],
        /// Fence radius (model mm); a rectangle's half diagonal's larger
        /// side, so old builds draw a circle round it.
        radius: f64,
        /// Fence Shape Rectangular: half its width and height (model mm);
        /// `None`: Circular.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        rect: Option<[f64; 2]>,
        /// Cutout Shape Jagged (false: Smooth; views before it were smooth).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        jagged: bool,
        /// Display Full Detail Boundary (Smooth only).
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        full_boundary: bool,
        /// Display Connection Line (with the full boundary).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        connection: bool,
    },
    /// Draft View: no model, only the view's own sketches (spec 4.12;
    /// format revision 65).
    Draft,
    /// Overlay View: the parent's assembly in another Positional
    /// Representation (and optionally another Design View), drawn over the
    /// parent in phantom lines (format revision 77).
    Overlay {
        /// The parent (an assembly view).
        parent: u32,
        /// The positional representation shown (`positional` in files:
        /// the view's own `position` is its place on the sheet).
        #[serde(rename = "positional")]
        position: u32,
        /// The design view representation (`None`: the parent's).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        design: Option<u32>,
    },
}

fn is_true(b: &bool) -> bool {
    *b
}

/// How a new detail view looks (the Detail View command's options).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DetailLook {
    /// Fence Shape Rectangular: half width and height (`None`: Circular).
    pub rect: Option<[f64; 2]>,
    /// Cutout Shape Jagged.
    pub jagged: bool,
    /// Display Full Detail Boundary.
    pub full_boundary: bool,
    /// Display Connection Line.
    pub connection: bool,
}

impl Default for DetailLook {
    /// Inventor's defaults: circular, jagged, no boundary, no connection.
    fn default() -> Self {
        Self {
            rect: None,
            jagged: true,
            full_boundary: false,
            connection: false,
        }
    }
}

/// What a view's lines are computed from.
#[derive(Clone, Debug, PartialEq)]
pub enum LinesJob {
    /// The model seen in a frame (aligned / cut for section and auxiliary
    /// views).
    Model {
        /// The part.
        model: DocRef,
        /// The view's frame.
        frame: ViewFrame,
        /// Alignment with the parent and the cut.
        aligned: Option<Box<hlr::Aligned>>,
        /// The flat pattern instead of the folded part.
        flat: bool,
        /// The assembly's representations.
        reps: ViewReps,
    },
    /// The parent's lines inside a circle.
    Detail {
        /// The parent view.
        parent: u32,
        /// The fence (parent's view plane).
        fence: hlr::Fence,
    },
}

/// Display style (Drawing View › Style).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ViewStyle {
    /// Visible and hidden lines.
    HiddenShown,
    /// Visible lines only (the default).
    #[default]
    HiddenRemoved,
    /// Shaded (with visible edges).
    Shaded,
}

impl ViewStyle {
    /// Every style, for the dialog.
    pub const ALL: [ViewStyle; 3] = [
        ViewStyle::HiddenShown,
        ViewStyle::HiddenRemoved,
        ViewStyle::Shaded,
    ];

    /// Display name.
    pub fn label(self) -> &'static str {
        match self {
            ViewStyle::HiddenShown => "Hidden Line",
            ViewStyle::HiddenRemoved => "Hidden Line Removed",
            ViewStyle::Shaded => "Shaded",
        }
    }
}

/// Drawing View › Display Options.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct DisplayOptions {
    /// Thread features (off by default).
    pub thread_feature: bool,
    /// Tangent edges.
    pub tangent_edges: bool,
    /// Tangent edges shortened.
    pub foreshortened: bool,
    /// Edges hidden by interference (assemblies).
    pub interference_edges: bool,
    /// Keep a projected view aligned with its parent.
    pub align_to_base: bool,
    /// Show section lines / detail fences of child views.
    pub definition_in_base: bool,
    /// Take the orientation from the parent.
    pub orientation_from_base: bool,
    /// Hatching of section views.
    pub hatching: bool,
    /// The view stays centred on its geometry (else Fixed).
    pub center_justified: bool,
    /// Flat pattern views: bend centre lines.
    pub bend_centerlines: bool,
    /// Flat pattern views: the lines where each bend starts and ends.
    pub bend_extents: bool,
    /// Section Standard Parts (spec 4.15).
    #[serde(skip_serializing_if = "participation::StandardSection::is_default")]
    pub standard_section: participation::StandardSection,
}

impl Default for DisplayOptions {
    fn default() -> Self {
        Self {
            thread_feature: false,
            tangent_edges: true,
            foreshortened: false,
            interference_edges: false,
            align_to_base: true,
            definition_in_base: true,
            orientation_from_base: true,
            hatching: true,
            center_justified: true,
            bend_centerlines: true,
            bend_extents: true,
            standard_section: Default::default(),
        }
    }
}

/// Drawing View › Recovery Options.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RecoveryOptions {
    /// Include surface bodies.
    pub surface_bodies: bool,
    /// Include mesh bodies.
    pub mesh_bodies: bool,
    /// Retrieve all model dimensions planar to the view.
    pub model_dimensions: bool,
    /// Work features as reference lines.
    pub work_features: bool,
}

/// The representations an assembly's view stands in (spec 3.9): `None` follows
/// the assembly's active one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ViewReps {
    /// View representation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<u32>,
    /// Positional representation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position: Option<u32>,
    /// Variant.
    #[serde(default, skip_serializing_if = "Option::is_none", alias = "state")]
    pub variant: Option<u32>,
}

impl ViewReps {
    /// Follows the assembly in everything.
    pub fn is_active(&self) -> bool {
        *self == Self::default()
    }
}

/// One view on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingView {
    /// Identity inside the drawing (never reused).
    pub id: u32,
    /// View identifier shown in the label ("VIEW1", "A").
    pub identifier: String,
    /// What it shows.
    #[serde(flatten)]
    pub kind: ViewKind,
    /// Centre on the sheet (mm).
    pub position: [f64; 2],
    /// Scale (sheet mm per model mm).
    pub scale: f64,
    /// Follow the parent's scale (projected views).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub scale_from_base: bool,
    /// Display style.
    #[serde(default)]
    pub style: ViewStyle,
    /// Follow the parent's style (projected views).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub style_from_base: bool,
    /// The label below the view is shown.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub label_visible: bool,
    /// Raster View (pixel based, fast).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub raster: bool,
    /// Display Options.
    #[serde(default)]
    pub display: DisplayOptions,
    /// Recovery Options.
    #[serde(default)]
    pub recovery: RecoveryOptions,
    /// Sheet Metal View of a sheet metal part (base views; the others
    /// follow their base).
    #[serde(default, skip_serializing_if = "SheetView::is_folded")]
    pub sheet_metal: SheetView,
    /// Break operations (spec 4.10; old builds draw the view whole).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub breaks: Vec<brk::ViewBreak>,
    /// Break Out operations (spec 4.11; old builds draw the view whole).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub break_outs: Vec<BreakOut>,
    /// The assembly's representations this base view shows (spec 3.9; the others
    /// follow their base; old builds show the assembly as it was saved).
    #[serde(default, skip_serializing_if = "ViewReps::is_active")]
    pub reps: ViewReps,
    /// The view's own sketches (its view plane, model mm: they move and scale
    /// with it; spec 4.12; old builds leave them out).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sketches: Vec<view_sketch::DrawingSketch>,
    /// Section views of assemblies: this view's own Section Participation
    /// of components (spec 4.15; old builds cut every component).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participation: Vec<participation::ParticipationOverride>,
}

/// A Break Out of a view (spec 4.11): inside a closed profile drawn on the
/// view, the material between the viewer and the depth is cut away.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BreakOut {
    /// The profile's closed loops (the view plane, model mm; loops inside
    /// others are holes).
    pub profile: Vec<Vec<[f64; 2]>>,
    /// How deep it cuts.
    pub depth: BreakOutDepth,
    /// Section All Parts (assemblies).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub section_all: bool,
    /// The view sketch the profile was drawn in (Edit Break Out Sketch
    /// opens it again; the profile is what draws).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sketch: Option<Box<view_sketch::ViewSketch>>,
    /// Suppressed: kept, but the view is drawn as if it were not there
    /// (old builds draw it).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suppressed: bool,
}

impl BreakOut {
    /// The break out of `view` under view-plane point `q`: the last one
    /// shown whose profile holds it.
    pub fn under(outs: &[BreakOut], q: [f64; 2]) -> Option<usize> {
        outs.iter().rposition(|b| {
            !b.suppressed && b.profile.iter().filter(|l| hlr::inside_loop(l, q)).count() % 2 == 1
        })
    }
}

/// Break Out › Depth.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum BreakOutDepth {
    /// From Point: the cut lies `depth` behind `point` (a model point,
    /// picked in any view of the model), square to the view.
    FromPoint {
        /// The picked point (model mm; its component along the view's
        /// direction is what counts).
        point: [f64; 3],
        /// How far behind it (mm).
        depth: f64,
        /// To Hole: the hole (`HoleInstance::key`) whose axis the cut goes
        /// through; `point` is then on that axis and `depth` 0 (old builds
        /// read it as From Point and cut at the same place).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hole: Option<String>,
    },
    /// Through Part: everything inside the profile is cut away.
    ThroughPart,
    /// To Sketch (format revision 60): the cut follows a straight line
    /// sketched in another view of the model — the plane through it along
    /// that view's direction (a line inclined in that view cuts this one
    /// at a slant).
    ToSketch {
        /// The view the line is sketched in.
        view: u32,
        /// The line's ends in that view's plane (model mm), so the cut
        /// follows that view's orientation.
        line: [[f64; 2]; 2],
        /// The sketch it was drawn in (opened again to change it).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sketch: Option<Box<view_sketch::ViewSketch>>,
    },
}

impl BreakOut {
    /// The removed region in a view seen in `frame`; `frame_of` gives the
    /// frames of other views (To Sketch). `None` when the depth cannot be
    /// resolved (the sketch's view is gone or sees the line edge-on): the
    /// view is drawn without it.
    pub fn cut(
        &self,
        frame: &ViewFrame,
        frame_of: &dyn Fn(u32) -> Option<ViewFrame>,
    ) -> Option<hlr::OutCut> {
        let (depth, slope) = match &self.depth {
            BreakOutDepth::FromPoint { point, depth, .. } => (
                frame.depth(&crate::kernel::Point3::new(point[0], point[1], point[2])) - depth,
                [0.0, 0.0],
            ),
            BreakOutDepth::ThroughPart => (-1e12, [0.0, 0.0]),
            BreakOutDepth::ToSketch { view, line, .. } => {
                break_out_sketch_plane(*line, &frame_of(*view)?, frame).ok()?
            }
        };
        Some(
            hlr::OutCut::new(self.profile.clone(), depth)
                .sloped(slope)
                .every_part(self.section_all),
        )
    }
}

/// Break Out › To Sketch: the cut plane through `line` (two points in the
/// plane of the view seen in `other`) along that view's direction, as seen
/// in `frame`: its depth at the view plane's origin and how the depth
/// changes along x and y. Refused when the line has no length or `frame`
/// sees the plane edge-on (the same view, or a line square to it).
pub fn break_out_sketch_plane(
    line: [[f64; 2]; 2],
    other: &ViewFrame,
    frame: &ViewFrame,
) -> Result<(f64, [f64; 2]), &'static str> {
    let at = |q: [f64; 2]| other.right * q[0] + other.up * q[1];
    let along = at([line[1][0] - line[0][0], line[1][1] - line[0][1]]);
    let n = along
        .cross(&other.toward)
        .try_normalize(1e-12)
        .ok_or("the sketch line has no length")?;
    let nt = n.dot(&frame.toward);
    if nt.abs() < 1e-6 {
        return Err("the sketch line is seen edge-on from this view (sketch it in another view)");
    }
    let c = n.dot(&at(line[0]));
    Ok((c / nt, [-n.dot(&frame.right) / nt, -n.dot(&frame.up) / nt]))
}

/// Break Out › To Hole: the point of hole `h` the cut goes through, seen in
/// `frame` (the cut is square to the view, so the hole's axis must lie
/// across it).
pub fn break_out_hole_point(
    h: &crate::part::hole::HoleInstance,
    frame: &ViewFrame,
) -> Result<[f64; 3], &'static str> {
    let d = h
        .direction
        .try_normalize(1e-12)
        .ok_or("the hole has no axis")?;
    if d.dot(&frame.toward).abs() > 1e-3 {
        return Err("the hole's axis must lie across the view (pick a hole seen from the side)");
    }
    let o = h.origin;
    Ok([o.x, o.y, o.z])
}

/// What a view of a sheet metal part shows (Drawing View › Sheet Metal
/// View).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SheetView {
    /// The folded model.
    #[default]
    Folded,
    /// The flat pattern, in its own frame (top face towards +Z, flat x along
    /// +X), with its bend lines.
    Flat,
}

impl SheetView {
    fn is_folded(&self) -> bool {
        *self == SheetView::Folded
    }
}

impl DrawingView {
    /// The parent's id (every view but a base view).
    pub fn parent(&self) -> Option<u32> {
        match self.kind {
            ViewKind::Projected { parent, .. }
            | ViewKind::Section { parent, .. }
            | ViewKind::Auxiliary { parent, .. }
            | ViewKind::Detail { parent, .. }
            | ViewKind::Overlay { parent, .. } => Some(parent),
            ViewKind::Base { .. } | ViewKind::Draft => None,
        }
    }

    /// The label under the view (identifier and scale), when shown.
    pub fn label_lines(&self, scale: f64) -> Vec<String> {
        let scale = format!("SCALE {}", scale_text(scale).replace(' ', ""));
        match self.kind {
            ViewKind::Section { .. } => {
                vec![format!("SECTION {0}-{0}", self.identifier), scale]
            }
            ViewKind::Detail { .. } => vec![format!("DETAIL {}", self.identifier), scale],
            ViewKind::Auxiliary { .. } => vec![format!("VIEW {}", self.identifier), scale],
            _ => vec![self.identifier.clone(), scale],
        }
    }
}

/// The end of a section line's first segment (its view looks square to it).
fn first_segment_end(k: &ViewKind) -> Option<[f64; 2]> {
    match k {
        ViewKind::Section { mid, .. } => mid.first().copied(),
        _ => None,
    }
}

/// A point of a section line tied to an edge of its parent view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LineAnchor {
    /// The edge's persistent name.
    pub edge: String,
    /// Which point of it.
    pub at: AnchorAt,
}

/// The point of an edge a section line's point sits on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AnchorAt {
    /// Its start.
    Start,
    /// Its end.
    End,
    /// The centre of its circle.
    Center,
    /// The middle of a straight edge.
    Middle,
}

impl LineAnchor {
    /// The edge point of `lines` that `q` (view plane) lies on: centres
    /// first, then ends, then middles of straight edges.
    pub fn find(lines: &hlr::ViewLines, q: [f64; 2]) -> Option<LineAnchor> {
        let tol = 1e-4 * (1.0 + q[0].abs().max(q[1].abs()));
        let near = |p: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) < tol;
        let named = || {
            lines
                .edges
                .iter()
                .filter_map(|e| Some((e.name.clone()?, e)))
        };
        let pick = |at: AnchorAt| {
            named().find_map(|(name, e)| {
                LineAnchor::point_of(e, at)
                    .filter(|p| near(*p))
                    .map(|_| LineAnchor { edge: name, at })
            })
        };
        pick(AnchorAt::Center)
            .or_else(|| pick(AnchorAt::Start))
            .or_else(|| pick(AnchorAt::End))
            .or_else(|| pick(AnchorAt::Middle))
    }

    fn point_of(e: &hlr::ViewEdge, at: AnchorAt) -> Option<[f64; 2]> {
        match at {
            AnchorAt::Start => Some(e.a),
            AnchorAt::End => Some(e.b),
            AnchorAt::Center => e.circle.map(|(c, _)| c),
            AnchorAt::Middle => e
                .straight
                .then(|| [(e.a[0] + e.b[0]) * 0.5, (e.a[1] + e.b[1]) * 0.5]),
        }
    }

    /// Where the anchor is in `lines` now; `None` when its edge is gone.
    pub fn resolve(&self, lines: &hlr::ViewLines) -> Option<[f64; 2]> {
        lines
            .edges
            .iter()
            .filter(|e| e.name.as_deref() == Some(self.edge.as_str()))
            .find_map(|e| LineAnchor::point_of(e, self.at))
    }
}

impl ViewKind {
    /// A detail view's fence in its parent's view plane.
    pub fn fence(&self) -> Option<hlr::Fence> {
        match *self {
            ViewKind::Detail {
                center,
                radius,
                rect,
                jagged,
                ..
            } => Some(hlr::Fence {
                center,
                radius,
                half: rect,
                jagged,
            }),
            _ => None,
        }
    }

    /// A section view's line in its parent's view plane: `a`, the points
    /// between, `b`.
    pub fn section_line(&self) -> Option<Vec<[f64; 2]>> {
        match self {
            ViewKind::Section { a, b, mid, .. } => {
                let mut v = vec![*a];
                v.extend(mid.iter().copied());
                v.push(*b);
                Some(v)
            }
            _ => None,
        }
    }
}

/// Inventor's preset view scales.
pub const SCALES: [f64; 15] = [
    0.01, 0.02, 0.05, 0.1, 0.2, 0.25, 0.5, 1.0, 1.5, 2.0, 2.5, 4.0, 5.0, 10.0, 20.0,
];

/// A scale as drawings write it: `1 : 2`, `2 : 1`.
pub fn scale_text(s: f64) -> String {
    let fmt = |v: f64| {
        let t = format!("{v:.3}");
        t.trim_end_matches('0').trim_end_matches('.').to_string()
    };
    if s >= 1.0 {
        format!("{} : 1", fmt(s))
    } else {
        format!("1 : {}", fmt(1.0 / s))
    }
}

/// The largest preset scale at which a model extent `(w, h)` fills at most
/// `share` of a sheet `(sw, sh)`.
pub fn fit_scale(extent: (f64, f64), sheet: (f64, f64), share: f64) -> f64 {
    let (w, h) = (extent.0.max(1e-6), extent.1.max(1e-6));
    let want = (sheet.0 * share / w).min(sheet.1 * share / h);
    SCALES
        .iter()
        .rev()
        .copied()
        .find(|&s| s <= want)
        .unwrap_or(SCALES[0])
}

impl DrawingDocument {
    /// A drawing with one A3 landscape sheet of `standard`.
    pub fn new(standard: DrawingStandard) -> Self {
        let size = match standard.kind {
            StandardKind::Ansi => SheetSize::AnsiB,
            _ => SheetSize::A3,
        };
        Self {
            standard,
            sheets: vec![Sheet::new("Sheet:1", size, Orientation::Landscape)],
            active_sheet: 0,
            next_view_id: 1,
            next_annotation_id: 1,
            styles: style::DrawingStyles::of(standard.kind),
            next_sketch_id: 1,
            resources: resources::Resources::default(),
        }
    }

    /// The active sheet.
    pub fn sheet(&self) -> Option<&Sheet> {
        self.sheets.get(self.active_sheet)
    }

    /// The active sheet, mutable.
    pub fn sheet_mut(&mut self) -> Option<&mut Sheet> {
        self.sheets.get_mut(self.active_sheet)
    }

    /// Adds a sheet like the active one (New Sheet) and activates it.
    pub fn new_sheet(&mut self) -> usize {
        let (size, orientation) = self
            .sheet()
            .map_or((SheetSize::A3, Orientation::Landscape), |s| {
                (s.size, s.orientation)
            });
        let n = (1..)
            .find(|k| !self.sheets.iter().any(|s| s.name == format!("Sheet:{k}")))
            .unwrap_or(1);
        self.sheets
            .push(Sheet::new(format!("Sheet:{n}"), size, orientation));
        self.active_sheet = self.sheets.len() - 1;
        self.active_sheet
    }

    /// Deletes sheet `i` (never the last one). Returns whether it did.
    pub fn delete_sheet(&mut self, i: usize) -> bool {
        if self.sheets.len() < 2 || i >= self.sheets.len() {
            return false;
        }
        self.sheets.remove(i);
        if self.active_sheet >= self.sheets.len() || self.active_sheet > i {
            self.active_sheet = self.active_sheet.saturating_sub(1);
        }
        true
    }

    /// "n of m" for sheet `i`: excluded sheets are not counted.
    pub fn sheet_number(&self, i: usize) -> (usize, usize) {
        let counted: Vec<usize> = (0..self.sheets.len())
            .filter(|&k| !self.sheets[k].exclude_from_count)
            .collect();
        let n = counted.iter().position(|&k| k == i).map_or(0, |p| p + 1);
        (n, counted.len())
    }

    fn take_id(&mut self) -> u32 {
        let id = self.next_view_id.max(1);
        self.next_view_id = id + 1;
        id
    }

    fn next_identifier(&self) -> String {
        let used = |s: &str| {
            self.sheets
                .iter()
                .flat_map(|sh| &sh.views)
                .any(|v| v.identifier == s)
        };
        (1..)
            .map(|k| format!("VIEW{k}"))
            .find(|s| !used(s))
            .unwrap_or_default()
    }

    /// Places a base view of `model` on the active sheet; returns its id.
    pub fn add_base_view(
        &mut self,
        model: DocRef,
        orientation: ViewOrientation,
        position: [f64; 2],
        scale: f64,
        style: ViewStyle,
    ) -> Option<u32> {
        let identifier = self.next_identifier();
        let id = self.take_id();
        self.sheet_mut()?.views.push(DrawingView {
            id,
            identifier,
            kind: ViewKind::Base { model, orientation },
            position,
            scale,
            scale_from_base: false,
            style,
            style_from_base: false,
            label_visible: false,
            raster: false,
            display: DisplayOptions::default(),
            recovery: RecoveryOptions::default(),
            sheet_metal: SheetView::Folded,
            breaks: Vec::new(),
            break_outs: Vec::new(),
            reps: ViewReps::default(),
            sketches: Vec::new(),
            participation: Vec::new(),
        });
        Some(id)
    }

    /// Places a view projected from `parent` at sheet point `at`; an
    /// orthographic one is aligned with its parent. Returns its id.
    pub fn add_projected_view(&mut self, parent: u32, at: [f64; 2]) -> Option<u32> {
        let p = self.sheet()?.view(parent)?.clone();
        if p.kind == ViewKind::Draft {
            return None; // no model (spec 4.12)
        }
        let dir = ProjectDir::from_offset(at[0] - p.position[0], at[1] - p.position[1])?;
        let identifier = self.next_identifier();
        let id = self.take_id();
        let mut v = DrawingView {
            id,
            identifier,
            kind: ViewKind::Projected { parent, dir },
            position: at,
            scale: p.scale,
            scale_from_base: true,
            style: p.style,
            style_from_base: true,
            label_visible: !dir.is_ortho(),
            raster: p.raster,
            display: p.display,
            recovery: RecoveryOptions::default(),
            sheet_metal: SheetView::Folded,
            breaks: Vec::new(),
            break_outs: Vec::new(),
            reps: ViewReps::default(),
            sketches: Vec::new(),
            participation: Vec::new(),
        };
        align(&mut v.position, p.position, dir);
        self.sheet_mut()?.views.push(v);
        Some(id)
    }

    /// The model of view `id` (through its parents).
    pub fn source_model(&self, sheet: &Sheet) -> Option<DocRef> {
        sheet
            .source_view
            .and_then(|id| self.model_of(sheet, id))
            .or_else(|| sheet.views.first().and_then(|v| self.model_of(sheet, v.id)))
    }

    /// The model that view `id` of `sheet` shows (through its parents).
    pub fn model_of(&self, sheet: &Sheet, id: u32) -> Option<DocRef> {
        let mut v = sheet.view(id)?;
        for _ in 0..64 {
            match &v.kind {
                ViewKind::Base { model, .. } => return Some(*model),
                _ => v = sheet.view(v.parent()?)?,
            }
        }
        None
    }

    /// The representations of view `id` (through its parents, from its base).
    pub fn reps_of(&self, sheet: &Sheet, id: u32) -> ViewReps {
        // An overlay: its parent's, with its own positional (and design
        // view) representation.
        if let Some(ViewKind::Overlay {
            parent,
            position,
            design,
        }) = sheet.view(id).map(|v| &v.kind)
            && *parent != id
        {
            let mut r = self.reps_of(sheet, *parent);
            r.position = Some(*position);
            if design.is_some() {
                r.view = *design;
            }
            return r;
        }
        self.reps_of_base(sheet, id)
    }

    /// [`Self::reps_of`] read from the base view.
    fn reps_of_base(&self, sheet: &Sheet, id: u32) -> ViewReps {
        let mut v = sheet.view(id);
        for _ in 0..64 {
            match v {
                Some(x) if matches!(x.kind, ViewKind::Base { .. }) => return x.reps,
                Some(x) => v = x.parent().and_then(|p| sheet.view(p)),
                None => break,
            }
        }
        ViewReps::default()
    }

    /// Whether view `id` shows a flat pattern (through its parents).
    pub fn flat_of(&self, sheet: &Sheet, id: u32) -> bool {
        let mut v = sheet.view(id);
        for _ in 0..64 {
            match v {
                Some(x) if matches!(x.kind, ViewKind::Base { .. }) => {
                    return x.sheet_metal == SheetView::Flat;
                }
                Some(x) => v = x.parent().and_then(|p| sheet.view(p)),
                None => return false,
            }
        }
        false
    }

    /// The frame of a view square to line `a`–`b` of a parent seen in `fp`,
    /// lying on `side` of it: the line keeps its direction on the sheet (the
    /// views stay aligned), the viewer stands on the view's side in third
    /// angle and on the other side in first angle.
    pub fn line_frame(
        &self,
        fp: &ViewFrame,
        a: [f64; 2],
        b: [f64; 2],
        side: i8,
    ) -> Option<(ViewFrame, [f64; 2])> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let len = d[0].hypot(d[1]);
        if len < 1e-9 {
            return None;
        }
        let l = [d[0] / len, d[1] / len];
        let k = f64::from(side.signum());
        let s2 = [-l[1] * k, l[0] * k];
        let line3 = fp.right * l[0] + fp.up * l[1];
        let side3 = fp.right * s2[0] + fp.up * s2[1];
        let toward = match self.standard.projection {
            Projection::ThirdAngle => side3,
            Projection::FirstAngle => -side3,
        };
        let mut n = fp.toward;
        if line3.cross(&n).dot(&toward) < 0.0 {
            n = -n;
        }
        let up = line3 * l[1] + n * l[0];
        Some((ViewFrame::new(toward, up), l))
    }

    /// What view `id`'s lines are computed from.
    pub fn lines_job(&self, sheet: &Sheet, id: u32) -> Option<LinesJob> {
        let mut job = self.lines_job_whole(sheet, id)?;
        let v = sheet.view(id)?;
        if v.break_outs.iter().any(|b| !b.suppressed)
            && let LinesJob::Model { frame, aligned, .. } = &mut job
        {
            let frame_of = |id: u32| self.frame_of(sheet, id);
            let outs: Vec<hlr::OutCut> = v
                .break_outs
                .iter()
                .filter(|b| !b.suppressed)
                .filter_map(|b| b.cut(frame, &frame_of))
                .collect();
            match aligned {
                Some(a) => a.outs = outs,
                None => {
                    *aligned = Some(Box::new(hlr::Aligned {
                        parent: *frame,
                        line: [0.0, 0.0],
                        cut: None,
                        poly: Vec::new(),
                        unfold: false,
                        depth: None,
                        outs,
                        uncut: Vec::new(),
                    }))
                }
            }
        }
        Some(job)
    }

    /// [`Self::lines_job`] without the view's break outs.
    fn lines_job_whole(&self, sheet: &Sheet, id: u32) -> Option<LinesJob> {
        let v = sheet.view(id)?;
        let model = self.model_of(sheet, id)?;
        let flat = self.flat_of(sheet, id);
        let reps = self.reps_of(sheet, id);
        Some(match v.kind {
            ViewKind::Detail { parent, .. } => LinesJob::Detail {
                parent,
                fence: v.kind.fence()?,
            },
            ViewKind::Section { parent, a, b, .. } | ViewKind::Auxiliary { parent, a, b, .. } => {
                let unfold = matches!(v.kind, ViewKind::Section { aligned: true, .. });
                let depth = match v.kind {
                    ViewKind::Section { depth, .. } => depth.filter(|d| *d > 0.0),
                    _ => None,
                };
                let fp = self.frame_of(sheet, parent)?;
                let frame = self.frame_of(sheet, id)?;
                let poly = v.kind.section_line().unwrap_or_else(|| vec![a, b]);
                let b1 = poly.get(1).copied().unwrap_or(b);
                let d = [b1[0] - a[0], b1[1] - a[1]];
                let len = d[0].hypot(d[1]).max(1e-12);
                let cut = matches!(v.kind, ViewKind::Section { .. })
                    .then(|| crate::kernel::Point3::from(fp.right * a[0] + fp.up * a[1]));
                LinesJob::Model {
                    model,
                    frame,
                    aligned: Some(Box::new(hlr::Aligned {
                        parent: fp,
                        line: [d[0] / len, d[1] / len],
                        cut,
                        poly: if poly.len() > 2 { poly } else { Vec::new() },
                        unfold,
                        depth,
                        outs: Vec::new(),
                        uncut: Vec::new(),
                    })),
                    flat,
                    reps,
                }
            }
            _ => LinesJob::Model {
                model,
                frame: self.frame_of(sheet, id)?,
                aligned: None,
                flat,
                reps,
            },
        })
    }

    /// Overlay View over assembly view `parent`: its assembly in positional
    /// representation `position` (and design view `design`), on the
    /// parent's place, without a label.
    pub fn add_overlay_view(
        &mut self,
        parent: u32,
        position: u32,
        design: Option<u32>,
    ) -> Option<u32> {
        let at = self.sheet()?.view(parent)?.position;
        let id = self.add_child(
            parent,
            ViewKind::Overlay {
                parent,
                position,
                design,
            },
            at,
            None,
        )?;
        if let Some(v) = self.sheet_mut()?.view_mut(id) {
            v.label_visible = false;
        }
        Some(id)
    }

    /// The next free letter for a section / detail / auxiliary view
    /// (I, O, Q, S, X, Z are skipped, as Inventor's standard does).
    pub fn next_letter(&self) -> String {
        let used: Vec<&str> = self
            .sheets
            .iter()
            .flat_map(|s| &s.views)
            .map(|v| v.identifier.as_str())
            .collect();
        let letters: Vec<String> = ('A'..='Z')
            .filter(|c| !"IOQSXZ".contains(*c))
            .map(String::from)
            .collect();
        for round in 0.. {
            for l in &letters {
                let name = if round == 0 {
                    l.clone()
                } else {
                    format!("{l}{round}")
                };
                if !used.contains(&name.as_str()) {
                    return name;
                }
            }
        }
        String::new()
    }

    /// A child view of `parent` (section, auxiliary, detail) at `at`.
    fn add_child(
        &mut self,
        parent: u32,
        kind: ViewKind,
        at: [f64; 2],
        scale: Option<f64>,
    ) -> Option<u32> {
        // A draft view has no model to project or cut (spec 4.12).
        let p = self.sheet()?.view(parent)?.clone();
        if p.kind == ViewKind::Draft {
            return None;
        }
        let (pscale, pstyle) = {
            let s = self.sheet()?;
            self.effective(s, parent)?
        };
        let identifier = self.next_letter();
        let id = self.take_id();
        let v = DrawingView {
            id,
            identifier,
            kind,
            position: at,
            scale: scale.unwrap_or(pscale),
            scale_from_base: scale.is_none(),
            style: pstyle,
            style_from_base: true,
            label_visible: true,
            raster: p.raster,
            display: p.display,
            recovery: RecoveryOptions::default(),
            sheet_metal: SheetView::Folded,
            breaks: Vec::new(),
            break_outs: Vec::new(),
            reps: ViewReps::default(),
            sketches: Vec::new(),
            participation: Vec::new(),
        };
        self.sheet_mut()?.views.push(v);
        // Positions are kept to 0.1 mm (readable in Properties).
        let at = self
            .aligned_position(id, at)
            .map(|c| (c * 10.0).round() / 10.0);
        if let Some(v) = self.sheet_mut()?.view_mut(id) {
            v.position = at;
        }
        Some(id)
    }

    /// Section View of `parent` along `a`–`b` (its view plane), placed at
    /// `at` (sheet mm); the side follows `at`.
    pub fn add_section_view(
        &mut self,
        parent: u32,
        a: [f64; 2],
        b: [f64; 2],
        at: [f64; 2],
    ) -> Option<u32> {
        let side = self.side_of(parent, a, b, at)?;
        self.add_child(
            parent,
            ViewKind::Section {
                parent,
                a,
                b,
                side,
                mid: Vec::new(),
                aligned: false,
                anchors: Vec::new(),
                depth: None,
                sketch: None,
            },
            at,
            None,
        )
    }

    /// Auxiliary View of `parent` square to edge `a`–`b`, placed at `at`.
    pub fn add_auxiliary_view(
        &mut self,
        parent: u32,
        a: [f64; 2],
        b: [f64; 2],
        at: [f64; 2],
    ) -> Option<u32> {
        let side = self.side_of(parent, a, b, at)?;
        self.add_child(parent, ViewKind::Auxiliary { parent, a, b, side }, at, None)
    }

    /// Detail View of `parent` inside the circle `center`, `radius` (view
    /// plane), at `scale`, placed at `at`.
    pub fn add_detail_view(
        &mut self,
        parent: u32,
        center: [f64; 2],
        radius: f64,
        at: [f64; 2],
        scale: f64,
    ) -> Option<u32> {
        if radius <= 1e-9 {
            return None;
        }
        self.add_child(
            parent,
            ViewKind::Detail {
                parent,
                center,
                radius,
                rect: None,
                jagged: false,
                full_boundary: true,
                connection: false,
            },
            at,
            Some(scale),
        )
    }

    /// Detail View of `parent` with the command's options `look`: a circle
    /// of `radius`, or the rectangle of `look.rect`, about `center`.
    pub fn add_detail_view_with(
        &mut self,
        parent: u32,
        center: [f64; 2],
        radius: f64,
        look: DetailLook,
        at: [f64; 2],
        scale: f64,
    ) -> Option<u32> {
        let radius = match look.rect {
            Some([w, h]) if w > 1e-9 && h > 1e-9 => w.max(h),
            Some(_) => return None,
            None => radius,
        };
        if radius <= 1e-9 {
            return None;
        }
        self.add_child(
            parent,
            ViewKind::Detail {
                parent,
                center,
                radius,
                rect: look.rect,
                jagged: look.jagged,
                full_boundary: look.full_boundary && !look.jagged,
                connection: look.connection && look.full_boundary && !look.jagged,
            },
            at,
            Some(scale),
        )
    }

    /// Adds break `b` to view `id` (active sheet); its index in the
    /// view's breaks.
    pub fn add_break(&mut self, id: u32, b: brk::ViewBreak) -> Result<usize, brk::BreakError> {
        let v = self
            .sheet_mut()
            .and_then(|s| s.view_mut(id))
            .ok_or(brk::BreakError::Empty)?;
        brk::check(&b, &v.breaks, None)?;
        v.breaks.push(b);
        Ok(v.breaks.len() - 1)
    }

    /// Replaces break `k` of view `id` (Edit Break, a drag).
    pub fn set_break(
        &mut self,
        id: u32,
        k: usize,
        b: brk::ViewBreak,
    ) -> Result<(), brk::BreakError> {
        let v = self
            .sheet_mut()
            .and_then(|s| s.view_mut(id))
            .filter(|v| k < v.breaks.len())
            .ok_or(brk::BreakError::Empty)?;
        brk::check(&b, &v.breaks, Some(k))?;
        v.breaks[k] = b;
        Ok(())
    }

    /// Adds break out `b` to view `id` (active sheet); its index. A profile
    /// without a closed loop of three points is refused.
    pub fn add_break_out(&mut self, id: u32, b: BreakOut) -> Option<usize> {
        if !b.profile.iter().any(|l| l.len() >= 3) {
            return None;
        }
        let v = self.sheet_mut()?.view_mut(id)?;
        v.break_outs.push(b);
        Some(v.break_outs.len() - 1)
    }

    /// Replaces break out `k` of view `id` (Edit Break Out).
    pub fn set_break_out(&mut self, id: u32, k: usize, b: BreakOut) -> bool {
        match self.sheet_mut().and_then(|s| s.view_mut(id)) {
            Some(v) if k < v.break_outs.len() && b.profile.iter().any(|l| l.len() >= 3) => {
                v.break_outs[k] = b;
                true
            }
            _ => false,
        }
    }

    /// Deletes break out `k` of view `id`.
    pub fn remove_break_out(&mut self, id: u32, k: usize) -> bool {
        match self.sheet_mut().and_then(|s| s.view_mut(id)) {
            Some(v) if k < v.break_outs.len() => {
                v.break_outs.remove(k);
                true
            }
            _ => false,
        }
    }

    /// Deletes break `k` of view `id`: the view is whole there again.
    pub fn remove_break(&mut self, id: u32, k: usize) -> bool {
        match self.sheet_mut().and_then(|s| s.view_mut(id)) {
            Some(v) if k < v.breaks.len() => {
                v.breaks.remove(k);
                true
            }
            _ => false,
        }
    }

    /// Suppresses (or shows again) break `k` of view `id` when `out` is
    /// false, else break out `k`. False when there is no such operation or
    /// it already is so.
    pub fn suppress_break(&mut self, id: u32, out: bool, k: usize, on: bool) -> bool {
        let Some(v) = self.sheet_mut().and_then(|s| s.view_mut(id)) else {
            return false;
        };
        let flag = if out {
            v.break_outs.get_mut(k).map(|b| &mut b.suppressed)
        } else {
            v.breaks.get_mut(k).map(|b| &mut b.suppressed)
        };
        match flag {
            Some(f) if *f != on => {
                *f = on;
                true
            }
            _ => false,
        }
    }

    /// Moves detail view `id`'s fence (active sheet): centre and size in the
    /// parent's view plane (`rect`: a rectangle's half sizes, else the
    /// circle's `radius`). False when `id` is no detail view or the size is
    /// zero.
    pub fn set_detail_fence(
        &mut self,
        id: u32,
        center: [f64; 2],
        radius: f64,
        rect: Option<[f64; 2]>,
    ) -> bool {
        let Some(v) = self.sheet_mut().and_then(|s| s.view_mut(id)) else {
            return false;
        };
        let ViewKind::Detail {
            center: c,
            radius: r,
            rect: rr,
            ..
        } = &mut v.kind
        else {
            return false;
        };
        let size = rect.map_or(radius, |[w, h]| w.min(h));
        if size <= 1e-9 {
            return false;
        }
        *c = center;
        *rr = rect;
        *r = rect.map_or(radius, |[w, h]| w.max(h));
        true
    }

    /// Which side of line `a`–`b` (parent's view plane) the sheet point `at`
    /// lies on, seen from the parent's position.
    /// Moves section view `id`'s line (active sheet) to `pts` (its parent's
    /// view plane); each point snapped to an edge of `parent_lines` is tied
    /// to it. False when `id` is no section view or `pts` has fewer than two
    /// points.
    pub fn set_section_line(
        &mut self,
        id: u32,
        pts: &[[f64; 2]],
        parent_lines: Option<&hlr::ViewLines>,
    ) -> bool {
        if pts.len() < 2 {
            return false;
        }
        let tied: Vec<Option<LineAnchor>> = pts
            .iter()
            .map(|q| parent_lines.and_then(|l| LineAnchor::find(l, *q)))
            .collect();
        let Some(v) = self.sheet_mut().and_then(|s| s.view_mut(id)) else {
            return false;
        };
        let ViewKind::Section {
            a,
            b,
            mid,
            anchors,
            sketch,
            ..
        } = &mut v.kind
        else {
            return false;
        };
        *a = pts[0];
        *b = pts[pts.len() - 1];
        *mid = pts[1..pts.len() - 1].to_vec();
        if let Some(sk) = sketch {
            sk.follow(pts);
        }
        *anchors = if tied.iter().any(Option::is_some) {
            tied
        } else {
            Vec::new()
        };
        true
    }

    /// Section view `id`'s line drawn by `sketch` (its lines end to end);
    /// points on the parent's geometry are tied to it (as
    /// [`Self::set_section_line`]). The drawing is unchanged on an error.
    pub fn set_section_sketch(
        &mut self,
        id: u32,
        sketch: view_sketch::ViewSketch,
        parent_lines: Option<&hlr::ViewLines>,
    ) -> Result<(), view_sketch::LineError> {
        let pts = sketch.line()?;
        if pts.len() < 2 {
            return Err(view_sketch::LineError::Empty);
        }
        if let Some(ViewKind::Section { sketch: s, .. }) = self
            .sheet_mut()
            .and_then(|sh| sh.view_mut(id))
            .map(|v| &mut v.kind)
        {
            *s = Some(Box::new(sketch));
        } else {
            return Err(view_sketch::LineError::Empty);
        }
        self.set_section_line(id, &pts, parent_lines);
        Ok(())
    }

    /// Section lines on sheet `sheet` follow the edges their points are tied
    /// to (`lines`: the views' current lines). Returns whether a line moved.
    pub fn follow_section_lines(
        &mut self,
        sheet: usize,
        lines: &dyn Fn(u32) -> Option<std::sync::Arc<hlr::ViewLines>>,
    ) -> bool {
        let Some(s) = self.sheets.get_mut(sheet) else {
            return false;
        };
        let mut moved = false;
        for v in &mut s.views {
            let ViewKind::Section {
                parent,
                a,
                b,
                mid,
                anchors,
                sketch,
                ..
            } = &mut v.kind
            else {
                continue;
            };
            if anchors.is_empty() {
                continue;
            }
            let mut this = false;
            let Some(pl) = lines(*parent) else {
                continue;
            };
            let n = mid.len() + 2;
            for (k, anchor) in anchors.iter().enumerate().take(n) {
                let Some(q) = anchor.as_ref().and_then(|x| x.resolve(&pl)) else {
                    continue;
                };
                let p = if k == 0 {
                    &mut *a
                } else if k == n - 1 {
                    &mut *b
                } else {
                    &mut mid[k - 1]
                };
                if (p[0] - q[0]).hypot(p[1] - q[1]) > 1e-6 {
                    *p = q;
                    this = true;
                }
            }
            if this {
                moved = true;
                if let Some(sk) = sketch {
                    let mut pts = vec![*a];
                    pts.extend(mid.iter().copied());
                    pts.push(*b);
                    sk.follow(&pts);
                }
            }
        }
        moved
    }

    /// Adds a section view of `parent` whose line runs through `pts` (its
    /// parent's view plane, two or more points), placed near `at`.
    pub fn add_section_view_line(
        &mut self,
        parent: u32,
        pts: &[[f64; 2]],
        at: [f64; 2],
    ) -> Option<u32> {
        let (first, last) = (*pts.first()?, *pts.last()?);
        if pts.len() < 2 {
            return None;
        }
        let side = self.side_of(parent, first, pts[1], at)?;
        self.add_child(
            parent,
            ViewKind::Section {
                parent,
                a: first,
                b: last,
                side,
                mid: pts[1..pts.len() - 1].to_vec(),
                aligned: false,
                anchors: Vec::new(),
                depth: None,
                sketch: None,
            },
            at,
            None,
        )
    }

    fn side_of(&self, parent: u32, a: [f64; 2], b: [f64; 2], at: [f64; 2]) -> Option<i8> {
        let p = self.sheet()?.view(parent)?;
        let d = [b[0] - a[0], b[1] - a[1]];
        if d[0].hypot(d[1]) < 1e-9 {
            return None;
        }
        let n = [-d[1], d[0]];
        let off = [at[0] - p.position[0], at[1] - p.position[1]];
        Some(if off[0] * n[0] + off[1] * n[1] >= 0.0 {
            1
        } else {
            -1
        })
    }

    /// Where view `id` may be when it wants `at`: aligned views slide on
    /// their axis from the parent.
    pub fn aligned_position(&self, id: u32, at: [f64; 2]) -> [f64; 2] {
        if let Some(p) = self.sheet().and_then(|sh| match sh.view(id)?.kind {
            ViewKind::Overlay { parent, .. } => sh.view(parent),
            _ => None,
        }) {
            return p.position;
        }
        let Some(sheet) = self.sheet() else {
            return at;
        };
        let Some(v) = sheet.view(id) else {
            return at;
        };
        if !v.display.align_to_base {
            return at;
        }
        let Some(p) = v.parent().and_then(|pid| sheet.view(pid)) else {
            return at;
        };
        let mut to = at;
        match v.kind {
            ViewKind::Projected { dir, .. } => align(&mut to, p.position, dir),
            ViewKind::Section { a, b, .. } | ViewKind::Auxiliary { a, b, .. } => {
                let b = first_segment_end(&v.kind).unwrap_or(b);
                let d = [b[0] - a[0], b[1] - a[1]];
                let len = d[0].hypot(d[1]);
                if len > 1e-9 {
                    // Slide square to the line, from the parent's position.
                    let n = [-d[1] / len, d[0] / len];
                    let off = [at[0] - p.position[0], at[1] - p.position[1]];
                    let t = off[0] * n[0] + off[1] * n[1];
                    to = [p.position[0] + n[0] * t, p.position[1] + n[1] * t];
                }
            }
            _ => {}
        }
        to
    }

    /// The projection frame of view `id` (through its parents).
    pub fn frame_of(&self, sheet: &Sheet, id: u32) -> Option<ViewFrame> {
        let v = sheet.view(id)?;
        if v.parent() == Some(id) {
            return None;
        }
        Some(match &v.kind {
            ViewKind::Base { orientation, .. } => orientation.frame(),
            ViewKind::Projected { parent, dir } => self
                .frame_of(sheet, *parent)?
                .projected(*dir, self.standard.projection),
            ViewKind::Section {
                parent,
                a,
                b,
                side,
                mid,
                ..
            } => {
                let fp = self.frame_of(sheet, *parent)?;
                self.line_frame(&fp, *a, mid.first().copied().unwrap_or(*b), *side)?
                    .0
            }
            ViewKind::Auxiliary { parent, a, b, side } => {
                let fp = self.frame_of(sheet, *parent)?;
                self.line_frame(&fp, *a, *b, *side)?.0
            }
            ViewKind::Detail { parent, .. } | ViewKind::Overlay { parent, .. } => {
                self.frame_of(sheet, *parent)?
            }
            ViewKind::Draft => return None,
        })
    }

    /// The scale and style a view uses (inherited when `*_from_base`).
    pub fn effective(&self, sheet: &Sheet, id: u32) -> Option<(f64, ViewStyle)> {
        let v = sheet.view(id)?;
        let parent = v
            .parent()
            .filter(|&p| p != id)
            .and_then(|p| self.effective(sheet, p));
        let scale = match parent {
            Some((s, _)) if v.scale_from_base => s,
            _ => v.scale,
        };
        let style = match parent {
            Some((_, st)) if v.style_from_base => st,
            _ => v.style,
        };
        // An overlay draws its lines dashed (its hidden lines are left out).
        if matches!(v.kind, ViewKind::Overlay { .. }) {
            return Some((parent.map_or(v.scale, |p| p.0), ViewStyle::HiddenShown));
        }
        Some((scale, style))
    }

    /// Moves view `id` of the active sheet to `at`; an aligned projected
    /// view slides only along its parent's axis, and an aligned child
    /// follows its parent. Returns whether something moved.
    pub fn move_view(&mut self, id: u32, at: [f64; 2]) -> bool {
        let to = self.aligned_position(id, at);
        let Some(sheet) = self.sheet_mut() else {
            return false;
        };
        let Some(v) = sheet.view(id).cloned() else {
            return false;
        };
        let delta = [to[0] - v.position[0], to[1] - v.position[1]];
        if delta[0].hypot(delta[1]) < 1e-9 {
            return false;
        }
        if let Some(m) = sheet.view_mut(id) {
            m.position = to;
        }
        // Aligned children keep their row / column (projected views) or
        // follow along their line (section, auxiliary views).
        let children: Vec<(u32, ViewKind)> = sheet
            .views
            .iter()
            .filter(|c| c.parent() == Some(id) && c.display.align_to_base)
            .map(|c| (c.id, c.kind.clone()))
            .collect();
        for (cid, kind) in children {
            if let Some(c) = sheet.view_mut(cid) {
                match kind {
                    ViewKind::Projected { dir, .. } => match dir {
                        ProjectDir::Left | ProjectDir::Right => c.position[1] = to[1],
                        ProjectDir::Up | ProjectDir::Down => c.position[0] = to[0],
                        ProjectDir::Iso(..) => {}
                    },
                    ViewKind::Overlay { .. } => c.position = to,
                    ViewKind::Section { a, b, .. } | ViewKind::Auxiliary { a, b, .. } => {
                        let b = first_segment_end(&c.kind).unwrap_or(b);
                        let d = [b[0] - a[0], b[1] - a[1]];
                        let len = d[0].hypot(d[1]);
                        if len > 1e-9 {
                            let l = [d[0] / len, d[1] / len];
                            let t = delta[0] * l[0] + delta[1] * l[1];
                            c.position[0] += l[0] * t;
                            c.position[1] += l[1] * t;
                        }
                    }
                    _ => {}
                }
            }
        }
        true
    }

    /// Moves view `id` of the active sheet to `at` alone (Inventor 2027.2: Alt
    /// while dragging): its aligned children stay where they are and its own
    /// alignment to its parent is not applied; a plain move aligns it again.
    pub fn move_view_alone(&mut self, id: u32, at: [f64; 2]) -> bool {
        let Some(v) = self.sheet_mut().and_then(|s| s.view_mut(id)) else {
            return false;
        };
        if (v.position[0] - at[0]).hypot(v.position[1] - at[1]) < 1e-9 {
            return false;
        }
        v.position = at;
        true
    }

    /// Deletes view `id` of the active sheet and every view projected from
    /// it (Inventor asks; dependents go with it). Returns the ids removed.
    pub fn delete_view(&mut self, id: u32) -> Vec<u32> {
        let Some(sheet) = self.sheet_mut().filter(|s| s.view(id).is_some()) else {
            return Vec::new();
        };
        let mut gone = vec![id];
        let mut k = 0;
        while k < gone.len() {
            let p = gone[k];
            for v in &sheet.views {
                if v.parent() == Some(p) && !gone.contains(&v.id) {
                    gone.push(v.id);
                }
            }
            k += 1;
        }
        sheet.views.retain(|v| !gone.contains(&v.id));
        // Their annotations go with them (as in Inventor).
        sheet
            .annotations
            .retain(|a| a.view().is_none_or(|v| !gone.contains(&v)));
        gone
    }

    /// Every model the drawing shows.
    pub fn references(&self) -> Vec<DocRef> {
        let mut out = Vec::new();
        for s in &self.sheets {
            for v in &s.views {
                if let ViewKind::Base { model, .. } = v.kind
                    && !out.contains(&model)
                {
                    out.push(model);
                }
            }
        }
        out
    }

    /// Rewrites every model reference through `f`.
    pub fn remap_references(&mut self, f: &mut impl FnMut(DocRef) -> DocRef) {
        for s in &mut self.sheets {
            for v in &mut s.views {
                if let ViewKind::Base { model, .. } = &mut v.kind {
                    *model = f(*model);
                }
            }
        }
    }

    /// Keeps indexes valid after loading.
    pub fn fix(&mut self) {
        if self.sheets.is_empty() {
            self.sheets
                .push(Sheet::new("Sheet:1", SheetSize::A3, Orientation::Landscape));
        }
        self.active_sheet = self.active_sheet.min(self.sheets.len() - 1);
        let max = self
            .sheets
            .iter()
            .flat_map(|s| &s.views)
            .map(|v| v.id)
            .max()
            .unwrap_or(0);
        self.next_view_id = self.next_view_id.max(max + 1);
        let max = self
            .sheets
            .iter()
            .flat_map(|s| &s.annotations)
            .map(|a| a.id)
            .max()
            .unwrap_or(0);
        self.next_annotation_id = self.next_annotation_id.max(max + 1);
        let max = self
            .sheets
            .iter()
            .flat_map(|s| {
                s.sketches
                    .iter()
                    .chain(s.views.iter().flat_map(|v| &v.sketches))
            })
            .map(|k| k.id)
            .max()
            .unwrap_or(0);
        self.next_sketch_id = self.next_sketch_id.max(max + 1);
        self.styles.complete(self.standard.kind);
    }

    // ---- drawing sketches (spec 4.12) ---------------------------------------

    /// The sketches of the active sheet's view `view` (`None`: the sheet's
    /// own).
    pub fn sketches(&self, view: Option<u32>) -> Option<&Vec<view_sketch::DrawingSketch>> {
        let sheet = self.sheet()?;
        match view {
            None => Some(&sheet.sketches),
            Some(id) => Some(&sheet.view(id)?.sketches),
        }
    }

    fn sketches_mut(&mut self, view: Option<u32>) -> Option<&mut Vec<view_sketch::DrawingSketch>> {
        let sheet = self.sheet_mut()?;
        match view {
            None => Some(&mut sheet.sketches),
            Some(id) => Some(&mut sheet.view_mut(id)?.sketches),
        }
    }

    /// The sketch `id` of the active sheet: its owner (`None`: the sheet)
    /// and the sketch.
    pub fn find_sketch(&self, id: u32) -> Option<(Option<u32>, &view_sketch::DrawingSketch)> {
        let sheet = self.sheet()?;
        if let Some(k) = sheet.sketches.iter().find(|k| k.id == id) {
            return Some((None, k));
        }
        sheet
            .views
            .iter()
            .find_map(|v| Some((Some(v.id), v.sketches.iter().find(|k| k.id == id)?)))
    }

    /// Adds `sketch` to the active sheet (`view` `None`) or to one of its
    /// views; it is named `Sketch<n>` (the first free number of its owner).
    /// Returns its id.
    pub fn add_sketch(
        &mut self,
        view: Option<u32>,
        sketch: view_sketch::ViewSketch,
    ) -> Option<u32> {
        let id = self.next_sketch_id.max(1);
        let list = self.sketches_mut(view)?;
        let n = (1..)
            .find(|k| !list.iter().any(|s| s.name == format!("Sketch{k}")))
            .unwrap_or(1);
        list.push(view_sketch::DrawingSketch {
            id,
            name: format!("Sketch{n}"),
            visible: true,
            sketch,
            texts: Vec::new(),
        });
        self.next_sketch_id = id + 1;
        Some(id)
    }

    /// Replaces the geometry of sketch `id`; false when there is none.
    pub fn set_sketch(&mut self, id: u32, sketch: view_sketch::ViewSketch) -> bool {
        self.sketch_mut(id).map(|k| k.sketch = sketch).is_some()
    }

    /// Replaces the texts of sketch `id`; false when there is none.
    pub fn set_sketch_texts(&mut self, id: u32, texts: Vec<view_sketch::DrawingText>) -> bool {
        self.sketch_mut(id).map(|k| k.texts = texts).is_some()
    }

    /// Shows or hides sketch `id`; false when there is none.
    pub fn set_sketch_visible(&mut self, id: u32, on: bool) -> bool {
        self.sketch_mut(id).map(|k| k.visible = on).is_some()
    }

    /// Removes sketch `id`; false when there is none.
    pub fn remove_sketch(&mut self, id: u32) -> bool {
        let Some((view, _)) = self.find_sketch(id) else {
            return false;
        };
        self.sketches_mut(view)
            .map(|l| l.retain(|k| k.id != id))
            .is_some()
    }

    fn sketch_mut(&mut self, id: u32) -> Option<&mut view_sketch::DrawingSketch> {
        let (view, _) = self.find_sketch(id)?;
        self.sketches_mut(view)?.iter_mut().find(|k| k.id == id)
    }

    /// Places an empty Draft View at `at` (spec 4.12); returns its id.
    pub fn add_draft_view(
        &mut self,
        at: [f64; 2],
        scale: f64,
        identifier: Option<String>,
        label_visible: bool,
    ) -> Option<u32> {
        let identifier = identifier
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.next_identifier());
        let id = self.take_id();
        self.sheet_mut()?.views.push(DrawingView {
            id,
            identifier,
            kind: ViewKind::Draft,
            position: at,
            scale: if scale > 0.0 { scale } else { 1.0 },
            scale_from_base: false,
            style: ViewStyle::HiddenRemoved,
            style_from_base: false,
            label_visible,
            raster: false,
            display: DisplayOptions::default(),
            recovery: RecoveryOptions::default(),
            sheet_metal: SheetView::Folded,
            breaks: Vec::new(),
            break_outs: Vec::new(),
            reps: ViewReps::default(),
            sketches: Vec::new(),
            participation: Vec::new(),
        });
        Some(id)
    }

    /// The "lines" of a Draft View: none, an extent round its visible
    /// sketches (a small box when they draw nothing) and the view's origin
    /// as its anchor, so sketching does not move what is drawn.
    pub fn draft_lines(&self, sheet: &Sheet, id: u32) -> Option<hlr::ViewLines> {
        let v = sheet.view(id).filter(|v| v.kind == ViewKind::Draft)?;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for (a, b) in v
            .sketches
            .iter()
            .filter(|k| k.visible)
            .filter_map(|k| k.extent())
        {
            for k in 0..2 {
                lo[k] = lo[k].min(a[k]);
                hi[k] = hi[k].max(b[k]);
            }
        }
        if lo[0] > hi[0] {
            // Nothing drawn yet: 40 x 30 mm on paper round the origin.
            let s = v.scale.max(1e-9);
            lo = [-20.0 / s, -15.0 / s];
            hi = [20.0 / s, 15.0 / s];
        }
        Some(hlr::ViewLines {
            anchor: Some([0.0, 0.0]),
            min: lo,
            max: hi,
            ..hlr::ViewLines::default()
        })
    }

    /// Adds an annotation to the active sheet; returns its id.
    pub fn add_annotation(&mut self, kind: AnnotationKind) -> Option<u32> {
        let id = self.next_annotation_id.max(1);
        let sheet = self.sheets.get_mut(self.active_sheet)?;
        sheet.annotations.push(Annotation {
            id,
            kind,
            layer: None,
        });
        self.next_annotation_id = id + 1;
        Some(id)
    }

    /// Removes annotation `id` of the active sheet; returns whether it did.
    pub fn delete_annotation(&mut self, id: u32) -> bool {
        let Some(sheet) = self.sheet_mut() else {
            return false;
        };
        let n = sheet.annotations.len();
        sheet.annotations.retain(|a| a.id != id);
        sheet.annotations.len() != n
    }
}

/// Keeps an orthographic projected view in its parent's row or column.
fn align(pos: &mut [f64; 2], parent: [f64; 2], dir: ProjectDir) {
    match dir {
        ProjectDir::Left | ProjectDir::Right => pos[1] = parent[1],
        ProjectDir::Up | ProjectDir::Down => pos[0] = parent[0],
        ProjectDir::Iso(..) => {}
    }
}

#[cfg(test)]
mod tests;
