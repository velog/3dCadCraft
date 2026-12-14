//! Command icons, drawn as vectors (our own design; nothing copied).
//!
//! Every icon is described on a 16 × 16 design grid (y down) with a few
//! primitives and two colours: `ink` (neutral outline) and `accent` (the
//! geometry the command creates or acts on); `hot` marks points and `warn`
//! removed parts. Vectors scale cleanly to any size and follow the theme,
//! and disabled commands get dimmed colours.

use eframe::egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, pos2};

/// Icon colours.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub ink: Color32,
    pub accent: Color32,
    pub hot: Color32,
    pub warn: Color32,
    pub ok: Color32,
}

impl Palette {
    fn of(c: super::theme::IconColors) -> Palette {
        Palette {
            ink: c.ink,
            accent: c.accent,
            hot: c.hot,
            warn: c.warn,
            ok: c.ok,
        }
    }

    /// Colours for an enabled command in the current UI Theme.
    pub fn enabled() -> Palette {
        Self::of(super::theme::tokens().icon)
    }

    /// Colours for a disabled (or planned) command in the current UI Theme.
    pub fn disabled() -> Palette {
        Self::of(super::theme::tokens().icon_disabled)
    }
}

/// All command icons.
#[allow(missing_docs)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    // menus of an open command
    /// The next input.
    StepNext,
    /// The previous input.
    StepBack,
    /// Back up from Edit in place to the assembly.
    ReturnUp,
    /// Back from Edit in place to the top assembly.
    ReturnTop,
    /// OK.
    MenuOk,
    /// Apply.
    MenuApply,
    /// Cancel.
    MenuCancel,
    /// Flip Direction.
    MenuFlip,
    /// Repeat the last command.
    MenuRepeat,
    // selection tools
    /// Select Other.
    SelOther,
    /// Select Loop.
    SelLoop,
    /// Select Tangencies.
    SelTangent,
    /// Select Invert.
    SelInvert,
    /// Select All.
    SelAll,
    /// Previous Selection.
    SelPrevious,
    /// Clear Selection.
    SelClear,
    // sketch: create
    Select,
    Line,
    CircleCenter,
    CircleTangent,
    ArcThree,
    ArcTangent,
    ArcCenter,
    Rect2,
    Rect3,
    RectCenter,
    RectCenter3,
    SlotCenter,
    SlotOverall,
    SlotPoint,
    SlotArc,
    Spline,
    Ellipse,
    Point,
    Polygon,
    Fillet2d,
    Chamfer2d,
    Text,
    // sketch: modify
    Move,
    Copy,
    Rotate,
    Trim,
    Extend,
    Split,
    Offset,
    Scale,
    Stretch,
    // sketch: pattern
    PatternRect,
    PatternCirc,
    PatternPoints,
    SplineInterp,
    PatternPath,
    Mirror,
    // sketch: constrain
    Dimension,
    Coincident,
    Collinear,
    Concentric,
    Fix,
    Parallel,
    Perpendicular,
    Horizontal,
    Vertical,
    Tangent,
    Smooth,
    Symmetric,
    Equal,
    Relax,
    Dof,
    ShowConstraints,
    CoordSystem,
    // sketch: format / exit
    Construction,
    Centerline,
    Normal,
    Demo,
    Finish,
    // 3D model
    StartSketch,
    Extrude,
    /// Browser row of an Extrude that cuts.
    ExtrudeCut,
    /// Browser row of an Extrude that intersects.
    ExtrudeIntersect,
    /// Browser row of an Extrude making a new solid.
    ExtrudeNewSolid,
    /// Browser row of an Extrude with Output Surface.
    ExtrudeSurface,
    Revolve,
    /// Browser row of a Revolve that cuts.
    RevolveCut,
    /// Browser row of a Revolve that intersects.
    RevolveIntersect,
    /// Browser row of a Revolve making a new solid.
    RevolveNewSolid,
    /// Browser row of a Revolve with Output Surface.
    RevolveSurface,
    Sweep,
    Loft,
    Coil,
    Rib,
    Emboss,
    Hole,
    SlotFeature,
    FilletEdge,
    ChamferEdge,
    Shell,
    Draft,
    Thread,
    Combine,
    SplitBody,
    WorkPlane,
    WorkAxis,
    WorkPoint,
    Ucs,
    Box,
    /// Primitive cylinder.
    Cylinder,
    /// Primitive sphere.
    Sphere,
    /// Primitive torus.
    Torus,
    // inspect / tools / view
    Measure,
    Mass,
    Validate,
    Interference,
    Curvature,
    Options,
    Settings,
    Parameters,
    /// Rebuild All (two arrows round a part).
    Rebuild,
    /// Update All Sheets (spec 0.21 W4): two sheets, a turning arrow over them.
    UpdateSheets,
    Rules,
    Assistant,
    /// AI Connector: a plug joined to a chat bubble.
    AiConnector,
    Undo,
    Redo,
    Home,
    LookAt,
    ViewFront,
    ViewTop,
    ViewRight,
    VisualStyle,
    /// Material (a ball with a density band).
    Material,
    /// Appearance (a ball with colour patches).
    Appearance,
    /// Adjust appearance (a brush on a face).
    AdjustLook,
    /// Clear appearance overrides.
    ClearLook,
    /// Styles Editor (stacked sheets).
    Styles,
    /// Purge (a bin).
    Purge,
    Section,
    Ortho,
    // browser
    Part,
    Origin,
    Sketch,
    Project,
    /// Sketch › Project Geometry.
    ProjectGeometry,
    /// Sketch › Project Cut Edges.
    ProjectCutEdges,
    /// Sketch › Project Flat Pattern.
    ProjectFlatPattern,
    // assembly
    Assembly,
    Folder,
    /// A folder pinned to the file dialog's places: a push pin.
    Pin,
    /// View › Rotate at Angle: a circular arrow round a tick of an angle.
    RotateAngle,
    /// File › Save: a diskette.
    FileSave,
    /// File › Save Copy As Template: a sheet with a folded corner over a
    /// dashed copy (spec 0.6c).
    Template,
    /// File › Pack and Go: a closed box with an arrow leaving it.
    PackAndGo,
    SheetMetal,
    // sheet metal commands (one each)
    SmFace,
    SmFlange,
    SmFlatPattern,
    SmContour,
    SmHem,
    SmFold,
    SmBend,
    SmContourRoll,
    SmLoftedFlange,
    SmRip,
    SmCut,
    SmCornerSeam,
    SmCornerRound,
    SmCornerChamfer,
    SmPunch,
    SmUnfold,
    SmRefold,
    SmExportFlat,
    /// Export Face As: a face seen in 3D, out to a flat drawing.
    ExportFace,
    /// Export IGES: a trimmed curved patch going out of the file.
    ExportIges,
    /// Insert AutoCAD File: a drawing sheet coming into the sketch.
    InsertDxf,
    /// Sketch Doctor: an outline with a gap and a medical cross.
    SketchDoctor,
    /// Design Doctor: a part with a medical cross (spec 0.22).
    DesignDoctor,
    /// Export 3MF: a printed part on its build plate, out of the file.
    Export3mf,
    Drawing,
    // drawings
    BaseView,
    ProjectedView,
    AuxView,
    SectionView,
    DetailView,
    BreakView,
    BreakOut,
    SliceView,
    CropView,
    DraftView,
    NewSheet,
    CenterMark,
    CenterlineMark,
    Balloon,
    PartsList,
    HoleNote,
    ChamferNote,
    GeneralTable,
    RevisionTable,
    RevisionTag,
    RevisionCloud,
    SurfaceSymbol,
    Datum,
    ControlFrame,
    Place,
    FreeMove,
    FreeRotate,
    Ground,
    /// A flexible subassembly: a linkage that bends.
    Flexible,
    // property panel choices
    DirDefault,
    DirFlipped,
    DirSymmetric,
    DirAsymmetric,
    OpJoin,
    OpCut,
    OpIntersect,
    OpNewSolid,
    OutSolid,
    OutSurface,
    // windows
    /// User Interface (a window with side panels).
    UiPanels,
    /// Clean Screen (an empty frame with the model).
    CleanScreen,
    /// Full Screen (corner brackets).
    FullScreen,
    /// Reset UI Layout (a frame with a turning arrow).
    ResetLayout,
    // documents of a design file (spec 0.6b): a sheet with a sign
    /// New Part in this file.
    DocNewPart,
    /// New Assembly in this file.
    DocNewAssembly,
    /// New Drawing in this file.
    DocNewDrawing,
    /// New Presentation in this file.
    DocNewPresentation,
    /// Insert Document (a sheet coming in).
    DocInsert,
    /// Link File (a chain link).
    DocLink,
    /// Duplicate Document (two sheets).
    DocDuplicate,
    /// Rename Document (a text cursor).
    DocRename,
    /// Delete Document (a cross).
    DocDelete,
    /// The Documents window (a list of sheets).
    Documents,
    /// Save to Separate File (a sheet going out).
    DocExtract,
    /// Embed (a file into the sheet).
    DocEmbed,
    /// Embed All / Pack (sheets into a box).
    DocPack,
    /// Separate All / Unpack (sheets out of a box).
    DocUnpack,
    // visual styles and section views (`gui/view_style.rs`)
    /// Shaded (a shaded block, no edges).
    VsShaded,
    /// Shaded with Hidden Edges.
    VsHidden,
    /// Wireframe.
    VsWire,
    /// Wireframe with Hidden Edges.
    VsWireHidden,
    /// Wireframe with Visible Edges Only.
    VsWireVisible,
    /// Monochrome.
    VsMono,
    /// Quarter Section View.
    SectionQuarter,
    /// Three Quarter Section View.
    SectionThreeQuarter,
    /// End Section View.
    SectionEnd,
    // part commands with an interface only (`gui/part_planned.rs`, spec 2.0)
    /// Decal (a picture on a face).
    Decal,
    /// Mark (engraved text line).
    Mark,
    /// Derive (a part linked into this one).
    Derive,
    /// Import (a file arrow into a block).
    Import,
    /// Recognize Features: a block with a hole found (spec 7.7b).
    Recognize,
    /// Unwrap (a curved sheet flattened).
    Unwrap,
    /// Thicken/Offset (a face with an offset copy).
    Thicken,
    /// Delete Face (a block with a crossed face).
    DeleteFace,
    /// Direct Edit (a block with a move triad).
    Direct,
    /// Copy Object (a face and its copy).
    CopyObject,
    /// Move Bodies (a block with a move arrow).
    MoveBodies,
    /// Bend Part (a bent bar).
    BendPart,
    /// Sketch Driven Pattern (copies on sketch points).
    SketchPattern,
    /// Stitch (two surfaces sewn).
    Stitch,
    /// Sculpt (a surface cutting a block).
    Sculpt,
    /// Boundary Patch (a patch in a loop).
    Patch,
    /// Trim Surface (scissors on a surface).
    TrimSurface,
    /// Extend Surface (a surface with an arrow).
    ExtendSurface,
    /// Ruled Surface (a strip off an edge).
    RuledSurface,
    /// Replace Face (a new face over a block).
    ReplaceFace,
    /// Repair Bodies (a wrench on a block).
    RepairBodies,
    /// Find Errors (a magnifier over a block with an error mark, spec 7.7d).
    FindErrors,
    /// Fit Mesh Face (a plane fitted to a mesh).
    FitMeshFace,
    /// Grill (vent slots in a frame).
    Grill,
    /// Boss (a screw boss).
    Boss,
    /// Rest (a platform on a face).
    Rest,
    /// Snap Fit (a hook).
    SnapFit,
    /// Rule Fillet (a round with an R).
    RuleFillet,
    /// Lip (a stepped joint).
    Lip,
    /// Freeform Box.
    FfBox,
    /// Freeform Plane.
    FfPlane,
    /// Freeform Cylinder.
    FfCylinder,
    /// Freeform Sphere.
    FfSphere,
    /// Freeform Torus.
    FfTorus,
    /// Freeform Quadball.
    FfQuadball,
    /// Freeform Face.
    FfFace,
    /// Convert to Freeform.
    FfConvert,
    /// Zebra Analysis (stripes).
    Zebra,
    /// Draft Analysis (colour bands about a pull line).
    DraftAnalysis,
    /// Surface Analysis (a colour gradient on a face).
    SurfaceAnalysis,
    /// Section Analysis (a block cut by a plane).
    SectionAnalysis,
    /// Insert Feature Template.
    InsertFeatureTemplate,
    /// Extract Feature Template.
    ExtractFeatureTemplate,
    /// Create Part Family (a table).
    CreatePartFamily,
    /// Make Part (a body pulled out to a part).
    MakePart,
    /// Make Components (bodies into an assembly).
    MakeComponents,
    AuthorFrameProfile,
    /// Insert Object (a document).
    InsertObject,
    /// Customize (a ribbon with a pencil).
    Customize,
    /// Start 3D Sketch.
    Sketch3d,
    /// 3D Line (the 2D icon with a 3D triad).
    S3Line,
    /// 3D Spline (the 2D icon with a 3D triad).
    S3Spline,
    /// 3D Arc (the 2D icon with a 3D triad).
    S3Arc,
    /// Helical Curve (the 2D icon with a 3D triad).
    S3Helix,
    /// Bend (the 2D icon with a 3D triad).
    S3Bend,
    /// Auto-Bend (3D sketch): a bend with a small "A".
    S3AutoBend,
    /// 3D Point (the 2D icon with a 3D triad).
    S3Point,
    /// Equation Curve (the 2D icon with a 3D triad).
    S3Equation,
    /// Include Geometry (the 2D icon with a 3D triad).
    S3Include,
    /// Project to Surface (the 2D icon with a 3D triad).
    S3ProjectSurface,
    /// Intersection Curve (the 2D icon with a 3D triad).
    S3Intersection,
    /// Silhouette Curve (the 2D icon with a 3D triad).
    S3Silhouette,
    /// 3D Dimension (the 2D icon with a 3D triad).
    S3Dimension,
    /// 3D Angle dimension (the 2D icon with a 3D triad).
    S3Angle,
    /// 3D Coincident (the 2D icon with a 3D triad).
    S3Coincident,
    /// 3D Parallel (the 2D icon with a 3D triad).
    S3Parallel,
    /// 3D Perpendicular (the 2D icon with a 3D triad).
    S3Perpendicular,
    /// Parallel to Axis (the 2D icon with a 3D triad).
    S3AlongAxis,
    /// 3D Equal (the 2D icon with a 3D triad).
    S3Equal,
    /// 3D Fix (the 2D icon with a 3D triad).
    S3Fix,
    /// 3D Move (triad) (the 2D icon with a 3D triad).
    S3Move,
    /// 3D Mirror (the 2D icon with a 3D triad).
    S3Mirror,
    /// Finish 3D Sketch (the 2D icon with a 3D triad).
    S3Finish,
    /// Shadows (a block and its shadow).
    Shadows,
    /// Reflections (a block mirrored below).
    Reflections,
    /// Ground Plane (a plane under a block).
    GroundPlane,
    /// Ray Tracing (rays from a light).
    RayTracing,
    /// Center of Gravity (the symbol).
    CenterOfGravity,
    /// Analysis Visibility (an eye).
    AnalysisVisibility,
    /// Inventor Studio (a camera).
    Studio,
    /// Frame Analysis.
    FaBegin,
    /// Create Simulation.
    FaCreate,
    /// Simulate.
    FaSimulate,
    /// Beam Properties.
    FaBeam,
    /// Custom Node.
    FaNode,
    /// Fixed.
    FaFixed,
    /// Pinned.
    FaPinned,
    /// Floating Pinned.
    FaFloating,
    /// Custom Constraint.
    FaCustom,
    /// Force.
    FaForce,
    /// Continuous Load.
    FaContinuous,
    /// Moment.
    FaMoment,
    /// Axial Moment.
    FaAxial,
    /// Bending Moment.
    FaBending,
    /// Gravity.
    FaGravity,
    /// Release.
    FaRelease,
    /// Rigid Link.
    FaLink,
    /// Beam Detail.
    FaDetail,
    /// Animate.
    FaAnimate,
    /// Finish.
    FaFinish,
    /// Beam Materials (a beam with a material swatch).
    FaMaterial,
    /// Frame Analysis Settings (a beam with a gear).
    FaSettings,
    /// Diagram (a moment diagram over a beam).
    FaDiagram,
    /// Color Bar.
    FaColorBar,
    /// Out of date (a lightning bolt).
    FaStale,
    /// Report (a page with a diagram).
    FaReport,
    /// Stress Analysis (a beam with a load).
    StressAnalysis,
    /// Shape Generator (an optimised bracket).
    ShapeGenerator,
    /// 3D Print (a printer nozzle).
    Print3d,
    /// BIM Content (a building).
    BimContent,
    // assembly commands with an interface only (`gui/asm_planned.rs`, spec 3.0)
    /// Place from Library (a bolt from a library shelf).
    PlaceFromLibrary,
    ChangeSize,
    Connection,
    /// Place Imported CAD Files (a file arrow onto a component).
    PlaceImported,
    /// Create In-Place Component (a new block with a plus).
    AsmCreate,
    /// Pattern Component (a row of components).
    AsmPattern,
    /// Mirror Components (two blocks about a dashed plane).
    AsmMirror,
    /// Copy Components (a block and its copy, plus sign).
    AsmCopy,
    /// Replace Component (two blocks swapped by arrows).
    AsmReplace,
    /// Make Layout (a sketch sheet with blocks).
    MakeLayout,
    /// Assembly Features: a drilled hole through two plates.
    AsmFeatures,
    /// Simplify (an assembly into one box).
    Simplify,
    /// Simplify of a part (a holed, rounded block into a plain block).
    SimplifyPart,
    /// Create Derived Substitutes (an assembly to one part).
    Substitutes,
    /// Assemble (a face moving onto another).
    AsmAssemble,
    /// Recognize Relationships (two blocks, a found link between them).
    RecognizeRelations,
    /// Create Assembly Family (a table of assemblies).
    CreateAssemblyFamily,
    /// Bolted Connection (a bolt through two plates).
    Bolt,
    /// Clevis Pin (a pin with a head and a hole).
    ClevisPin,
    /// Secure Pin (a split pin).
    SecurePin,
    /// Radial Pin (a pin through a shaft).
    RadialPin,
    /// Butt Weld (two plates butted, the weld's bead between).
    ButtWeld,
    /// Fillet Weld (Plane) (a fillet in an inside corner).
    FilletWeld,
    /// Fillet Weld (Spatial) (a fillet with a load arrow out of the plane).
    FilletWeldSpatial,
    /// Plug and Groove Weld (a plate with a filled hole).
    PlugWeld,
    /// Spot Weld (lapped sheets with spots).
    SpotWeld,
    /// Cylindrical Press Fit (a shaft in a hub, the interference).
    PressFit,
    /// Cone Joint (a tapered shaft in a hub).
    ConeJoint,
    /// Power Screw (a threaded rod and a nut).
    PowerScrew,
    /// Limits and Fits (two tolerance zones on a zero line).
    LimitsFits,
    /// Tolerance Calculator (a chain of dimension arrows and its closing one).
    ToleranceCalc,
    /// Tolerance Analysis (stacked blocks and the gap they leave).
    ToleranceAnalysis,
    /// Separated Hub Calculator (a hub in two halves drawn by bolts).
    SeparatedHub,
    /// Slotted Hub Calculator (a ring with a slot and a bolt across it).
    SlottedHub,
    /// Drum Brake Calculator (a drum between two shoes).
    DrumBrake,
    /// Disc Brake Calculator (a disc and its caliper).
    DiscBrake,
    /// Cone Brake Calculator (a cone in its cup).
    ConeBrake,
    /// Band Brake Calculator (a band round a drum, its lever).
    BandBrake,
    /// Bearing Calculator (a bearing's section and a sum sign).
    BearingCalc,
    /// Engineer's Handbook (an open book).
    Handbook,
    /// Insert Frame (an L profile along a line).
    InsertFrame,
    FrameChange,
    EndCap,
    Miter,
    CornerJoint,
    TrimExtend,
    Notch,
    LengthenShorten,
    RemoveEndTreatments,
    FrameReuse,
    ChangeReuse,
    FrameInfo,
    FrameRefresh,
    EditFrame,
    /// Activate Contact Solver: two blocks stopped at each other.
    ContactSolver,
    /// Contact Sets: three blocks grouped.
    ContactSets,
    /// Motion links: two meshing wheels.
    MotionLink,
    /// Motion Study: a timeline with keys.
    MotionStudy,
    /// Exploded View: blocks pushed apart.
    ExplodedView,
    RepView,
    RepPosition,
    RepState,
    RepTable,
    RepVerify,
    RepLock,
    BeamColumn,
    /// Saved calculations (a report sheet with a sum sign).
    CalcReport,
    /// Shaft (stepped sections).
    Shaft,
    /// Spur Gears (two meshing gears).
    SpurGear,
    /// Worm Gear (a worm under a wheel).
    WormGear,
    /// Bevel Gears (two cones).
    BevelGear,
    /// Bearing (two rings and balls).
    Bearing,
    /// Parallel Key (a key in a shaft groove).
    KeyJoint,
    /// V-Belts (a belt over two pulleys).
    VBelt,
    /// Synchronous Belts (a toothed belt).
    SyncBelt,
    /// Roller Chains (chain links).
    Chain,
    /// Disc Cam (a disc with a follower).
    DiscCam,
    /// Linear Cam (a wavy track).
    LinearCam,
    /// Cylindrical Cam (a groove round a cylinder).
    CylCam,
    /// Involute Splines (a toothed shaft end).
    InvSpline,
    /// Parallel Splines (a shaft with square teeth).
    ParSpline,
    /// O-Ring (a ring in a groove).
    ORing,
    /// Compression Spring (a coil between plates).
    CompSpring,
    /// Extension Spring (a coil with hooks).
    ExtSpring,
    /// Torsion Spring (a coil with legs).
    TorsionSpring,
    /// Belleville Spring (stacked dished washers).
    Belleville,
    /// Show relationships (glyphs on components).
    ShowRelations,
    /// Show Sick relationships (a red glyph).
    ShowSick,
    /// Hide All relationships (a crossed glyph).
    HideRelations,
    /// Degrees of Freedom (arrows round a block).
    DofGlyph,
    /// Show Constraints: every constraint's glyph (two plates and a tag).
    AsmShowConstraints,
    /// Show Joints: every joint's glyph (a pin and a turn).
    ShowJoints,
    /// Tube & Pipe (a bent pipe).
    TubePipe,
    /// Cable & Harness (wires to a plug).
    CableHarness,
    /// Dynamic Simulation (a pendulum).
    DynamicSim,
    /// Presentation (an exploded block).
    Presentation,
}

/// Pen on the 16 × 16 design grid mapped into a screen rect.
struct Pen<'a> {
    p: &'a Painter,
    r: Rect,
    w: f32,
}

impl Pen<'_> {
    fn pt(&self, x: f32, y: f32) -> Pos2 {
        let s = self.r.width() / 16.0;
        pos2(self.r.left() + x * s, self.r.top() + y * s)
    }
    fn scale(&self) -> f32 {
        self.r.width() / 16.0
    }
    fn line(&self, pts: &[(f32, f32)], c: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::line(pts, Stroke::new(self.w, c)));
    }
    fn closed(&self, pts: &[(f32, f32)], c: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::closed_line(pts, Stroke::new(self.w, c)));
    }
    fn fill(&self, pts: &[(f32, f32)], c: Color32) {
        let pts: Vec<Pos2> = pts.iter().map(|&(x, y)| self.pt(x, y)).collect();
        self.p.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    }
    fn dashed(&self, a: (f32, f32), b: (f32, f32), c: Color32) {
        let pts = [self.pt(a.0, a.1), self.pt(b.0, b.1)];
        let s = self.scale();
        self.p.extend(Shape::dashed_line(
            &pts,
            Stroke::new(self.w * 0.8, c),
            1.6 * s,
            1.2 * s,
        ));
    }
    fn circle(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.p
            .circle_stroke(self.pt(x, y), r * self.scale(), Stroke::new(self.w, c));
    }
    fn disc(&self, x: f32, y: f32, r: f32, c: Color32) {
        self.p.circle_filled(self.pt(x, y), r * self.scale(), c);
    }
    /// Arc from `a0` to `a1` degrees (counter-clockwise on screen = y up).
    fn arc(&self, x: f32, y: f32, r: f32, a0: f32, a1: f32, c: Color32) {
        let n = (((a1 - a0).abs() / 10.0).ceil() as usize).max(2);
        let pts: Vec<(f32, f32)> = (0..=n)
            .map(|i| {
                let a = (a0 + (a1 - a0) * i as f32 / n as f32).to_radians();
                (x + r * a.cos(), y - r * a.sin())
            })
            .collect();
        self.line(&pts, c);
    }
    fn rect(&self, x0: f32, y0: f32, x1: f32, y1: f32, c: Color32) {
        self.closed(&[(x0, y0), (x1, y0), (x1, y1), (x0, y1)], c);
    }
    fn text(&self, x: f32, y: f32, t: &str, size: f32, c: Color32) {
        self.p.text(
            self.pt(x, y),
            eframe::egui::Align2::CENTER_CENTER,
            t,
            eframe::egui::FontId::proportional(size * self.scale()),
            c,
        );
    }
    /// Arrow head at `tip` pointing along `dir`.
    fn head(&self, tip: (f32, f32), dir: (f32, f32), c: Color32) {
        let l = (dir.0 * dir.0 + dir.1 * dir.1).sqrt().max(1e-3);
        let (dx, dy) = (dir.0 / l * 2.2, dir.1 / l * 2.2);
        let (nx, ny) = (-dy * 0.6, dx * 0.6);
        self.fill(
            &[
                tip,
                (tip.0 - dx + nx, tip.1 - dy + ny),
                (tip.0 - dx - nx, tip.1 - dy - ny),
            ],
            c,
        );
    }
    /// A small isometric block (for 3D features): top, front, side.
    /// `b` = `[x, y, width, height, depth]` of the front face and depth.
    fn block(&self, b: [f32; 5], c: Color32, fill: Color32) {
        let [x, y, w, h, d] = b;
        let (dx, dy) = (d * 0.8, -d * 0.5);
        let front = [(x, y), (x + w, y), (x + w, y + h), (x, y + h)];
        let top = [(x, y), (x + dx, y + dy), (x + w + dx, y + dy), (x + w, y)];
        let side = [
            (x + w, y),
            (x + w + dx, y + dy),
            (x + w + dx, y + h + dy),
            (x + w, y + h),
        ];
        for face in [front, top, side] {
            self.fill(&face, fill);
            self.closed(&face, c);
        }
    }
}

/// A menu entry with an icon before its text; `None` keeps the text in line
/// with the entries that have one.
pub fn menu_item(
    ui: &mut eframe::egui::Ui,
    icon: Option<Icon>,
    text: &str,
    on: bool,
) -> eframe::egui::Response {
    use eframe::egui;
    let (name, key) = split_key(text);
    let mut button = egui::Button::new(format!("       {name}"));
    if let Some(key) = key {
        button = button.shortcut_text(key);
    }
    let r = ui.add_enabled(on, button);
    if let Some(icon) = icon {
        let at = egui::Rect::from_center_size(
            egui::pos2(r.rect.left() + 11.0, r.rect.center().y),
            egui::vec2(15.0, 15.0),
        );
        let pal = if on {
            Palette::enabled()
        } else {
            Palette::disabled()
        };
        paint(ui.painter(), at, icon, &pal);
    }
    r
}

/// A menu text's name and its key, for `Home View (F6)`: the key goes to the
/// menu's right-aligned column. Other brackets stay part of the name.
pub fn split_key(text: &str) -> (&str, Option<&str>) {
    let is_key = |k: &str| {
        k.starts_with("Ctrl+")
            || k.starts_with("Alt+")
            || k.starts_with("Shift+")
            || k.starts_with("Esc")
            || (k.len() <= 3 && k.starts_with('F') && k[1..].parse::<u8>().is_ok())
    };
    if let Some(body) = text.strip_suffix(')')
        && let Some(open) = body.rfind(" (")
        && is_key(&body[open + 2..])
    {
        return (&body[..open], Some(&body[open + 2..]));
    }
    (text, None)
}

/// A sub-menu in line with [`menu_item`]s.
pub fn sub_menu<R>(
    ui: &mut eframe::egui::Ui,
    icon: Option<Icon>,
    text: &str,
    add: impl FnOnce(&mut eframe::egui::Ui) -> R,
) -> Option<R> {
    use eframe::egui;
    let r = ui.menu_button(format!("       {text}"), add);
    if let Some(icon) = icon {
        let at = egui::Rect::from_center_size(
            egui::pos2(r.response.rect.left() + 11.0, r.response.rect.center().y),
            egui::vec2(15.0, 15.0),
        );
        paint(ui.painter(), at, icon, &Palette::enabled());
    }
    r.inner
}

/// The icon of a library category (`Fasteners/Bolts/Hex Head`), by its last
/// level: each kind drawn side on, as it looks on a catalogue page.
pub fn paint_category(painter: &Painter, rect: Rect, category: &str) {
    let k = Palette::enabled();
    let (ink, acc) = (k.ink, k.accent);
    let p = Pen {
        p: painter,
        r: rect,
        w: (rect.width() / 16.0 * 1.1).max(1.0),
    };
    let threads = |x0: f32, x1: f32, y0: f32, y1: f32| {
        let mut y = y0;
        while y <= y1 {
            p.line(&[(x0, y + 0.5), (x1, y - 0.5)], acc);
            y += 1.8;
        }
    };
    let shank = |x0: f32, x1: f32, y0: f32, y1: f32| {
        p.line(&[(x0, y0), (x0, y1), (x1, y1), (x1, y0)], ink);
    };
    let hexagon = |x: f32, y: f32, r: f32, c: Color32| {
        let pts: Vec<(f32, f32)> = (0..6)
            .map(|i| {
                let a = (i as f32 * 60.0).to_radians();
                (x + r * a.cos(), y + r * a.sin())
            })
            .collect();
        p.closed(&pts, c);
    };
    let ring = |r0: f32, r1: f32| {
        p.circle(8.0, 8.0, r1, ink);
        p.circle(8.0, 8.0, r0, acc);
    };
    let section = |pts: &[(f32, f32)]| p.closed(pts, ink);
    let leaf = category.rsplit('/').next().unwrap_or(category);
    match leaf {
        "Cylinder" | "Pneumatics" if category.contains("Pneumatic") => {
            // Square body, the boss and the rod to the right.
            p.rect(1.5, 4.0, 10.0, 12.0, ink);
            p.rect(10.0, 6.5, 11.2, 9.5, ink);
            p.rect(11.2, 7.2, 15.0, 8.8, acc);
        }
        "Ball Nut" => {
            // Flange and body seen from the side, the screw through them.
            p.rect(3.0, 2.0, 6.0, 14.0, ink);
            p.rect(6.0, 4.5, 13.0, 11.5, ink);
            p.line(&[(1.0, 6.5), (15.0, 6.5)], acc);
            p.line(&[(1.0, 9.5), (15.0, 9.5)], acc);
        }
        "Ball Screw" => {
            p.rect(1.0, 6.0, 15.0, 10.0, ink);
            let mut x = 2.5;
            while x < 14.5 {
                p.line(&[(x, 10.0), (x + 1.4, 6.0)], acc);
                x += 2.0;
            }
        }
        "Carriage" if category.contains("Linear") => {
            p.rect(2.0, 11.0, 14.0, 14.0, acc);
            p.rect(3.5, 4.0, 12.5, 11.0, ink);
            p.line(&[(6.0, 4.0), (6.0, 11.0)], ink);
            p.line(&[(10.0, 4.0), (10.0, 11.0)], ink);
        }
        "Eye" => {
            p.circle(8.0, 4.5, 3.2, ink);
            p.circle(8.0, 4.5, 1.3, acc);
            shank(6.4, 9.6, 7.7, 14.5);
            threads(6.4, 9.6, 9.5, 14.0);
        }
        "T-Bolt" => {
            p.rect(2.5, 1.5, 13.5, 4.5, ink);
            shank(6.0, 10.0, 4.5, 14.5);
            threads(6.0, 10.0, 8.0, 14.0);
        }
        "Square Head" => {
            p.rect(4.5, 1.5, 11.5, 5.0, ink);
            p.rect(3.0, 5.0, 13.0, 6.2, ink);
            shank(6.0, 10.0, 6.2, 14.5);
            threads(6.0, 10.0, 8.5, 14.0);
        }
        "Shoulder" => {
            p.rect(3.5, 1.5, 12.5, 5.0, ink);
            shank(5.5, 10.5, 5.0, 10.5);
            shank(6.5, 9.5, 10.5, 14.5);
            threads(6.5, 9.5, 11.0, 14.0);
        }
        "Fasteners" | "Bolts" | "Hex Head" | "Carriage" => {
            p.rect(3.5, 1.5, 12.5, 5.0, ink);
            p.line(&[(6.5, 1.5), (6.5, 5.0)], ink);
            p.line(&[(9.5, 1.5), (9.5, 5.0)], ink);
            shank(6.0, 10.0, 5.0, 14.5);
            threads(6.0, 10.0, 8.0, 14.0);
        }
        "Hex Head Flanged" => {
            p.rect(4.5, 1.5, 11.5, 4.0, ink);
            p.rect(2.5, 4.0, 13.5, 5.5, ink);
            shank(6.0, 10.0, 5.5, 14.5);
            threads(6.0, 10.0, 8.5, 14.0);
        }
        "Socket Head" | "Pan Head" | "Cheese Head" => {
            p.rect(4.0, 1.5, 12.0, 6.0, ink);
            p.rect(6.5, 1.5, 9.5, 4.0, acc);
            shank(6.0, 10.0, 6.0, 14.5);
            threads(6.0, 10.0, 9.0, 14.0);
        }
        "Countersunk" => {
            p.closed(&[(2.5, 2.0), (13.5, 2.0), (10.0, 6.0), (6.0, 6.0)], ink);
            shank(6.0, 10.0, 6.0, 14.5);
            threads(6.0, 10.0, 8.5, 14.0);
        }
        "Button Head" | "Round Head" => {
            p.arc(8.0, 7.0, 5.5, 0.0, 180.0, ink);
            p.line(&[(2.5, 7.0), (13.5, 7.0)], ink);
            shank(6.0, 10.0, 7.0, 14.5);
        }
        "Set Screws" | "Flat Point" | "Cone Point" | "Cup Point" | "Dog Point" => {
            p.rect(5.5, 2.0, 10.5, 14.0, ink);
            p.rect(6.8, 2.0, 9.2, 5.0, acc);
            threads(5.5, 10.5, 6.5, 13.0);
        }
        "Studs" | "Threaded Rod" | "Double End" | "Weld" => {
            p.rect(6.0, 1.5, 10.0, 14.5, ink);
            threads(6.0, 10.0, 2.5, 14.0);
        }
        "Nuts" | "Hex" => {
            hexagon(8.0, 8.0, 6.3, ink);
            p.circle(8.0, 8.0, 2.8, acc);
        }
        // Seen from the side, where these nuts differ.
        "Hex Thin" => {
            p.rect(2.5, 6.0, 13.5, 10.0, ink);
            p.line(&[(6.0, 6.0), (6.0, 10.0)], ink);
            p.line(&[(10.0, 6.0), (10.0, 10.0)], ink);
        }
        "Hex Flanged" => {
            p.rect(4.0, 3.5, 12.0, 9.5, ink);
            p.rect(2.0, 9.5, 14.0, 12.5, ink);
            p.line(&[(8.0, 3.5), (8.0, 9.5)], acc);
        }
        "Prevailing Torque" => {
            p.rect(3.0, 6.0, 13.0, 13.0, ink);
            p.line(&[(6.3, 6.0), (6.3, 13.0)], ink);
            p.line(&[(9.7, 6.0), (9.7, 13.0)], ink);
            p.rect(4.5, 2.5, 11.5, 6.0, acc);
        }
        "Coupling" => {
            p.rect(4.5, 1.5, 11.5, 14.5, ink);
            p.line(&[(8.0, 1.5), (8.0, 14.5)], ink);
            threads(4.5, 11.5, 4.0, 12.5);
        }
        "Square" => {
            p.rect(2.5, 2.5, 13.5, 13.5, ink);
            p.circle(8.0, 8.0, 2.8, acc);
        }
        "Wing" => {
            p.circle(8.0, 8.0, 2.6, acc);
            p.closed(&[(5.4, 6.5), (1.5, 3.0), (1.5, 11.0), (5.4, 9.5)], ink);
            p.closed(&[(10.6, 6.5), (14.5, 3.0), (14.5, 11.0), (10.6, 9.5)], ink);
        }
        "Round" => {
            p.circle(8.0, 8.0, 6.3, ink);
            p.circle(8.0, 8.0, 2.8, acc);
            p.disc(8.0, 3.6, 0.9, ink);
            p.disc(8.0, 12.4, 0.9, ink);
        }
        "Slotted" => {
            hexagon(8.0, 8.0, 6.3, ink);
            p.circle(8.0, 8.0, 2.4, acc);
            p.line(&[(8.0, 1.5), (8.0, 4.8)], ink);
            p.line(&[(8.0, 11.2), (8.0, 14.5)], ink);
            p.line(&[(2.5, 4.8), (5.2, 6.4)], ink);
            p.line(&[(13.5, 11.2), (10.8, 9.6)], ink);
        }
        "T-Slot" => {
            section(&[(2.0, 9.0), (14.0, 9.0), (14.0, 13.0), (2.0, 13.0)]);
            p.rect(5.5, 3.0, 10.5, 9.0, ink);
            p.line(&[(8.0, 3.0), (8.0, 13.0)], acc);
        }
        "Clinch Nuts" => {
            p.rect(4.0, 2.5, 12.0, 8.0, ink);
            p.rect(5.5, 8.0, 10.5, 13.5, acc);
        }
        "Cage Nuts" => {
            p.rect(2.5, 3.5, 13.5, 12.5, ink);
            hexagon(8.0, 8.0, 3.4, acc);
        }
        "Cap" => {
            p.rect(3.5, 8.0, 12.5, 13.0, ink);
            p.arc(8.0, 8.0, 4.0, 0.0, 180.0, ink);
            p.rect(6.2, 9.5, 9.8, 13.0, acc);
        }
        "Washers" | "Plain" | "Large" | "Shim" | "Thrust Washer" | "Thrust Washers" | "Shims"
        | "Conical" | "Spherical" | "Toothed" | "Taper Washer" | "Magnets" | "Tab Washer" => {
            ring(2.8, 6.3)
        }
        "Spring" => {
            p.arc(8.0, 8.0, 6.0, 25.0, 335.0, ink);
            p.arc(8.0, 8.0, 3.0, 25.0, 335.0, acc);
        }
        "Pins" | "Cylindrical" | "Grooved" | "Clevis" | "Cotter" => {
            p.rect(6.0, 1.5, 10.0, 14.5, ink);
            p.line(&[(6.0, 3.0), (10.0, 3.0)], acc);
            p.line(&[(6.0, 13.0), (10.0, 13.0)], acc);
        }
        "Internal Thread" => {
            // A pin seen in section: its tapped hole from the top.
            p.rect(5.5, 1.5, 10.5, 14.5, ink);
            p.rect(7.0, 1.5, 9.0, 6.5, acc);
            threads(7.0, 9.0, 2.5, 6.0);
        }
        "Taper" => p.closed(&[(5.5, 1.5), (10.5, 1.5), (9.5, 14.5), (6.5, 14.5)], ink),
        "Rivets" | "Blind" if !category.contains("Flanges") => {
            p.arc(8.0, 6.0, 5.0, 0.0, 180.0, ink);
            p.line(&[(3.0, 6.0), (13.0, 6.0)], ink);
            shank(6.0, 10.0, 6.0, 14.5);
        }
        "Shaft Parts"
        | "Bearings"
        | "Deep Groove Ball"
        | "Angular Contact Ball"
        | "Self-Aligning Ball"
        | "Spherical Roller"
        | "Thrust Ball" => {
            p.circle(8.0, 8.0, 7.0, ink);
            p.circle(8.0, 8.0, 3.0, ink);
            for i in 0..8 {
                let a = (i as f32 * 45.0).to_radians();
                p.disc(8.0 + 5.0 * a.cos(), 8.0 + 5.0 * a.sin(), 1.0, acc);
            }
        }
        "Cylindrical Roller" | "Tapered Roller" | "Needle Roller" | "Plain Bush"
        | "Ball Bushing" | "Drill Bushings" => {
            p.rect(2.5, 3.0, 13.5, 13.0, ink);
            p.rect(5.0, 3.0, 11.0, 13.0, acc);
        }
        "Retaining Rings" | "External" | "Internal" | "E-Clip" => {
            p.arc(8.0, 8.0, 6.2, 40.0, 320.0, ink);
            p.arc(8.0, 8.0, 3.8, 40.0, 320.0, acc);
            p.line(&[(12.7, 4.0), (10.9, 5.6)], ink);
            p.line(&[(12.7, 12.0), (10.9, 10.4)], ink);
        }
        "Keys" | "Parallel" | "Woodruff" => {
            p.closed(
                &[
                    (4.0, 5.5),
                    (12.0, 5.5),
                    (14.0, 8.0),
                    (12.0, 10.5),
                    (4.0, 10.5),
                    (2.0, 8.0),
                ],
                ink,
            );
            p.line(&[(4.0, 8.0), (12.0, 8.0)], acc);
        }
        "Sealing" | "O-Ring" | "Radial Shaft Seal" | "Felt Ring" => {
            p.circle(8.0, 8.0, 6.3, ink);
            p.circle(8.0, 8.0, 4.2, ink);
        }
        "Collars" | "Set Collar" | "Lock Nuts" | "Slotted Bearing Nut" => {
            ring(3.2, 6.3);
            p.rect(7.0, 1.2, 9.0, 3.6, acc);
        }
        "Clamp Collar" => {
            // The ring, its slit on the right and the clamp screw across it.
            ring(3.2, 6.3);
            p.line(&[(11.2, 7.4), (14.6, 7.4)], ink);
            p.line(&[(11.2, 8.6), (14.6, 8.6)], ink);
            p.line(&[(12.6, 3.0), (12.6, 13.0)], acc);
        }
        "Slot Nut" => {
            // Seen from above: the block with two corners cut for turning in, its thread.
            p.closed(
                &[
                    (4.0, 11.0),
                    (14.5, 11.0),
                    (14.5, 7.5),
                    (12.0, 5.0),
                    (1.5, 5.0),
                    (1.5, 8.5),
                ],
                ink,
            );
            p.circle(8.0, 8.0, 1.8, acc);
        }
        "Structural Shapes" | "I-Beams" => section(&[
            (3.0, 2.0),
            (13.0, 2.0),
            (13.0, 4.0),
            (9.0, 4.0),
            (9.0, 12.0),
            (13.0, 12.0),
            (13.0, 14.0),
            (3.0, 14.0),
            (3.0, 12.0),
            (7.0, 12.0),
            (7.0, 4.0),
            (3.0, 4.0),
        ]),
        "Angles" => section(&[
            (3.0, 2.0),
            (5.5, 2.0),
            (5.5, 11.5),
            (13.0, 11.5),
            (13.0, 14.0),
            (3.0, 14.0),
        ]),
        "Channels" => section(&[
            (3.0, 2.0),
            (13.0, 2.0),
            (13.0, 4.5),
            (5.5, 4.5),
            (5.5, 11.5),
            (13.0, 11.5),
            (13.0, 14.0),
            (3.0, 14.0),
        ]),
        "Tees" => section(&[
            (2.5, 2.0),
            (13.5, 2.0),
            (13.5, 4.5),
            (9.2, 4.5),
            (9.2, 14.0),
            (6.8, 14.0),
            (6.8, 4.5),
            (2.5, 4.5),
        ]),
        "Zees" => section(&[
            (7.0, 2.0),
            (13.5, 2.0),
            (13.5, 4.3),
            (9.3, 4.3),
            (9.3, 14.0),
            (2.5, 14.0),
            (2.5, 11.7),
            (7.0, 11.7),
        ]),
        "T-Slot Profiles" | "Aluminium Framing" => {
            // A square with a T slot in each face and the core bore.
            let mut pts = Vec::new();
            let side = |pts: &mut Vec<(f32, f32)>, f: &dyn Fn(f32, f32) -> (f32, f32)| {
                for (a, z) in [
                    (0.0, 0.0),
                    (5.0, 0.0),
                    (5.0, 1.2),
                    (3.8, 1.2),
                    (3.8, 3.4),
                    (8.2, 3.4),
                    (8.2, 1.2),
                    (7.0, 1.2),
                    (7.0, 0.0),
                ] {
                    pts.push(f(a, z));
                }
            };
            side(&mut pts, &|a, z| (2.0 + a, 2.0 + z));
            side(&mut pts, &|a, z| (14.0 - z, 2.0 + a));
            side(&mut pts, &|a, z| (14.0 - a, 14.0 - z));
            side(&mut pts, &|a, z| (2.0 + z, 14.0 - a));
            p.closed(&pts, ink);
            p.circle(8.0, 8.0, 1.3, acc);
        }
        "Round Tubes" => {
            p.circle(8.0, 8.0, 6.3, ink);
            p.circle(8.0, 8.0, 4.5, ink);
        }
        "Square and Rectangular Tubes" => {
            p.rect(2.0, 3.0, 14.0, 13.0, ink);
            p.rect(4.0, 5.0, 12.0, 11.0, ink);
        }
        "Round Bars" => {
            p.circle(8.0, 8.0, 6.0, ink);
            p.disc(
                8.0,
                8.0,
                5.0,
                Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 70),
            );
        }
        "Square, Flat and Hexagon Bars" => {
            hexagon(8.0, 8.0, 6.3, ink);
            p.disc(
                8.0,
                8.0,
                3.5,
                Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 70),
            );
        }
        "Own Parts" => {
            p.block(
                [3.0, 6.0, 7.0, 7.0, 3.5],
                ink,
                Color32::from_rgba_unmultiplied(acc.r(), acc.g(), acc.b(), 60),
            );
        }
        "Machine Elements" | "Gears and Chains" | "Spur Gear" => {
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                let (c, s) = (a.cos(), a.sin());
                p.line(
                    &[
                        (8.0 + 4.5 * c, 8.0 + 4.5 * s),
                        (8.0 + 6.8 * c, 8.0 + 6.8 * s),
                    ],
                    ink,
                );
            }
            p.circle(8.0, 8.0, 4.8, ink);
            p.circle(8.0, 8.0, 1.8, acc);
        }
        "Chain Sprocket" => {
            p.circle(8.0, 8.0, 6.0, ink);
            for k in 0..8 {
                let a = (k as f32 * 45.0).to_radians();
                p.disc(8.0 + 6.0 * a.cos(), 8.0 + 6.0 * a.sin(), 1.1, ink);
            }
            p.circle(8.0, 8.0, 2.0, acc);
        }
        "Pulley" => {
            p.line(
                &[
                    (2.5, 2.5),
                    (13.5, 2.5),
                    (13.5, 3.5),
                    (10.0, 8.0),
                    (13.5, 12.5),
                    (13.5, 13.5),
                    (2.5, 13.5),
                    (2.5, 12.5),
                    (6.0, 8.0),
                    (2.5, 3.5),
                    (2.5, 2.5),
                ],
                ink,
            );
            p.line(&[(1.0, 8.0), (15.0, 8.0)], acc);
        }
        "Springs" | "Compression" | "Extension" => {
            let mut pts = Vec::new();
            for k in 0..=12 {
                let y = 1.5 + 13.0 * k as f32 / 12.0;
                pts.push((if k % 2 == 0 { 4.0 } else { 12.0 }, y));
            }
            p.line(&pts, ink);
        }
        "Linear Motion" | "Rail" => {
            p.rect(1.5, 6.0, 14.5, 10.0, ink);
            p.line(&[(1.5, 8.0), (14.5, 8.0)], acc);
        }
        "Shaft Support" => {
            // A thin base, the tall body over it, the round shaft through the body.
            p.closed(
                &[
                    (1.0, 14.5),
                    (15.0, 14.5),
                    (15.0, 12.0),
                    (11.0, 12.0),
                    (11.0, 1.5),
                    (5.0, 1.5),
                    (5.0, 12.0),
                    (1.0, 12.0),
                ],
                ink,
            );
            p.circle(8.0, 6.5, 2.4, acc);
            p.line(&[(8.0, 1.5), (8.0, 4.1)], ink);
        }
        "Support Unit" => {
            // The housing seen along the screw: shoulders, the raised middle, the shaft.
            p.closed(
                &[
                    (1.0, 14.5),
                    (15.0, 14.5),
                    (15.0, 9.5),
                    (11.5, 9.5),
                    (11.5, 2.5),
                    (4.5, 2.5),
                    (4.5, 9.5),
                    (1.0, 9.5),
                ],
                ink,
            );
            p.circle(8.0, 8.0, 2.2, acc);
            p.line(&[(2.8, 9.5), (2.8, 14.5)], acc);
            p.line(&[(13.2, 9.5), (13.2, 14.5)], acc);
        }
        "Couplings" | "Jaw Coupling" => {
            // Two hubs and the spider between them, seen from the side, the shafts in them.
            p.rect(1.5, 3.5, 6.5, 12.5, ink);
            p.rect(9.5, 3.5, 14.5, 12.5, ink);
            p.rect(6.5, 4.5, 9.5, 11.5, acc);
            p.line(&[(0.5, 8.0), (4.5, 8.0)], acc);
            p.line(&[(11.5, 8.0), (15.5, 8.0)], acc);
        }
        "Pipe Parts" | "Fittings" | "Elbow" => {
            p.arc(13.0, 13.0, 9.5, 180.0, 270.0, ink);
            p.arc(13.0, 13.0, 4.5, 180.0, 270.0, ink);
            p.line(&[(3.5, 13.0), (8.5, 13.0)], acc);
            p.line(&[(13.0, 3.5), (13.0, 8.5)], acc);
        }
        "Reducer" => {
            p.closed(&[(2.0, 2.5), (14.0, 5.5), (14.0, 10.5), (2.0, 13.5)], ink);
        }
        "Threaded Coupling" => {
            p.rect(3.0, 4.0, 13.0, 12.0, ink);
            threads(4.0, 12.0, 5.0, 11.0);
        }
        "Tee" => {
            p.rect(1.5, 2.5, 14.5, 8.0, ink);
            p.rect(5.5, 8.0, 10.5, 14.5, ink);
        }
        "Flanges" | "Weld Neck" | "Slip-On" | "Blind" => {
            p.circle(8.0, 8.0, 6.5, ink);
            for k in 0..4 {
                let a = (45.0 + k as f32 * 90.0_f32).to_radians();
                p.circle(8.0 + 4.6 * a.cos(), 8.0 + 4.6 * a.sin(), 0.9, ink);
            }
            if leaf != "Blind" {
                p.circle(8.0, 8.0, 2.5, acc);
            }
        }
        "Valves" | "Ball Valve" => {
            p.closed(&[(1.5, 5.0), (8.0, 9.0), (1.5, 13.0)], ink);
            p.closed(&[(14.5, 5.0), (8.0, 9.0), (14.5, 13.0)], ink);
            p.line(&[(8.0, 9.0), (8.0, 3.0)], acc);
            p.line(&[(5.0, 3.0), (11.0, 3.0)], acc);
        }
        "Sheet Metal Hardware" | "Standoffs" => {
            hexagon(8.0, 8.0, 6.0, ink);
            p.circle(8.0, 8.0, 2.4, acc);
        }
        "Clinch Studs" => {
            p.rect(4.0, 1.5, 12.0, 4.5, ink);
            shank(6.0, 10.0, 4.5, 14.5);
            threads(6.0, 10.0, 7.0, 14.0);
        }
        "Other Parts" | "Plugs" => {
            p.rect(3.0, 2.0, 13.0, 6.0, ink);
            shank(5.0, 11.0, 6.0, 14.0);
            threads(5.0, 11.0, 7.5, 13.5);
        }
        "Grease Fittings" => {
            hexagon(8.0, 10.5, 4.0, ink);
            p.line(&[(8.0, 6.5), (8.0, 2.5)], acc);
            p.circle(8.0, 2.8, 1.3, acc);
        }
        "Clamps" => {
            p.arc(8.0, 8.0, 6.0, -60.0, 240.0, ink);
            p.rect(10.0, 1.5, 14.5, 5.0, acc);
        }
        "Caps" => {
            p.line(&[(3.5, 13.5), (3.5, 5.0)], ink);
            p.arc(8.0, 5.0, 4.5, 180.0, 360.0, ink);
            p.line(&[(12.5, 5.0), (12.5, 13.5)], ink);
        }
        "Handles" => {
            p.line(
                &[
                    (2.5, 13.5),
                    (2.5, 6.0),
                    (4.5, 4.0),
                    (11.5, 4.0),
                    (13.5, 6.0),
                    (13.5, 13.5),
                ],
                ink,
            );
            p.line(&[(5.0, 13.5), (5.0, 7.0), (11.0, 7.0), (11.0, 13.5)], ink);
        }
        "Knobs" => {
            p.circle(8.0, 6.0, 4.6, ink);
            shank(6.5, 9.5, 10.5, 14.5);
        }
        "Feet" => {
            shank(6.8, 9.2, 1.5, 10.0);
            p.rect(2.5, 10.0, 13.5, 13.5, ink);
        }
        "Hinges" => {
            p.rect(1.5, 3.0, 7.0, 13.0, ink);
            p.rect(9.0, 3.0, 14.5, 13.0, ink);
            p.rect(7.0, 2.0, 9.0, 14.0, acc);
        }
        _ => {
            p.block([3.0, 6.0, 7.0, 7.0, 3.5], ink, Color32::TRANSPARENT);
        }
    }
}

/// A small X / Y / Z triad in the top-left corner: the 3D sketch versions
/// of the 2D icons.
fn badge3d(p: &Pen, c: Color32) {
    p.line(&[(1.5, 5.5), (1.5, 1.0)], c);
    p.line(&[(1.5, 5.5), (6.0, 5.5)], c);
    p.line(&[(1.5, 5.5), (4.5, 3.0)], c);
}

/// Draws `icon` into `rect` (square) with palette `k`.
pub fn paint(painter: &Painter, rect: Rect, icon: Icon, k: &Palette) {
    let pen = Pen {
        p: painter,
        r: rect,
        w: (rect.width() / 16.0 * 1.15).max(1.0),
    };
    let (ink, acc, hot, warn, ok) = (k.ink, k.accent, k.hot, k.warn, k.ok);
    let tint = |c: Color32, a: u8| Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
    let soft = tint(acc, 70);
    let p = &pen;
    use Icon::*;
    match icon {
        StepNext => {
            p.line(&[(2.5, 8.0), (12.5, 8.0)], acc);
            p.head((14.0, 8.0), (1.0, 0.0), acc);
            p.head((14.0, 8.0), (1.0, 0.0), acc);
            p.line(&[(8.5, 3.5), (13.0, 8.0), (8.5, 12.5)], acc);
        }
        StepBack => {
            p.line(&[(13.5, 8.0), (3.5, 8.0)], ink);
            p.line(&[(7.5, 3.5), (3.0, 8.0), (7.5, 12.5)], ink);
        }
        ReturnUp => {
            p.line(&[(3.5, 13.0), (11.5, 13.0), (11.5, 3.5)], ink);
            p.line(&[(7.5, 7.0), (11.5, 3.0), (15.0, 7.0)], acc);
        }
        ReturnTop => {
            // Up past every level to the bar on top.
            p.line(&[(2.5, 1.5), (13.5, 1.5)], ink);
            p.line(&[(8.0, 14.5), (8.0, 4.0)], acc);
            p.line(&[(4.5, 7.5), (8.0, 4.0), (11.5, 7.5)], acc);
            p.line(&[(4.5, 12.0), (8.0, 8.5), (11.5, 12.0)], acc);
        }
        MenuOk => {
            p.line(&[(2.5, 8.5), (6.5, 12.5), (13.5, 3.5)], ok);
        }
        MenuApply => {
            p.line(&[(1.5, 8.5), (4.5, 11.5), (9.5, 4.5)], ok);
            p.line(&[(11.0, 9.5), (15.0, 9.5)], acc);
            p.line(&[(13.0, 7.5), (13.0, 11.5)], acc);
        }
        MenuCancel => {
            p.line(&[(3.5, 3.5), (12.5, 12.5)], warn);
            p.line(&[(12.5, 3.5), (3.5, 12.5)], warn);
        }
        MenuFlip => {
            p.line(&[(1.5, 8.0), (14.5, 8.0)], tint(ink, 150));
            p.line(&[(8.0, 6.5), (8.0, 2.5)], acc);
            p.line(&[(5.5, 4.5), (8.0, 2.0), (10.5, 4.5)], acc);
            p.line(&[(8.0, 9.5), (8.0, 13.5)], hot);
            p.line(&[(5.5, 11.5), (8.0, 14.0), (10.5, 11.5)], hot);
        }
        MenuRepeat => {
            p.line(
                &[
                    (12.5, 5.0),
                    (10.0, 3.0),
                    (6.0, 3.0),
                    (3.0, 6.0),
                    (3.0, 10.0),
                    (6.0, 13.0),
                    (10.0, 13.0),
                    (13.0, 10.0),
                ],
                acc,
            );
            p.line(&[(13.0, 2.0), (13.0, 5.5), (9.5, 5.5)], acc);
        }
        SelOther => {
            p.closed(
                &[(2.0, 5.0), (9.0, 5.0), (9.0, 12.0), (2.0, 12.0)],
                tint(ink, 150),
            );
            p.closed(&[(6.0, 2.5), (13.5, 2.5), (13.5, 9.5), (6.0, 9.5)], acc);
        }
        SelLoop => {
            p.closed(&[(3.0, 3.0), (13.0, 3.0), (13.0, 13.0), (3.0, 13.0)], acc);
            p.disc(3.0, 3.0, 1.4, hot);
        }
        SelTangent => {
            p.line(&[(1.5, 13.0), (7.0, 13.0)], acc);
            p.line(&[(7.0, 13.0), (11.0, 11.5), (13.5, 8.0), (14.0, 3.0)], acc);
            p.disc(7.0, 13.0, 1.3, hot);
        }
        SelInvert => {
            p.fill(&[(2.5, 2.5), (8.0, 2.5), (8.0, 13.5), (2.5, 13.5)], acc);
            p.closed(&[(2.5, 2.5), (13.5, 2.5), (13.5, 13.5), (2.5, 13.5)], ink);
        }
        SelAll => {
            p.fill(&[(3.0, 3.0), (7.0, 3.0), (7.0, 7.0), (3.0, 7.0)], acc);
            p.fill(&[(9.0, 3.0), (13.0, 3.0), (13.0, 7.0), (9.0, 7.0)], acc);
            p.fill(&[(3.0, 9.0), (7.0, 9.0), (7.0, 13.0), (3.0, 13.0)], acc);
            p.fill(&[(9.0, 9.0), (13.0, 9.0), (13.0, 13.0), (9.0, 13.0)], acc);
        }
        SelPrevious => {
            p.closed(
                &[(5.0, 5.0), (13.5, 5.0), (13.5, 13.5), (5.0, 13.5)],
                tint(ink, 150),
            );
            p.line(&[(9.0, 2.0), (2.5, 2.0), (2.5, 8.5)], acc);
            p.line(&[(4.5, 0.5), (2.5, 2.0), (4.5, 3.5)], acc);
        }
        SelClear => {
            p.closed(
                &[(2.5, 2.5), (13.5, 2.5), (13.5, 13.5), (2.5, 13.5)],
                tint(ink, 150),
            );
            p.line(&[(5.5, 5.5), (10.5, 10.5)], warn);
            p.line(&[(10.5, 5.5), (5.5, 10.5)], warn);
        }
        Select => {
            p.fill(&[(4.0, 2.0), (4.0, 13.0), (7.0, 10.0)], ink);
            p.fill(&[(4.0, 2.0), (7.0, 10.0), (12.0, 9.5)], ink);
            p.line(&[(7.0, 10.0), (9.5, 14.5)], ink);
        }
        Line => {
            p.line(&[(2.5, 13.0), (13.5, 3.0)], acc);
            p.disc(2.5, 13.0, 1.3, hot);
            p.disc(13.5, 3.0, 1.3, hot);
        }
        CircleCenter => {
            p.circle(8.0, 8.0, 6.0, acc);
            p.disc(8.0, 8.0, 1.2, hot);
            p.dashed((8.0, 8.0), (12.2, 3.8), ink);
        }
        CircleTangent => {
            p.line(&[(1.0, 14.0), (15.0, 14.0)], ink);
            p.line(&[(1.5, 2.0), (8.0, 15.0)], ink);
            p.circle(8.6, 9.2, 4.6, acc);
        }
        ArcThree => {
            p.arc(8.0, 11.0, 6.0, 0.0, 180.0, acc);
            for (x, y) in [(2.0, 11.0), (8.0, 5.0), (14.0, 11.0)] {
                p.disc(x, y, 1.2, hot);
            }
        }
        ArcTangent => {
            p.line(&[(1.0, 13.0), (7.0, 13.0)], ink);
            p.arc(7.0, 7.5, 5.5, -90.0, 90.0, acc);
            p.disc(7.0, 13.0, 1.2, hot);
        }
        ArcCenter => {
            p.arc(6.0, 10.0, 7.0, 0.0, 90.0, acc);
            p.dashed((6.0, 10.0), (13.0, 10.0), ink);
            p.dashed((6.0, 10.0), (6.0, 3.0), ink);
            p.disc(6.0, 10.0, 1.2, hot);
        }
        Rect2 => {
            p.rect(2.5, 4.0, 13.5, 12.5, acc);
            p.disc(2.5, 12.5, 1.3, hot);
            p.disc(13.5, 4.0, 1.3, hot);
        }
        Rect3 => {
            p.closed(&[(2.0, 10.0), (9.0, 3.0), (14.0, 8.0), (7.0, 15.0)], acc);
            for (x, y) in [(2.0, 10.0), (9.0, 3.0), (14.0, 8.0)] {
                p.disc(x, y, 1.2, hot);
            }
        }
        RectCenter => {
            p.rect(2.5, 4.0, 13.5, 12.5, acc);
            p.dashed((2.5, 12.5), (13.5, 4.0), ink);
            p.disc(8.0, 8.25, 1.3, hot);
            p.disc(13.5, 4.0, 1.2, hot);
        }
        RectCenter3 => {
            p.closed(&[(2.0, 10.0), (9.0, 3.0), (14.0, 8.0), (7.0, 15.0)], acc);
            p.disc(8.0, 9.0, 1.3, hot);
            p.dashed((8.0, 9.0), (11.5, 5.5), ink);
        }
        SlotCenter | SlotOverall | SlotPoint => {
            p.line(&[(5.0, 5.0), (11.0, 5.0)], acc);
            p.line(&[(5.0, 11.0), (11.0, 11.0)], acc);
            p.arc(5.0, 8.0, 3.0, 90.0, 270.0, acc);
            p.arc(11.0, 8.0, 3.0, -90.0, 90.0, acc);
            match icon {
                SlotCenter => {
                    p.disc(5.0, 8.0, 1.1, hot);
                    p.disc(11.0, 8.0, 1.1, hot);
                }
                SlotOverall => {
                    p.disc(2.0, 8.0, 1.1, hot);
                    p.disc(14.0, 8.0, 1.1, hot);
                }
                _ => p.disc(8.0, 8.0, 1.2, hot),
            }
        }
        SlotArc => {
            p.arc(8.0, 14.0, 10.0, 35.0, 145.0, acc);
            p.arc(8.0, 14.0, 5.0, 35.0, 145.0, acc);
            p.arc(8.0, 14.0, 7.5, 60.0, 120.0, ink);
            p.disc(8.0, 14.0, 1.1, hot);
        }
        Spline => {
            let pts: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let t = i as f32 / 24.0;
                    (
                        2.0 + 12.0 * t,
                        9.0 - 5.0 * (t * std::f32::consts::TAU).sin(),
                    )
                })
                .collect();
            p.line(&pts, acc);
            p.dashed((2.0, 9.0), (5.0, 2.5), ink);
            p.dashed((11.0, 15.5), (14.0, 9.0), ink);
            p.disc(5.0, 2.5, 1.0, hot);
            p.disc(11.0, 15.5, 1.0, hot);
        }
        Ellipse => {
            let pts: Vec<(f32, f32)> = (0..=36)
                .map(|i| {
                    let a = i as f32 / 36.0 * std::f32::consts::TAU;
                    (8.0 + 6.5 * a.cos(), 8.0 + 4.0 * a.sin())
                })
                .collect();
            p.line(&pts, acc);
            p.disc(8.0, 8.0, 1.1, hot);
        }
        Point => {
            p.line(&[(8.0, 3.0), (8.0, 13.0)], ink);
            p.line(&[(3.0, 8.0), (13.0, 8.0)], ink);
            p.disc(8.0, 8.0, 2.0, hot);
        }
        Polygon => {
            let pts: Vec<(f32, f32)> = (0..6)
                .map(|i| {
                    let a = (i as f32 * 60.0 + 30.0).to_radians();
                    (8.0 + 6.0 * a.cos(), 8.0 + 6.0 * a.sin())
                })
                .collect();
            p.closed(&pts, acc);
            p.disc(8.0, 8.0, 1.1, hot);
        }
        Fillet2d => {
            p.line(&[(2.0, 14.0), (2.0, 8.0)], ink);
            p.line(&[(8.0, 2.0), (14.0, 2.0)], ink);
            p.arc(8.0, 8.0, 6.0, 90.0, 180.0, acc);
            p.dashed((2.0, 8.0), (2.0, 2.0), tint(ink, 120));
            p.dashed((2.0, 2.0), (8.0, 2.0), tint(ink, 120));
        }
        Chamfer2d => {
            p.line(&[(2.0, 14.0), (2.0, 8.0)], ink);
            p.line(&[(8.0, 2.0), (14.0, 2.0)], ink);
            p.line(&[(2.0, 8.0), (8.0, 2.0)], acc);
            p.dashed((2.0, 8.0), (2.0, 2.0), tint(ink, 120));
            p.dashed((2.0, 2.0), (8.0, 2.0), tint(ink, 120));
        }
        Text => {
            p.text(8.0, 8.5, "A", 13.0, acc);
            p.line(&[(2.0, 14.5), (14.0, 14.5)], ink);
        }
        Move => {
            p.rect(2.0, 8.0, 7.0, 13.0, tint(ink, 140));
            p.rect(9.0, 3.0, 14.0, 8.0, acc);
            p.line(&[(5.0, 9.0), (10.5, 5.5)], hot);
            p.head((11.0, 5.0), (1.0, -0.6), hot);
        }
        Copy => {
            p.rect(2.0, 8.0, 7.0, 13.0, acc);
            p.rect(9.0, 3.0, 14.0, 8.0, acc);
            p.text(11.5, 13.0, "+", 7.0, hot);
        }
        Rotate => {
            p.closed(
                &[(8.0, 8.0), (14.0, 8.0), (14.0, 11.0), (8.0, 11.0)],
                tint(ink, 140),
            );
            p.closed(&[(8.0, 8.0), (12.2, 3.8), (14.3, 5.9), (10.1, 10.1)], acc);
            p.arc(8.0, 8.0, 5.0, 95.0, 175.0, hot);
            p.disc(8.0, 8.0, 1.2, hot);
        }
        Trim => {
            p.line(&[(8.0, 1.5), (8.0, 14.5)], ink);
            p.line(&[(1.5, 8.0), (8.0, 8.0)], acc);
            p.dashed((8.0, 8.0), (14.5, 8.0), warn);
            p.line(&[(10.5, 5.5), (13.5, 10.5)], warn);
            p.line(&[(13.5, 5.5), (10.5, 10.5)], warn);
        }
        Extend => {
            p.line(&[(14.0, 1.5), (14.0, 14.5)], ink);
            p.line(&[(2.0, 8.0), (7.0, 8.0)], acc);
            p.dashed((7.0, 8.0), (13.0, 8.0), acc);
            p.head((13.8, 8.0), (1.0, 0.0), hot);
        }
        Split => {
            p.line(&[(8.0, 1.5), (8.0, 14.5)], ink);
            p.line(&[(1.5, 8.0), (7.0, 8.0)], acc);
            p.line(&[(9.0, 8.0), (14.5, 8.0)], acc);
            p.disc(8.0, 8.0, 1.4, hot);
        }
        Offset => {
            p.line(&[(2.0, 14.0), (2.0, 5.0), (11.0, 5.0)], ink);
            p.line(&[(5.0, 14.0), (5.0, 8.0), (14.0, 8.0)], acc);
            p.head((5.0, 8.0), (1.0, 1.0), hot);
        }
        Scale => {
            p.rect(2.0, 9.0, 7.0, 14.0, tint(ink, 140));
            p.rect(2.0, 2.0, 14.0, 14.0, acc);
            p.line(&[(7.0, 9.0), (12.0, 4.0)], hot);
            p.head((12.5, 3.5), (1.0, -1.0), hot);
        }
        Stretch => {
            p.line(&[(2.0, 4.0), (9.0, 4.0)], ink);
            p.line(&[(2.0, 12.0), (9.0, 12.0)], ink);
            p.line(&[(2.0, 4.0), (2.0, 12.0)], ink);
            p.line(&[(9.0, 4.0), (14.0, 4.0)], acc);
            p.line(&[(9.0, 12.0), (14.0, 12.0)], acc);
            p.line(&[(14.0, 4.0), (14.0, 12.0)], acc);
            p.head((15.0, 8.0), (1.0, 0.0), hot);
        }
        PatternRect => {
            for (x, y) in [(2.0, 2.0), (9.0, 2.0), (2.0, 9.0), (9.0, 9.0)] {
                p.rect(
                    x,
                    y,
                    x + 5.0,
                    y + 5.0,
                    if (x, y) == (2.0, 9.0) { ink } else { acc },
                );
            }
        }
        PatternPath => {
            p.arc(8.0, 16.0, 12.0, 200.0, 340.0, ink);
            for (x, y) in [(2.8, 10.0), (8.0, 4.2), (13.2, 10.0)] {
                p.rect(x - 2.0, y - 2.0, x + 2.0, y + 2.0, acc);
            }
        }
        SplineInterp => {
            let path: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.0;
                    (
                        2.0 + 12.0 * t,
                        9.0 - 5.0 * (t * std::f32::consts::TAU * 0.9).sin(),
                    )
                })
                .collect();
            p.line(&path, acc);
            for (x, y) in [(2.0, 9.0), (6.0, 4.4), (10.5, 12.0), (14.0, 9.6)] {
                p.disc(x, y, 1.3, hot);
            }
        }
        PatternPoints => {
            p.rect(1.5, 1.5, 6.0, 6.0, ink);
            for (x, y) in [(12.0, 4.0), (5.0, 12.0), (13.0, 13.0)] {
                p.disc(x, y, 1.4, hot);
                p.rect(x - 2.2, y - 2.2, x + 2.2, y + 2.2, acc);
            }
        }
        PatternCirc => {
            for i in 0..6 {
                let a = (i as f32 * 60.0).to_radians();
                p.circle(
                    8.0 + 5.0 * a.cos(),
                    8.0 + 5.0 * a.sin(),
                    1.8,
                    if i == 0 { ink } else { acc },
                );
            }
            p.disc(8.0, 8.0, 1.1, hot);
        }
        Mirror => {
            p.dashed((8.0, 1.0), (8.0, 15.0), hot);
            p.closed(&[(2.0, 4.0), (6.0, 7.0), (2.0, 12.0)], ink);
            p.closed(&[(14.0, 4.0), (10.0, 7.0), (14.0, 12.0)], acc);
        }
        Dimension => {
            p.line(&[(2.0, 4.0), (2.0, 13.0)], ink);
            p.line(&[(14.0, 4.0), (14.0, 13.0)], ink);
            p.line(&[(3.5, 10.0), (12.5, 10.0)], acc);
            p.head((2.2, 10.0), (-1.0, 0.0), acc);
            p.head((13.8, 10.0), (1.0, 0.0), acc);
            p.text(8.0, 6.0, "D", 7.5, hot);
        }
        Coincident => {
            p.line(&[(1.5, 13.0), (8.0, 8.0)], acc);
            p.line(&[(8.0, 8.0), (14.5, 12.0)], ink);
            p.disc(8.0, 8.0, 2.0, hot);
        }
        Collinear => {
            p.line(&[(1.0, 12.0), (7.0, 8.0)], acc);
            p.line(&[(9.0, 6.7), (15.0, 2.7)], acc);
            p.dashed((7.0, 8.0), (9.0, 6.7), ink);
        }
        Concentric => {
            p.circle(8.0, 8.0, 6.0, acc);
            p.circle(8.0, 8.0, 3.0, ink);
            p.disc(8.0, 8.0, 1.1, hot);
        }
        Fix => {
            p.line(&[(2.0, 12.0), (14.0, 12.0)], acc);
            p.fill(&[(8.0, 12.0), (5.5, 4.5), (10.5, 4.5)], hot);
            p.line(&[(4.0, 4.5), (12.0, 4.5)], ink);
        }
        Parallel => {
            p.line(&[(2.0, 12.0), (10.0, 3.0)], acc);
            p.line(&[(6.0, 14.0), (14.0, 5.0)], acc);
        }
        Perpendicular => {
            p.line(&[(2.0, 13.0), (14.0, 13.0)], acc);
            p.line(&[(6.0, 13.0), (6.0, 2.0)], acc);
            p.line(&[(6.0, 10.0), (9.0, 10.0), (9.0, 13.0)], ink);
        }
        Horizontal => {
            p.line(&[(2.0, 8.0), (14.0, 8.0)], acc);
            p.text(8.0, 4.0, "H", 6.5, ink);
        }
        Vertical => {
            p.line(&[(8.0, 2.0), (8.0, 14.0)], acc);
            p.text(12.0, 8.0, "V", 6.5, ink);
        }
        Tangent => {
            p.circle(8.0, 9.5, 4.5, ink);
            p.line(&[(1.0, 5.0), (15.0, 5.0)], acc);
            p.disc(8.0, 5.0, 1.2, hot);
        }
        Smooth => {
            p.arc(4.0, 12.0, 6.0, 0.0, 90.0, ink);
            p.arc(12.0, 12.0, 6.0, 90.0, 180.0, acc);
            p.text(12.5, 13.0, "G2", 5.0, hot);
        }
        Symmetric => {
            p.dashed((8.0, 1.0), (8.0, 15.0), hot);
            p.line(&[(2.0, 4.0), (5.0, 12.0)], acc);
            p.line(&[(14.0, 4.0), (11.0, 12.0)], acc);
        }
        Equal => {
            p.line(&[(3.0, 6.0), (13.0, 6.0)], acc);
            p.line(&[(3.0, 10.0), (13.0, 10.0)], acc);
        }
        Relax => {
            p.line(
                &[
                    (2.0, 8.0),
                    (4.0, 5.0),
                    (6.0, 11.0),
                    (8.0, 5.0),
                    (10.0, 11.0),
                    (12.0, 5.0),
                    (14.0, 8.0),
                ],
                acc,
            );
            p.disc(14.0, 8.0, 1.2, hot);
        }
        Dof => {
            p.line(&[(8.0, 2.5), (8.0, 13.5)], acc);
            p.line(&[(2.5, 8.0), (13.5, 8.0)], acc);
            for (t, d) in [
                ((8.0, 2.0), (0.0, -1.0)),
                ((8.0, 14.0), (0.0, 1.0)),
                ((2.0, 8.0), (-1.0, 0.0)),
                ((14.0, 8.0), (1.0, 0.0)),
            ] {
                p.head(t, d, acc);
            }
            p.disc(8.0, 8.0, 1.3, hot);
        }
        ShowConstraints => {
            p.rect(2.0, 3.0, 9.0, 9.0, ink);
            p.text(5.5, 6.0, "H", 5.5, acc);
            p.rect(7.0, 8.0, 14.0, 14.0, ink);
            p.text(10.5, 11.0, "//", 5.0, acc);
        }
        CoordSystem => {
            p.line(&[(3.0, 13.0), (13.0, 13.0)], warn);
            p.head((14.0, 13.0), (1.0, 0.0), warn);
            p.line(&[(3.0, 13.0), (3.0, 3.0)], ok);
            p.head((3.0, 2.0), (0.0, -1.0), ok);
            p.disc(3.0, 13.0, 1.3, hot);
        }
        Construction => {
            p.dashed((2.0, 13.0), (14.0, 3.0), acc);
            p.disc(2.0, 13.0, 1.1, hot);
        }
        Centerline => {
            let pts = [
                (2.0, 13.0),
                (5.6, 10.0),
                (6.8, 9.0),
                (7.4, 8.5),
                (8.6, 7.5),
                (12.2, 4.5),
            ];
            p.line(&pts[0..2], acc);
            p.line(&pts[2..4], acc);
            p.line(&pts[4..6], acc);
        }
        Normal => {
            p.line(&[(2.0, 13.0), (14.0, 3.0)], acc);
        }
        Demo => {
            p.rect(2.0, 2.0, 14.0, 14.0, ink);
            p.circle(8.0, 8.0, 3.5, acc);
            p.text(8.0, 8.0, "?", 6.0, hot);
        }
        Finish => {
            p.circle(8.0, 8.0, 6.5, ok);
            p.line(&[(4.5, 8.0), (7.0, 10.8), (11.8, 5.0)], ok);
        }
        StartSketch => {
            p.closed(&[(1.0, 11.0), (7.0, 6.0), (15.0, 6.0), (9.0, 11.0)], ink);
            p.line(&[(4.0, 10.0), (11.0, 7.0)], acc);
            p.line(
                &[
                    (11.0, 1.0),
                    (14.0, 4.0),
                    (8.0, 10.0),
                    (6.0, 10.5),
                    (6.5, 8.5),
                    (11.0, 1.0),
                ],
                hot,
            );
        }
        Extrude | ExtrudeCut | ExtrudeIntersect | ExtrudeNewSolid | ExtrudeSurface => {
            p.block([2.0, 7.0, 9.0, 6.0, 5.0], ink, soft);
            if icon == ExtrudeCut {
                // The arrow goes into the material.
                p.line(&[(8.0, 1.0), (8.0, 8.5)], hot);
                p.head((8.0, 9.5), (0.0, 1.0), hot);
            } else {
                p.line(&[(8.0, 6.0), (8.0, 1.5)], hot);
                p.head((8.0, 1.0), (0.0, -1.0), hot);
            }
            operation_badge(p, icon, hot, acc);
        }
        Revolve | RevolveCut | RevolveIntersect | RevolveNewSolid | RevolveSurface => {
            p.dashed((3.0, 1.0), (3.0, 15.0), hot);
            p.arc(3.0, 8.0, 10.0, -50.0, 50.0, acc);
            p.closed(&[(5.0, 4.0), (10.0, 4.0), (10.0, 12.0), (5.0, 12.0)], ink);
            operation_badge(p, icon, hot, acc);
        }
        Sweep => {
            let path: Vec<(f32, f32)> = (0..=16)
                .map(|i| {
                    let t = i as f32 / 16.0;
                    (2.0 + 12.0 * t, 12.0 - 8.0 * t * t)
                })
                .collect();
            p.line(&path, hot);
            p.circle(2.5, 12.0, 2.2, acc);
            p.circle(13.5, 4.0, 2.2, acc);
        }
        Loft => {
            p.rect(1.5, 9.0, 7.5, 14.0, acc);
            p.circle(12.0, 5.0, 3.0, acc);
            p.line(&[(7.5, 9.0), (10.0, 2.8)], ink);
            p.line(&[(7.5, 14.0), (14.0, 7.5)], ink);
        }
        Coil => {
            for i in 0..4 {
                let y = 3.0 + i as f32 * 3.2;
                p.arc(8.0, y + 1.6, 5.0, 200.0, 340.0, acc);
            }
            p.dashed((8.0, 1.0), (8.0, 15.0), hot);
        }
        Rib => {
            p.line(&[(2.0, 14.0), (2.0, 2.0)], ink);
            p.line(&[(2.0, 14.0), (14.0, 14.0)], ink);
            p.fill(&[(2.0, 5.0), (11.0, 14.0), (2.0, 14.0)], soft);
            p.line(&[(2.0, 5.0), (11.0, 14.0)], acc);
        }
        Emboss => {
            p.rect(1.5, 4.0, 14.5, 13.0, ink);
            p.text(8.0, 8.5, "E", 9.0, acc);
        }
        Hole => {
            p.block([2.0, 7.0, 10.0, 6.0, 4.0], ink, tint(ink, 40));
            let pts: Vec<(f32, f32)> = (0..=24)
                .map(|i| {
                    let a = i as f32 / 24.0 * std::f32::consts::TAU;
                    (8.6 + 2.6 * a.cos(), 5.6 + 1.2 * a.sin())
                })
                .collect();
            p.line(&pts, acc);
        }
        SlotFeature => {
            p.block([1.5, 7.0, 11.0, 6.0, 4.0], ink, tint(ink, 40));
            p.line(&[(5.0, 4.6), (10.0, 4.6)], acc);
            p.line(&[(5.0, 6.6), (10.0, 6.6)], acc);
        }
        FilletEdge => {
            p.line(&[(2.0, 14.0), (2.0, 8.0)], ink);
            p.line(&[(8.0, 2.0), (14.0, 2.0)], ink);
            p.fill(
                &[
                    (2.0, 14.0),
                    (2.0, 8.0),
                    (3.0, 5.0),
                    (5.0, 3.0),
                    (8.0, 2.0),
                    (14.0, 2.0),
                    (14.0, 14.0),
                ],
                soft,
            );
            p.arc(8.0, 8.0, 6.0, 90.0, 180.0, acc);
        }
        ChamferEdge => {
            p.fill(
                &[
                    (2.0, 14.0),
                    (2.0, 8.0),
                    (8.0, 2.0),
                    (14.0, 2.0),
                    (14.0, 14.0),
                ],
                soft,
            );
            p.line(&[(2.0, 14.0), (2.0, 8.0), (8.0, 2.0), (14.0, 2.0)], ink);
            p.line(&[(2.0, 8.0), (8.0, 2.0)], acc);
        }
        Shell => {
            p.block([2.0, 6.0, 10.0, 7.0, 4.0], ink, soft);
            p.closed(&[(3.6, 5.6), (5.0, 4.1), (12.4, 4.1), (11.0, 5.6)], acc);
        }
        Draft => {
            p.line(&[(1.0, 14.0), (15.0, 14.0)], ink);
            p.fill(&[(4.0, 14.0), (6.0, 3.0), (10.0, 3.0), (12.0, 14.0)], soft);
            p.closed(&[(4.0, 14.0), (6.0, 3.0), (10.0, 3.0), (12.0, 14.0)], acc);
        }
        Thread => {
            p.rect(5.0, 2.0, 11.0, 14.0, ink);
            for i in 0..5 {
                let y = 3.5 + i as f32 * 2.3;
                p.line(&[(5.0, y + 1.2), (11.0, y)], acc);
            }
        }
        Combine => {
            p.circle(6.0, 8.0, 4.5, acc);
            p.circle(10.0, 8.0, 4.5, ink);
        }
        SplitBody => {
            p.block([2.0, 7.0, 10.0, 6.0, 4.0], ink, tint(ink, 40));
            p.dashed((8.0, 1.0), (7.0, 15.0), warn);
        }
        WorkPlane => {
            p.fill(
                &[(1.0, 11.0), (6.0, 5.0), (15.0, 5.0), (10.0, 11.0)],
                tint(hot, 60),
            );
            p.closed(&[(1.0, 11.0), (6.0, 5.0), (15.0, 5.0), (10.0, 11.0)], hot);
        }
        WorkAxis => {
            p.line(&[(2.0, 14.0), (14.0, 2.0)], hot);
            p.disc(8.0, 8.0, 1.2, hot);
        }
        WorkPoint => {
            p.disc(8.0, 8.0, 2.4, hot);
            p.circle(8.0, 8.0, 4.5, ink);
        }
        Ucs => {
            p.line(&[(4.0, 12.0), (14.0, 12.0)], warn);
            p.line(&[(4.0, 12.0), (4.0, 2.0)], ok);
            p.line(&[(4.0, 12.0), (0.5, 15.5)], acc);
        }
        Box => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, soft);
        }
        Cylinder | Sphere | Torus => {
            // An ellipse around (x, y) with half axes a, b.
            let ellipse = |x: f32, y: f32, a: f32, b: f32| -> Vec<(f32, f32)> {
                (0..24)
                    .map(|k| {
                        let t = k as f32 / 24.0 * std::f32::consts::TAU;
                        (x + a * t.cos(), y + b * t.sin())
                    })
                    .collect()
            };
            match icon {
                Cylinder => {
                    p.fill(&[(3.0, 4.0), (13.0, 4.0), (13.0, 12.0), (3.0, 12.0)], soft);
                    p.line(&[(3.0, 4.0), (3.0, 12.0)], ink);
                    p.line(&[(13.0, 4.0), (13.0, 12.0)], ink);
                    p.closed(&ellipse(8.0, 4.0, 5.0, 2.0), acc);
                    p.line(&ellipse(8.0, 12.0, 5.0, 2.0)[..13], ink);
                }
                Sphere => {
                    p.fill(&ellipse(8.0, 8.0, 6.0, 6.0), soft);
                    p.circle(8.0, 8.0, 6.0, ink);
                    p.closed(&ellipse(8.0, 8.0, 6.0, 2.0), acc);
                }
                _ => {
                    p.fill(&ellipse(8.0, 8.0, 7.0, 4.0), soft);
                    p.closed(&ellipse(8.0, 8.0, 7.0, 4.0), ink);
                    p.closed(&ellipse(8.0, 7.5, 2.5, 1.2), acc);
                }
            }
        }
        Measure => {
            p.closed(&[(1.0, 10.0), (11.0, 2.0), (15.0, 6.0), (5.0, 14.0)], ink);
            for i in 0..5 {
                let t = 0.15 + i as f32 * 0.17;
                let (x, y) = (1.0 + 10.0 * t, 10.0 - 8.0 * t);
                p.line(&[(x, y), (x + 1.5, y + 1.8)], acc);
            }
        }
        Mass => {
            p.fill(&[(3.0, 14.0), (5.0, 6.0), (11.0, 6.0), (13.0, 14.0)], soft);
            p.closed(&[(3.0, 14.0), (5.0, 6.0), (11.0, 6.0), (13.0, 14.0)], acc);
            p.circle(8.0, 4.0, 2.0, ink);
        }
        Validate => {
            p.block([2.0, 7.0, 8.0, 6.0, 4.0], ink, tint(ink, 40));
            p.line(&[(9.0, 11.0), (11.0, 13.5), (15.0, 8.0)], ok);
        }
        Interference => {
            p.rect(2.0, 2.0, 10.0, 10.0, ink);
            p.rect(6.0, 6.0, 14.0, 14.0, ink);
            p.fill(&[(6.0, 6.0), (10.0, 6.0), (10.0, 10.0), (6.0, 10.0)], warn);
        }
        Curvature => {
            p.arc(8.0, 16.0, 11.0, 30.0, 150.0, acc);
            for i in 0..5 {
                let a = (45.0 + i as f32 * 22.5f32).to_radians();
                let (x, y) = (8.0 + 11.0 * a.cos(), 16.0 - 11.0 * a.sin());
                p.line(&[(x, y), (x + 3.0 * a.cos(), y - 3.0 * a.sin())], hot);
            }
        }
        Options => {
            for (y, x) in [(4.0, 10.0), (8.0, 5.0), (12.0, 9.0)] {
                p.line(&[(2.0, y), (14.0, y)], ink);
                p.disc(x, y, 1.6, acc);
            }
        }
        Settings => {
            p.rect(3.0, 2.0, 13.0, 14.0, ink);
            for y in [5.0, 8.0, 11.0] {
                p.line(&[(5.0, y), (11.0, y)], acc);
            }
        }
        Parameters => {
            p.text(8.0, 8.0, "fx", 10.0, acc);
        }
        Rules => {
            p.rect(2.0, 2.0, 14.0, 14.0, ink);
            p.text(8.0, 8.0, "{ }", 7.0, acc);
        }
        Assistant => {
            p.circle(8.0, 7.0, 5.0, acc);
            p.fill(&[(5.0, 11.0), (4.0, 15.0), (8.0, 12.0)], acc);
            p.disc(6.0, 7.0, 0.9, hot);
            p.disc(10.0, 7.0, 0.9, hot);
        }
        AiConnector => {
            // the agent (a bubble) joined by a cable to a plug
            p.circle(11.0, 5.5, 4.0, acc);
            p.disc(9.6, 5.5, 0.8, hot);
            p.disc(12.4, 5.5, 0.8, hot);
            p.line(&[(8.2, 8.6), (5.5, 11.0)], ink);
            p.rect(2.0, 11.0, 7.0, 14.5, ink);
            p.line(&[(3.4, 14.5), (3.4, 16.0)], ink);
            p.line(&[(5.6, 14.5), (5.6, 16.0)], ink);
        }
        Rebuild => {
            p.rect(5.5, 5.5, 10.5, 10.5, ink);
            p.arc(8.0, 8.0, 6.5, 20.0, 160.0, acc);
            p.head((2.4, 6.0), (0.0, 1.0), acc);
            p.arc(8.0, 8.0, 6.5, 200.0, 340.0, acc);
            p.head((13.6, 10.0), (0.0, -1.0), acc);
        }
        UpdateSheets => {
            p.rect(1.5, 4.5, 10.0, 15.0, ink);
            p.line(
                &[
                    (3.5, 4.5),
                    (3.5, 2.5),
                    (12.0, 2.5),
                    (12.0, 13.0),
                    (10.0, 13.0),
                ],
                ink,
            );
            p.arc(11.0, 11.0, 4.0, 200.0, 340.0, acc);
            p.head((14.8, 12.0), (0.0, -1.0), acc);
            p.line(&[(3.5, 8.0), (7.5, 8.0)], hot);
        }
        Undo => {
            p.arc(9.0, 9.0, 4.5, -90.0, 180.0, acc);
            p.head((4.5, 10.5), (0.0, 1.0), acc);
        }
        Redo => {
            p.arc(7.0, 9.0, 4.5, 0.0, 270.0, acc);
            p.head((11.5, 10.5), (0.0, 1.0), acc);
        }
        Home => {
            p.closed(&[(2.0, 8.0), (8.0, 2.5), (14.0, 8.0)], acc);
            p.rect(4.0, 8.0, 12.0, 14.0, ink);
        }
        LookAt => {
            p.closed(
                &[
                    (1.0, 8.0),
                    (5.0, 4.0),
                    (11.0, 4.0),
                    (15.0, 8.0),
                    (11.0, 12.0),
                    (5.0, 12.0),
                ],
                ink,
            );
            p.circle(8.0, 8.0, 2.6, acc);
            p.disc(8.0, 8.0, 1.0, acc);
        }
        ViewFront | ViewTop | ViewRight => {
            p.block([3.0, 6.0, 8.0, 8.0, 4.0], ink, Color32::TRANSPARENT);
            let face: [(f32, f32); 4] = match icon {
                ViewFront => [(3.0, 6.0), (11.0, 6.0), (11.0, 14.0), (3.0, 14.0)],
                ViewTop => [(3.0, 6.0), (6.2, 4.0), (14.2, 4.0), (11.0, 6.0)],
                _ => [(11.0, 6.0), (14.2, 4.0), (14.2, 12.0), (11.0, 14.0)],
            };
            p.fill(&face, tint(acc, 150));
        }
        VisualStyle => {
            p.circle(8.0, 8.0, 6.0, ink);
            p.fill(
                &[
                    (8.0, 2.0),
                    (12.2, 3.8),
                    (14.0, 8.0),
                    (12.2, 12.2),
                    (8.0, 14.0),
                ],
                soft,
            );
        }
        Material => {
            p.disc(8.0, 8.0, 6.0, tint(ink, 60));
            p.circle(8.0, 8.0, 6.0, ink);
            p.arc(8.0, 13.0, 6.5, 40.0, 140.0, acc);
            p.disc(6.0, 5.5, 1.2, ink);
        }
        Appearance => {
            p.circle(8.0, 8.0, 6.0, ink);
            p.disc(5.5, 6.0, 1.7, warn);
            p.disc(10.5, 6.0, 1.7, acc);
            p.disc(8.0, 10.8, 1.7, ok);
        }
        AdjustLook => {
            p.fill(&[(2.0, 10.0), (9.0, 13.0), (14.0, 10.0), (7.0, 7.0)], soft);
            p.closed(&[(2.0, 10.0), (9.0, 13.0), (14.0, 10.0), (7.0, 7.0)], ink);
            p.line(&[(9.0, 9.0), (13.5, 1.5)], hot);
            p.disc(9.0, 9.0, 1.4, acc);
        }
        ClearLook => {
            p.circle(7.0, 8.0, 5.5, ink);
            p.disc(5.0, 6.5, 1.4, acc);
            p.line(&[(10.0, 10.0), (15.0, 15.0)], warn);
            p.line(&[(15.0, 10.0), (10.0, 15.0)], warn);
        }
        Styles => {
            p.rect(5.0, 2.0, 14.0, 11.0, ink);
            p.fill(&[(2.0, 5.0), (11.0, 5.0), (11.0, 14.0), (2.0, 14.0)], soft);
            p.rect(2.0, 5.0, 11.0, 14.0, acc);
            p.line(&[(4.0, 9.0), (9.0, 9.0)], acc);
        }
        Purge => {
            p.line(&[(3.0, 4.0), (13.0, 4.0)], ink);
            p.line(&[(6.5, 4.0), (6.5, 2.5), (9.5, 2.5), (9.5, 4.0)], ink);
            p.closed(&[(4.0, 5.0), (12.0, 5.0), (11.0, 14.0), (5.0, 14.0)], ink);
            p.line(&[(8.0, 7.0), (8.0, 12.0)], warn);
        }
        Section => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, Color32::TRANSPARENT);
            p.fill(
                &[(6.5, 6.0), (10.5, 3.5), (10.5, 11.5), (6.5, 14.0)],
                tint(warn, 140),
            );
        }
        Ortho => {
            p.rect(3.0, 3.0, 13.0, 13.0, ink);
            p.line(&[(3.0, 8.0), (13.0, 8.0)], acc);
            p.line(&[(8.0, 3.0), (8.0, 13.0)], acc);
        }
        Part => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, soft);
        }
        Origin => {
            p.line(&[(4.0, 12.0), (14.0, 12.0)], warn);
            p.line(&[(4.0, 12.0), (4.0, 2.0)], ok);
            p.line(&[(4.0, 12.0), (1.0, 15.0)], acc);
        }
        Sketch => {
            p.closed(&[(1.0, 12.0), (5.0, 4.0), (15.0, 4.0), (11.0, 12.0)], ink);
            p.line(&[(4.5, 10.0), (11.5, 6.0)], acc);
            p.circle(10.0, 9.0, 1.6, acc);
        }
        Project => {
            p.rect(2.0, 3.0, 14.0, 13.0, ink);
            p.block([4.0, 8.0, 5.0, 3.5, 3.0], acc, soft);
        }
        ProjectGeometry => {
            // A block above the sketch plane, its outline dropped onto it.
            let plane = [(0.8, 14.8), (4.6, 10.6), (15.2, 10.6), (11.4, 14.8)];
            p.fill(&plane, soft);
            p.closed(&plane, acc);
            p.block([4.6, 3.6, 5.4, 3.2, 3.0], ink, tint(ink, 40));
            for (a, b) in [((4.6, 6.8), (4.6, 12.6)), ((10.0, 6.8), (10.0, 12.6))] {
                p.dashed(a, b, ink);
            }
            p.closed(&[(3.6, 13.3), (5.8, 11.6), (11.2, 11.6), (9.0, 13.3)], hot);
        }
        ProjectCutEdges => {
            // A block cut by the sketch plane: the section in colour.
            p.block([2.5, 5.5, 8.0, 8.5, 5.0], ink, tint(ink, 40));
            let cut = [(2.5, 9.8), (10.5, 9.8), (14.5, 7.3), (6.5, 7.3)];
            p.fill(&cut, tint(hot, 110));
            p.closed(&cut, hot);
            p.line(&[(0.6, 11.0), (2.5, 9.8)], acc);
            p.line(&[(14.5, 7.3), (15.6, 6.6)], acc);
        }
        ProjectFlatPattern => {
            // A folded sheet above, its flat pattern below.
            p.line(&[(3.0, 1.2), (3.0, 4.6), (13.0, 4.6)], ink);
            p.arc(4.4, 3.2, 1.4, 180.0, 270.0, ink);
            p.line(&[(8.0, 5.6), (8.0, 7.6)], acc);
            p.head((8.0, 9.0), (0.0, 1.0), acc);
            let flat = [(1.2, 9.6), (14.8, 9.6), (14.8, 14.8), (1.2, 14.8)];
            p.fill(&flat, tint(hot, 60));
            p.closed(&flat, hot);
            p.dashed((1.2, 11.8), (14.8, 11.8), acc);
        }
        SheetMetal => {
            p.line(&[(2.0, 4.0), (2.0, 13.0), (12.0, 13.0)], ink);
            p.line(&[(4.0, 4.0), (4.0, 11.0), (12.0, 11.0)], acc);
            p.arc(4.0, 11.0, 2.0, 90.0, 180.0, hot);
        }
        SmFace => {
            let plate = [(1.5, 10.0), (6.0, 5.0), (14.5, 5.0), (10.0, 10.0)];
            p.fill(&plate, soft);
            p.closed(&plate, acc);
            p.line(&[(1.5, 10.0), (1.5, 11.5), (10.0, 11.5), (10.0, 10.0)], ink);
            p.line(&[(10.0, 11.5), (14.5, 6.5), (14.5, 5.0)], ink);
        }
        SmFlange => {
            p.line(&[(1.5, 13.5), (9.0, 13.5)], ink);
            p.line(&[(1.5, 11.5), (9.0, 11.5)], ink);
            p.arc(9.0, 9.5, 4.0, -90.0, 0.0, acc);
            p.arc(9.0, 9.5, 2.0, -90.0, 0.0, acc);
            p.line(&[(13.0, 9.5), (13.0, 2.0), (11.0, 2.0), (11.0, 9.5)], acc);
            p.head((13.0, 1.5), (0.0, -1.0), hot);
        }
        SmFlatPattern => {
            p.closed(
                &[
                    (5.0, 1.5),
                    (11.0, 1.5),
                    (11.0, 5.0),
                    (14.5, 5.0),
                    (14.5, 11.0),
                    (11.0, 11.0),
                    (11.0, 14.5),
                    (5.0, 14.5),
                    (5.0, 11.0),
                    (1.5, 11.0),
                    (1.5, 5.0),
                    (5.0, 5.0),
                ],
                ink,
            );
            p.dashed((5.0, 5.0), (11.0, 5.0), hot);
            p.dashed((5.0, 11.0), (11.0, 11.0), hot);
            p.dashed((5.0, 5.0), (5.0, 11.0), acc);
            p.dashed((11.0, 5.0), (11.0, 11.0), acc);
        }
        SmContour => {
            p.line(&[(1.5, 13.0), (5.5, 13.0)], ink);
            p.arc(5.5, 11.0, 2.0, -90.0, 0.0, acc);
            p.line(&[(7.5, 11.0), (7.5, 6.0)], ink);
            p.arc(9.5, 6.0, 2.0, 90.0, 180.0, acc);
            p.line(&[(9.5, 4.0), (14.5, 4.0)], ink);
            p.disc(1.5, 13.0, 1.0, hot);
            p.disc(14.5, 4.0, 1.0, hot);
        }
        SmHem => {
            p.line(&[(1.5, 12.0), (11.0, 12.0)], ink);
            p.arc(11.0, 9.5, 2.5, -90.0, 90.0, acc);
            p.line(&[(11.0, 7.0), (5.0, 7.0)], acc);
            p.line(&[(1.5, 14.0), (11.0, 14.0)], tint(ink, 120));
        }
        SmFold => {
            p.closed(&[(1.5, 13.0), (8.0, 13.0), (8.0, 9.0), (1.5, 9.0)], ink);
            p.closed(&[(8.0, 13.0), (13.5, 7.0), (13.5, 3.0), (8.0, 9.0)], acc);
            p.dashed((8.0, 14.5), (8.0, 7.5), hot);
        }
        SmBend => {
            p.line(&[(1.5, 4.0), (8.0, 4.0)], ink);
            p.line(&[(8.0, 12.0), (14.5, 12.0)], ink);
            p.line(&[(8.0, 4.0), (10.0, 4.5), (11.5, 6.0), (12.0, 8.0)], acc);
            p.line(&[(12.0, 8.0), (12.0, 10.0)], acc);
            p.arc(10.0, 10.0, 2.0, -90.0, 0.0, acc);
            p.disc(8.0, 4.0, 1.0, hot);
            p.disc(8.0, 12.0, 1.0, hot);
        }
        SmContourRoll => {
            p.arc(8.0, 9.0, 6.0, 0.0, 180.0, acc);
            p.arc(8.0, 9.0, 4.5, 0.0, 180.0, ink);
            p.dashed((8.0, 15.0), (8.0, 1.5), hot);
        }
        SmLoftedFlange => {
            p.rect(4.0, 1.5, 12.0, 5.5, ink);
            p.circle(8.0, 12.0, 3.0, acc);
            p.line(&[(4.0, 5.5), (5.0, 12.0)], tint(acc, 160));
            p.line(&[(12.0, 5.5), (11.0, 12.0)], tint(acc, 160));
        }
        SmRip => {
            p.block([2.5, 6.0, 8.0, 7.5, 4.0], ink, soft);
            p.line(&[(10.5, 6.0), (10.5, 13.5)], hot);
            p.line(&[(11.3, 5.6), (11.3, 13.0)], hot);
        }
        SmCut => {
            let plate = [(1.5, 11.0), (5.5, 5.0), (14.5, 5.0), (10.5, 11.0)];
            p.fill(&plate, soft);
            p.closed(&plate, ink);
            p.closed(&[(5.5, 9.5), (7.5, 6.5), (10.5, 6.5), (8.5, 9.5)], hot);
        }
        SmCornerSeam => {
            p.line(&[(2.0, 2.0), (2.0, 14.0), (8.5, 14.0)], ink);
            p.line(&[(4.0, 2.0), (4.0, 12.0)], acc);
            p.line(&[(9.5, 12.0), (14.0, 12.0)], acc);
            p.line(&[(9.5, 14.0), (14.0, 14.0)], ink);
            p.line(&[(4.0, 12.0), (8.5, 12.0)], acc);
            p.line(&[(8.5, 11.0), (9.5, 15.0)], hot);
        }
        SmCornerRound => {
            p.line(&[(2.0, 14.0), (2.0, 2.0), (8.0, 2.0)], ink);
            p.arc(8.0, 8.0, 6.0, 0.0, 90.0, hot);
            p.line(&[(14.0, 8.0), (14.0, 14.0)], ink);
        }
        SmCornerChamfer => {
            p.line(&[(2.0, 14.0), (2.0, 2.0), (8.0, 2.0)], ink);
            p.line(&[(8.0, 2.0), (14.0, 8.0)], hot);
            p.line(&[(14.0, 8.0), (14.0, 14.0)], ink);
        }
        SmPunch => {
            let plate = [(1.5, 13.0), (5.0, 8.0), (14.5, 8.0), (11.0, 13.0)];
            p.fill(&plate, soft);
            p.closed(&plate, ink);
            p.line(&[(8.0, 1.5), (8.0, 8.5)], acc);
            p.head((8.0, 10.5), (0.0, 1.0), hot);
        }
        SmUnfold => {
            p.line(&[(1.5, 13.5), (14.5, 13.5)], ink);
            p.line(&[(4.0, 11.0), (4.0, 3.0)], tint(acc, 140));
            p.arc(4.0, 11.0, 7.0, 15.0, 80.0, acc);
            p.head((11.0, 9.0), (0.3, 1.0), hot);
        }
        SmRefold => {
            p.line(&[(1.5, 13.5), (8.0, 13.5)], ink);
            p.line(&[(8.0, 13.5), (8.0, 3.0)], acc);
            p.dashed((8.0, 13.5), (14.5, 13.5), tint(acc, 140));
            p.arc(8.0, 13.5, 6.0, 15.0, 75.0, hot);
            p.head((9.6, 7.7), (-0.4, -1.0), hot);
        }
        SmExportFlat => {
            p.closed(
                &[
                    (2.0, 4.0),
                    (8.0, 4.0),
                    (8.0, 7.0),
                    (10.5, 7.0),
                    (10.5, 14.0),
                    (2.0, 14.0),
                ],
                ink,
            );
            p.dashed((2.0, 7.0), (8.0, 7.0), acc);
            p.line(&[(9.0, 3.5), (14.0, 3.5)], hot);
            p.head((15.0, 3.5), (1.0, 0.0), hot);
        }
        ExportFace => {
            // The face on a block, its hole, and the flat sheet it becomes.
            p.closed(&[(1.5, 11.0), (5.5, 8.5), (10.0, 11.0), (6.0, 13.5)], acc);
            p.circle(5.8, 11.0, 1.0, acc);
            p.line(&[(1.5, 11.0), (1.5, 14.0), (6.0, 16.0), (6.0, 13.5)], ink);
            p.line(&[(6.0, 16.0), (10.0, 13.5), (10.0, 11.0)], ink);
            p.rect(9.0, 1.5, 15.0, 7.0, ink);
            p.circle(12.0, 4.2, 1.0, ink);
            p.line(&[(6.0, 8.0), (7.5, 5.5)], hot);
            p.head((8.3, 4.2), (0.5, -0.9), hot);
        }
        InsertDxf => {
            // A sheet with a drawn outline and a circle, and the arrow into the sketch below.
            p.rect(1.5, 1.5, 10.5, 9.5, ink);
            p.line(&[(3.0, 8.0), (3.0, 4.0), (6.5, 3.0), (9.0, 6.0)], acc);
            p.circle(6.0, 6.5, 1.2, acc);
            p.line(&[(12.0, 6.0), (12.0, 11.5)], hot);
            p.head((12.0, 12.8), (0.0, 1.0), hot);
            p.line(&[(2.0, 14.5), (15.0, 14.5)], ink);
        }
        SketchDoctor => {
            // A sketch outline left open at one corner, its open ends marked, and a cross.
            p.line(&[(6.5, 14.5), (1.5, 14.5), (1.5, 5.0), (5.0, 5.0)], ink);
            p.line(&[(9.0, 14.5), (11.0, 14.5), (11.0, 11.0)], ink);
            p.circle(6.5, 14.5, 0.9, hot);
            p.circle(9.0, 14.5, 0.9, hot);
            p.line(&[(12.0, 1.5), (12.0, 8.5)], acc);
            p.line(&[(8.5, 5.0), (15.5, 5.0)], acc);
        }
        DesignDoctor => {
            // A block seen at an angle, one edge red (a problem), and a cross over it.
            p.line(
                &[
                    (1.5, 8.0),
                    (6.0, 5.5),
                    (10.5, 8.0),
                    (10.5, 14.0),
                    (6.0, 15.5),
                    (1.5, 14.0),
                    (1.5, 8.0),
                ],
                ink,
            );
            p.line(&[(1.5, 8.0), (6.0, 10.0), (10.5, 8.0)], ink);
            p.line(&[(6.0, 10.0), (6.0, 15.5)], hot);
            p.line(&[(12.5, 1.0), (12.5, 7.0)], acc);
            p.line(&[(9.5, 4.0), (15.5, 4.0)], acc);
        }
        Export3mf => {
            // A part standing on the build plate, layer lines on it, the arrow out.
            p.line(&[(1.0, 14.5), (11.0, 14.5)], ink);
            p.rect(3.0, 7.0, 9.0, 14.0, acc);
            p.line(&[(3.0, 9.5), (9.0, 9.5)], ink);
            p.line(&[(3.0, 12.0), (9.0, 12.0)], ink);
            p.line(&[(10.5, 4.0), (14.5, 4.0)], hot);
            p.head((15.5, 4.0), (1.0, 0.0), hot);
        }
        ExportIges => {
            // A curved patch with a trimmed corner, and the arrow out of it.
            p.line(&[(1.5, 13.5), (3.5, 8.0), (7.0, 5.5)], acc);
            p.line(&[(7.0, 5.5), (10.0, 8.5), (9.0, 14.5)], acc);
            p.line(&[(9.0, 14.5), (5.0, 15.0), (1.5, 13.5)], acc);
            p.line(&[(3.5, 11.5), (6.5, 9.5), (8.5, 11.0)], ink);
            p.line(&[(10.5, 4.0), (14.5, 4.0)], hot);
            p.head((15.5, 4.0), (1.0, 0.0), hot);
        }
        Drawing => {
            p.rect(2.0, 2.0, 14.0, 14.0, ink);
            p.rect(4.0, 4.0, 9.0, 9.0, acc);
            p.line(&[(10.0, 12.0), (13.0, 12.0)], ink);
            p.line(&[(4.0, 12.0), (8.0, 12.0)], hot);
        }
        BaseView => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.block([4.0, 7.0, 6.0, 4.5, 3.0], acc, soft);
        }
        ProjectedView => {
            p.rect(1.5, 8.0, 7.5, 14.0, acc);
            p.rect(9.0, 2.0, 15.0, 8.0, ink);
            p.dashed((7.5, 8.0), (9.0, 8.0), hot);
            p.dashed((4.5, 8.0), (4.5, 5.0), hot);
            p.dashed((4.5, 5.0), (9.0, 5.0), hot);
        }
        AuxView => {
            p.rect(1.5, 8.0, 7.5, 14.0, ink);
            p.closed(&[(11.0, 1.5), (15.0, 5.5), (11.5, 9.0), (7.5, 5.0)], acc);
            p.line(&[(7.5, 8.0), (9.5, 7.0)], hot);
        }
        SectionView => {
            p.rect(2.5, 3.0, 13.5, 13.0, ink);
            for k in 0..4 {
                let x = 3.5 + k as f32 * 2.0;
                p.line(&[(x, 12.5), (x + 3.0, 9.0)], tint(acc, 200));
            }
            p.line(&[(1.0, 8.0), (15.0, 8.0)], hot);
            p.line(&[(1.0, 8.0), (1.0, 5.0)], hot);
            p.line(&[(15.0, 8.0), (15.0, 5.0)], hot);
        }
        DetailView => {
            p.circle(5.5, 5.5, 4.0, acc);
            p.rect(9.0, 9.0, 15.0, 15.0, ink);
            p.line(&[(8.3, 8.3), (9.0, 9.0)], hot);
            p.disc(5.5, 5.5, 1.0, hot);
        }
        BreakView => {
            p.rect(1.5, 5.0, 6.0, 11.0, ink);
            p.rect(10.0, 5.0, 14.5, 11.0, ink);
            p.line(&[(6.0, 4.0), (7.0, 6.5), (5.5, 9.5), (6.5, 12.0)], hot);
            p.line(&[(10.0, 4.0), (11.0, 6.5), (9.5, 9.5), (10.5, 12.0)], hot);
        }
        BreakOut => {
            p.rect(2.0, 2.0, 14.0, 14.0, ink);
            p.closed(
                &[
                    (5.0, 6.0),
                    (9.0, 4.5),
                    (12.0, 7.0),
                    (10.0, 11.5),
                    (5.5, 10.5),
                ],
                hot,
            );
            p.disc(8.5, 8.0, 1.2, acc);
        }
        SliceView => {
            p.rect(2.0, 3.0, 14.0, 13.0, ink);
            p.line(&[(1.0, 14.5), (15.0, 1.5)], hot);
        }
        CropView => {
            p.line(&[(4.0, 1.0), (4.0, 12.0), (15.0, 12.0)], ink);
            p.line(&[(1.0, 4.0), (12.0, 4.0), (12.0, 15.0)], acc);
        }
        DraftView => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(4.0, 11.0), (11.0, 5.0)], acc);
            p.line(&[(11.0, 5.0), (12.5, 6.5)], hot);
        }
        NewSheet => {
            p.closed(
                &[
                    (3.0, 1.5),
                    (10.0, 1.5),
                    (13.0, 4.5),
                    (13.0, 14.5),
                    (3.0, 14.5),
                ],
                ink,
            );
            p.line(&[(8.0, 6.0), (8.0, 12.0)], ok);
            p.line(&[(5.0, 9.0), (11.0, 9.0)], ok);
        }
        CenterMark => {
            p.circle(8.0, 8.0, 4.5, ink);
            p.line(&[(1.0, 8.0), (15.0, 8.0)], acc);
            p.line(&[(8.0, 1.0), (8.0, 15.0)], acc);
        }
        CenterlineMark => {
            p.circle(4.0, 8.0, 2.5, ink);
            p.circle(12.0, 8.0, 2.5, ink);
            p.dashed((0.5, 8.0), (15.5, 8.0), acc);
        }
        Balloon => {
            p.circle(10.0, 6.0, 4.5, acc);
            p.text(10.0, 6.0, "1", 6.0, ink);
            p.line(&[(6.8, 9.2), (2.0, 14.0)], ink);
            p.disc(2.0, 14.0, 1.0, ink);
        }
        PartsList => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            for y in [5.5, 8.25, 11.0] {
                p.line(&[(1.5, y), (14.5, y)], ink);
            }
            p.line(&[(5.0, 2.5), (5.0, 13.5)], acc);
        }
        HoleNote => {
            p.circle(4.5, 11.0, 3.0, ink);
            p.line(&[(6.5, 9.0), (10.0, 5.0), (15.0, 5.0)], acc);
            p.text(12.0, 3.0, "Ø", 5.0, hot);
        }
        ChamferNote => {
            // A block corner with its chamfer and the note's leader.
            p.line(&[(1.5, 15.0), (1.5, 9.0), (5.5, 5.0), (11.5, 5.0)], ink);
            p.line(&[(3.5, 7.0), (7.0, 3.0), (10.0, 1.5), (15.0, 1.5)], acc);
            p.text(8.5, 11.0, "45°", 5.0, hot);
        }
        GeneralTable => {
            // A grid of equal cells.
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(1.5, 6.0), (14.5, 6.0)], acc);
            p.line(&[(1.5, 9.75), (14.5, 9.75)], ink);
            for x in [5.8, 10.2] {
                p.line(&[(x, 2.5), (x, 13.5)], ink);
            }
        }
        RevisionTable => {
            p.rect(1.5, 6.5, 14.5, 14.5, ink);
            p.line(&[(1.5, 10.5), (14.5, 10.5)], ink);
            p.line(&[(5.0, 6.5), (5.0, 14.5)], ink);
            p.closed(&[(8.0, 0.8), (12.0, 5.6), (4.0, 5.6)], acc);
        }
        RevisionTag => {
            p.closed(&[(8.0, 1.0), (15.0, 13.0), (1.0, 13.0)], acc);
            p.text(8.0, 9.5, "A", 6.0, ink);
        }
        RevisionCloud => {
            // Scallops round a rectangle.
            for (x, y) in [
                (3.5, 4.0),
                (8.0, 3.0),
                (12.5, 4.0),
                (13.5, 8.0),
                (12.5, 12.0),
                (8.0, 13.0),
                (3.5, 12.0),
                (2.5, 8.0),
            ] {
                p.circle(x, y, 2.2, acc);
            }
            p.text(8.0, 8.0, "1", 5.0, ink);
        }
        SurfaceSymbol => {
            p.line(&[(1.5, 8.0), (4.5, 13.5), (11.0, 2.0), (15.0, 2.0)], acc);
            p.line(&[(1.0, 14.5), (15.0, 14.5)], ink);
        }
        Datum => {
            p.rect(4.5, 1.5, 11.5, 8.5, ink);
            p.text(8.0, 5.0, "A", 6.0, acc);
            p.line(&[(8.0, 8.5), (8.0, 11.5)], ink);
            p.fill(&[(5.0, 15.0), (11.0, 15.0), (8.0, 11.5)], ink);
        }
        ControlFrame => {
            p.rect(1.0, 4.5, 15.0, 11.5, ink);
            p.line(&[(5.5, 4.5), (5.5, 11.5)], ink);
            p.line(&[(11.0, 4.5), (11.0, 11.5)], ink);
            p.circle(3.25, 8.0, 1.6, acc);
        }
        FileSave => {
            p.fill(
                &[
                    (2.5, 2.5),
                    (11.5, 2.5),
                    (13.5, 4.5),
                    (13.5, 13.5),
                    (2.5, 13.5),
                ],
                soft,
            );
            p.closed(
                &[
                    (2.5, 2.5),
                    (11.5, 2.5),
                    (13.5, 4.5),
                    (13.5, 13.5),
                    (2.5, 13.5),
                ],
                acc,
            );
            p.rect(5.0, 2.5, 10.5, 6.0, ink);
            p.rect(4.5, 9.0, 11.5, 13.5, ink);
        }
        Template => {
            // The dashed sheet behind: the copy a new file starts from.
            for (a, b) in [
                ((1.5, 1.5), (9.5, 1.5)),
                ((1.5, 1.5), (1.5, 11.5)),
                ((1.5, 11.5), (4.0, 11.5)),
            ] {
                p.dashed(a, b, ink);
            }
            let sheet = [
                (4.5, 4.0),
                (11.0, 4.0),
                (14.5, 7.5),
                (14.5, 15.0),
                (4.5, 15.0),
            ];
            p.fill(&sheet, soft);
            p.closed(&sheet, acc);
            p.line(&[(11.0, 4.0), (11.0, 7.5), (14.5, 7.5)], acc);
            p.line(&[(6.5, 10.0), (12.5, 10.0)], ink);
            p.line(&[(6.5, 12.5), (12.5, 12.5)], ink);
        }
        PackAndGo => {
            // The box, its flaps closed.
            let front = [(1.5, 7.5), (10.5, 7.5), (10.5, 14.5), (1.5, 14.5)];
            p.fill(&front, soft);
            p.closed(&front, ink);
            p.line(&[(1.5, 7.5), (3.5, 4.5), (12.5, 4.5), (10.5, 7.5)], ink);
            p.line(&[(12.5, 4.5), (12.5, 8.5)], ink);
            p.line(&[(6.0, 7.5), (6.0, 10.0)], ink);
            // On its way out.
            p.line(&[(8.0, 11.5), (14.0, 11.5)], acc);
            p.head((15.0, 11.5), (1.0, 0.0), acc);
        }
        Folder => {
            p.fill(
                &[
                    (1.5, 4.0),
                    (6.0, 4.0),
                    (7.5, 5.5),
                    (14.5, 5.5),
                    (14.5, 13.0),
                    (1.5, 13.0),
                ],
                soft,
            );
            p.closed(
                &[
                    (1.5, 4.0),
                    (6.0, 4.0),
                    (7.5, 5.5),
                    (14.5, 5.5),
                    (14.5, 13.0),
                    (1.5, 13.0),
                ],
                ink,
            );
        }
        Pin => {
            p.disc(9.5, 5.5, 3.5, acc);
            p.line(&[(7.0, 8.0), (11.5, 12.5)], ink);
            p.line(&[(6.0, 10.0), (2.5, 13.5)], ink);
            p.line(&[(4.5, 6.5), (13.0, 15.0)], ink);
        }
        RotateAngle => {
            p.line(&[(3.0, 13.0), (13.5, 13.0)], ink);
            p.line(&[(3.0, 13.0), (11.0, 5.0)], ink);
            p.arc(3.0, 13.0, 7.0, 315.0, 360.0, acc);
            p.arc(8.0, 7.0, 5.5, 160.0, 330.0, hot);
            p.head((12.8, 4.6), (0.5, 0.9), hot);
        }
        Assembly => {
            p.block([1.5, 9.0, 6.0, 5.0, 3.5], ink, soft);
            p.block([8.0, 4.5, 5.0, 4.5, 3.0], acc, soft);
        }
        Place => {
            p.block([2.0, 9.5, 7.0, 5.0, 3.0], ink, soft);
            p.line(&[(12.5, 1.5), (12.5, 7.0)], hot);
            p.head((12.5, 8.0), (0.0, 1.0), hot);
        }
        FreeMove => {
            p.block([3.5, 9.5, 6.0, 4.5, 3.0], acc, soft);
            p.line(&[(8.0, 1.5), (8.0, 5.0)], hot);
            p.head((8.0, 1.0), (0.0, -1.0), hot);
            p.line(&[(11.5, 9.0), (15.0, 9.0)], hot);
            p.head((15.5, 9.0), (1.0, 0.0), hot);
        }
        FreeRotate => {
            p.block([4.5, 8.0, 5.5, 4.5, 2.5], acc, soft);
            p.arc(8.0, 8.0, 6.5, 200.0, 340.0, hot);
            p.head((14.0, 6.0), (0.4, 1.0), hot);
        }
        Ground => {
            p.disc(8.0, 4.5, 3.0, warn);
            p.line(&[(8.0, 7.5), (8.0, 12.5)], ink);
            p.line(&[(2.0, 14.0), (14.0, 14.0)], ink);
        }
        Flexible => {
            // Two links on a pin, the second turning.
            p.line(&[(2.0, 13.0), (8.0, 8.0)], ink);
            p.line(&[(8.0, 8.0), (14.0, 9.5)], acc);
            p.disc(8.0, 8.0, 1.6, ink);
            p.line(&[(12.0, 3.5), (14.5, 5.5), (14.0, 8.0)], hot);
            p.head((14.0, 8.0), (-0.2, 1.0), hot);
        }
        // Direction: the sketch plane (a line) and where the feature goes.
        DirDefault => {
            p.line(&[(1.0, 12.0), (15.0, 12.0)], ink);
            p.line(&[(8.0, 11.0), (8.0, 3.0)], acc);
            p.head((8.0, 2.0), (0.0, -1.0), acc);
        }
        DirFlipped => {
            p.line(&[(1.0, 4.0), (15.0, 4.0)], ink);
            p.line(&[(8.0, 5.0), (8.0, 13.0)], acc);
            p.head((8.0, 14.0), (0.0, 1.0), acc);
        }
        DirSymmetric => {
            p.line(&[(1.0, 8.0), (15.0, 8.0)], ink);
            p.line(&[(8.0, 7.0), (8.0, 3.0)], acc);
            p.head((8.0, 2.0), (0.0, -1.0), acc);
            p.line(&[(8.0, 9.0), (8.0, 13.0)], acc);
            p.head((8.0, 14.0), (0.0, 1.0), acc);
        }
        DirAsymmetric => {
            p.line(&[(1.0, 10.0), (15.0, 10.0)], ink);
            p.line(&[(6.0, 9.0), (6.0, 3.0)], acc);
            p.head((6.0, 2.0), (0.0, -1.0), acc);
            p.line(&[(10.0, 11.0), (10.0, 13.0)], hot);
            p.head((10.0, 14.0), (0.0, 1.0), hot);
        }
        // Operations: the body (ink) and the feature (accent / warn).
        OpJoin => {
            p.block([1.5, 8.0, 8.0, 6.0, 3.0], ink, tint(ink, 50));
            p.block([6.0, 4.0, 5.0, 4.0, 3.0], acc, soft);
        }
        OpCut => {
            p.block([1.5, 7.0, 11.0, 7.0, 3.0], ink, tint(ink, 50));
            p.closed(&[(5.0, 7.0), (9.0, 7.0), (9.0, 11.0), (5.0, 11.0)], warn);
        }
        OpIntersect => {
            p.circle(6.0, 8.0, 4.5, ink);
            p.circle(10.0, 8.0, 4.5, ink);
            p.fill(
                &[
                    (8.0, 4.4),
                    (9.6, 6.0),
                    (9.6, 10.0),
                    (8.0, 11.6),
                    (6.4, 10.0),
                    (6.4, 6.0),
                ],
                soft,
            );
            p.line(&[(8.0, 4.4), (8.0, 11.6)], acc);
        }
        OpNewSolid => {
            p.block([1.5, 9.0, 5.0, 5.0, 2.5], ink, tint(ink, 50));
            p.block([9.0, 5.0, 5.0, 5.0, 2.5], acc, soft);
        }
        OutSolid => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], acc, soft);
        }
        OutSurface => {
            p.line(&[(2.0, 12.0), (5.0, 6.0), (12.0, 6.0), (15.0, 12.0)], acc);
            p.line(&[(2.0, 12.0), (15.0, 12.0)], tint(acc, 120));
        }
        UiPanels => {
            p.fill(&[(1.5, 2.5), (14.5, 2.5), (14.5, 4.5), (1.5, 4.5)], soft);
            p.fill(&[(1.5, 4.5), (4.5, 4.5), (4.5, 13.5), (1.5, 13.5)], soft);
            p.fill(
                &[(11.5, 4.5), (14.5, 4.5), (14.5, 13.5), (11.5, 13.5)],
                soft,
            );
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(4.5, 4.5), (4.5, 13.5)], acc);
            p.line(&[(11.5, 4.5), (11.5, 13.5)], acc);
        }
        CleanScreen => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.block([5.0, 7.5, 4.5, 4.0, 2.5], acc, soft);
        }
        FullScreen => {
            p.rect(5.0, 5.0, 11.0, 11.0, ink);
            p.line(&[(2.0, 6.0), (2.0, 2.0), (6.0, 2.0)], acc);
            p.line(&[(10.0, 2.0), (14.0, 2.0), (14.0, 6.0)], acc);
            p.line(&[(14.0, 10.0), (14.0, 14.0), (10.0, 14.0)], acc);
            p.line(&[(6.0, 14.0), (2.0, 14.0), (2.0, 10.0)], acc);
        }
        // ---- visual styles and section views ----
        VsShaded => p.block([2.0, 6.0, 9.0, 8.0, 5.0], tint(acc, 200), soft),
        VsHidden => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, soft);
            p.dashed((2.0, 14.0), (6.0, 11.5), ink);
            p.dashed((6.0, 11.5), (15.0, 11.5), ink);
        }
        VsWire => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], acc, Color32::TRANSPARENT);
            p.line(&[(2.0, 14.0), (6.0, 11.5), (15.0, 11.5)], acc);
            p.line(&[(6.0, 11.5), (6.0, 3.5)], acc);
        }
        VsWireHidden => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], acc, Color32::TRANSPARENT);
            p.dashed((2.0, 14.0), (6.0, 11.5), ink);
            p.dashed((6.0, 11.5), (15.0, 11.5), ink);
            p.dashed((6.0, 11.5), (6.0, 3.5), ink);
        }
        VsWireVisible => p.block([2.0, 6.0, 9.0, 8.0, 5.0], acc, Color32::TRANSPARENT),
        VsMono => p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, tint(ink, 110)),
        SectionQuarter | SectionThreeQuarter | SectionEnd => {
            p.block([2.0, 6.0, 9.0, 8.0, 5.0], ink, Color32::TRANSPARENT);
            match icon {
                SectionQuarter => p.fill(
                    &[(6.5, 6.0), (10.5, 3.5), (10.5, 7.5), (6.5, 10.0)],
                    tint(warn, 140),
                ),
                SectionThreeQuarter => p.fill(
                    &[(2.0, 6.0), (6.5, 6.0), (6.5, 14.0), (2.0, 14.0)],
                    tint(warn, 140),
                ),
                _ => {
                    p.line(&[(9.0, 9.0), (15.0, 15.0)], warn);
                    p.line(&[(15.0, 9.0), (9.0, 15.0)], warn);
                }
            }
        }
        // ---- part commands with an interface only (spec 2.0) ----
        Decal => {
            p.rect(2.0, 3.0, 14.0, 13.0, ink);
            p.fill(&[(4.0, 11.0), (7.0, 6.0), (10.0, 11.0)], soft);
            p.closed(&[(4.0, 11.0), (7.0, 6.0), (10.0, 11.0)], acc);
            p.circle(11.5, 6.0, 1.3, acc);
        }
        Mark => {
            p.line(&[(1.5, 13.0), (14.5, 13.0)], ink);
            p.text(8.0, 7.5, "MK", 7.0, acc);
            p.line(&[(3.0, 11.0), (13.0, 11.0)], acc);
        }
        Derive => {
            p.block([1.5, 8.0, 6.0, 5.0, 3.0], ink, tint(ink, 40));
            p.block([8.5, 5.0, 5.0, 4.0, 2.5], acc, soft);
            p.dashed((7.5, 10.0), (9.0, 8.0), acc);
        }
        Import => {
            p.block([5.0, 8.0, 8.0, 5.5, 3.0], ink, tint(ink, 40));
            p.line(&[(1.0, 3.0), (6.5, 8.0)], acc);
            p.head((7.5, 9.0), (1.0, 1.0), acc);
        }
        Recognize => {
            p.block([1.5, 8.0, 9.0, 6.0, 3.5], ink, tint(ink, 40));
            p.circle(6.0, 9.6, 1.6, acc);
            p.circle(12.0, 5.0, 3.2, acc);
            p.line(&[(14.3, 7.3), (15.5, 8.6)], acc);
        }
        Unwrap => {
            p.arc(5.0, 9.0, 4.0, 90.0, 270.0, ink);
            p.line(&[(5.0, 5.0), (15.0, 5.0), (15.0, 13.0), (5.0, 13.0)], acc);
        }
        Thicken => {
            p.line(&[(2.0, 11.0), (8.0, 8.0), (14.0, 11.0)], ink);
            p.line(&[(2.0, 7.0), (8.0, 4.0), (14.0, 7.0)], acc);
            p.head((8.0, 3.0), (0.0, -1.0), acc);
        }
        DeleteFace => {
            p.block([2.0, 6.0, 9.0, 7.0, 4.0], ink, tint(ink, 40));
            p.line(&[(3.0, 7.0), (10.0, 12.0)], warn);
            p.line(&[(10.0, 7.0), (3.0, 12.0)], warn);
        }
        Direct => {
            p.block([1.5, 7.0, 8.0, 6.0, 3.0], ink, tint(ink, 40));
            p.line(&[(10.0, 6.0), (14.0, 6.0)], acc);
            p.head((15.0, 6.0), (1.0, 0.0), acc);
            p.line(&[(10.0, 6.0), (10.0, 2.5)], hot);
            p.head((10.0, 1.5), (0.0, -1.0), hot);
        }
        CopyObject => {
            p.rect(1.5, 6.0, 8.0, 13.0, ink);
            p.fill(&[(7.0, 2.0), (14.5, 2.0), (14.5, 9.0), (7.0, 9.0)], soft);
            p.rect(7.0, 2.0, 14.5, 9.0, acc);
        }
        MoveBodies => {
            p.block([1.5, 8.0, 6.0, 5.0, 3.0], ink, tint(ink, 40));
            p.line(&[(8.5, 9.0), (13.5, 4.8)], acc);
            p.head((14.5, 4.0), (1.0, -0.8), acc);
        }
        BendPart => {
            p.line(&[(1.5, 13.0), (8.0, 13.0)], ink);
            p.arc(8.0, 8.0, 5.0, -90.0, 0.0, ink);
            p.line(&[(13.0, 8.0), (13.0, 2.0)], ink);
            p.dashed((8.0, 14.5), (8.0, 1.5), acc);
        }
        SketchPattern => {
            for (x, y) in [(3.5, 12.0), (8.0, 5.0), (12.5, 11.0)] {
                p.disc(x, y, 1.0, hot);
                p.circle(x, y, 2.3, acc);
            }
            p.dashed((3.5, 12.0), (8.0, 5.0), ink);
            p.dashed((8.0, 5.0), (12.5, 11.0), ink);
        }
        Stitch => {
            p.line(&[(1.5, 4.0), (8.0, 8.0), (1.5, 13.0)], ink);
            p.line(&[(14.5, 4.0), (8.0, 8.0), (14.5, 13.0)], ink);
            for y in [5.0, 8.0, 11.0] {
                p.line(&[(6.0, y - 1.0), (10.0, y + 1.0)], acc);
            }
        }
        Sculpt => {
            p.block([2.0, 7.0, 10.0, 6.0, 3.5], ink, tint(ink, 40));
            p.arc(8.0, 16.0, 9.0, 40.0, 140.0, acc);
        }
        Patch => {
            p.closed(
                &[
                    (2.0, 9.0),
                    (6.0, 3.0),
                    (13.0, 4.0),
                    (14.0, 11.0),
                    (6.0, 13.5),
                ],
                ink,
            );
            p.fill(
                &[
                    (4.0, 9.0),
                    (7.0, 5.0),
                    (12.0, 6.0),
                    (12.0, 10.0),
                    (7.0, 12.0),
                ],
                soft,
            );
        }
        TrimSurface => {
            p.line(&[(1.5, 12.0), (9.0, 12.0), (14.5, 8.0)], ink);
            p.circle(4.0, 5.0, 1.6, acc);
            p.circle(4.0, 9.0, 1.6, acc);
            p.line(&[(5.5, 5.5), (12.0, 9.0)], acc);
            p.line(&[(5.5, 8.5), (12.0, 5.0)], acc);
        }
        ExtendSurface => {
            p.fill(
                &[(1.5, 5.0), (8.0, 5.0), (8.0, 12.0), (1.5, 12.0)],
                tint(ink, 50),
            );
            p.rect(1.5, 5.0, 8.0, 12.0, ink);
            p.dashed((8.0, 5.0), (13.0, 5.0), acc);
            p.dashed((8.0, 12.0), (13.0, 12.0), acc);
            p.line(&[(9.0, 8.5), (13.5, 8.5)], acc);
            p.head((14.5, 8.5), (1.0, 0.0), acc);
        }
        RuledSurface => {
            p.line(&[(1.5, 12.0), (14.5, 12.0)], ink);
            p.fill(&[(3.0, 12.0), (13.0, 12.0), (13.0, 4.0), (3.0, 4.0)], soft);
            for x in [4.5, 8.0, 11.5] {
                p.line(&[(x, 12.0), (x, 4.0)], acc);
            }
        }
        ReplaceFace => {
            p.block([2.0, 7.0, 9.0, 6.5, 3.0], ink, tint(ink, 40));
            p.line(&[(1.0, 4.0), (15.0, 1.5)], acc);
            p.head((6.5, 6.0), (0.0, -1.0), acc);
        }
        RepairBodies => {
            p.block([1.5, 8.0, 7.0, 5.5, 3.0], ink, tint(ink, 40));
            p.line(&[(9.0, 13.0), (13.0, 6.0)], acc);
            p.circle(13.8, 4.0, 1.8, acc);
        }
        FindErrors => {
            p.block([1.5, 8.0, 7.0, 5.5, 3.0], ink, tint(ink, 40));
            p.circle(11.0, 5.5, 3.2, acc);
            p.line(&[(13.3, 7.8), (15.3, 9.8)], acc);
            p.line(&[(11.0, 4.0), (11.0, 5.8)], warn);
            p.disc(11.0, 7.1, 0.5, warn);
        }
        FitMeshFace => {
            p.line(&[(2.0, 12.0), (6.0, 6.0), (10.0, 11.0), (14.0, 5.0)], ink);
            p.line(&[(2.0, 12.0), (10.0, 11.0)], ink);
            p.line(&[(6.0, 6.0), (14.0, 5.0)], ink);
            p.line(&[(1.0, 9.0), (15.0, 7.5)], acc);
        }
        Grill => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            for y in [5.0, 8.0, 11.0] {
                p.line(&[(4.0, y), (12.0, y)], acc);
            }
        }
        Boss => {
            p.line(&[(1.0, 13.5), (15.0, 13.5)], ink);
            p.rect(4.5, 4.0, 11.5, 13.5, ink);
            p.rect(6.5, 4.0, 9.5, 13.5, acc);
            p.line(&[(1.5, 13.5), (4.5, 8.0)], acc);
            p.line(&[(14.5, 13.5), (11.5, 8.0)], acc);
        }
        Rest => {
            p.line(&[(1.0, 12.0), (15.0, 12.0)], ink);
            p.closed(&[(3.0, 12.0), (5.0, 7.0), (11.0, 7.0), (13.0, 12.0)], acc);
        }
        SnapFit => {
            p.line(&[(3.0, 14.5), (3.0, 4.0)], ink);
            p.line(&[(6.0, 14.5), (6.0, 6.0)], ink);
            p.closed(&[(3.0, 4.0), (6.0, 6.0), (10.0, 5.0), (3.0, 1.5)], acc);
        }
        RuleFillet => {
            p.line(&[(2.0, 14.0), (2.0, 8.0)], ink);
            p.arc(8.0, 8.0, 6.0, 90.0, 180.0, acc);
            p.line(&[(8.0, 2.0), (14.0, 2.0)], ink);
            p.text(11.5, 10.5, "R", 7.0, acc);
        }
        Lip => {
            p.line(
                &[
                    (1.5, 13.0),
                    (7.0, 13.0),
                    (7.0, 7.0),
                    (10.0, 7.0),
                    (10.0, 13.0),
                    (14.5, 13.0),
                ],
                ink,
            );
            p.line(&[(1.5, 4.0), (6.0, 4.0), (6.0, 2.0)], acc);
            p.line(&[(11.0, 2.0), (11.0, 4.0), (14.5, 4.0)], acc);
        }
        FfBox | FfPlane | FfCylinder | FfSphere | FfTorus | FfQuadball | FfFace | FfConvert => {
            match icon {
                FfBox => p.rect(3.0, 4.0, 13.0, 13.0, acc),
                FfPlane => p.closed(&[(1.5, 11.0), (6.0, 6.0), (14.5, 6.0), (10.0, 11.0)], acc),
                FfCylinder => {
                    p.circle(8.0, 4.5, 5.0, acc);
                    p.line(&[(3.0, 4.5), (3.0, 12.0)], acc);
                    p.line(&[(13.0, 4.5), (13.0, 12.0)], acc);
                }
                FfSphere => p.circle(8.0, 8.0, 6.0, acc),
                FfTorus => {
                    p.circle(8.0, 8.0, 6.5, acc);
                    p.circle(8.0, 8.0, 2.5, acc);
                }
                FfQuadball => {
                    p.circle(8.0, 8.0, 6.0, acc);
                    p.line(&[(2.0, 8.0), (14.0, 8.0)], acc);
                    p.line(&[(8.0, 2.0), (8.0, 14.0)], acc);
                }
                FfFace => p.closed(&[(2.0, 12.0), (5.0, 3.0), (14.0, 5.0), (12.0, 13.0)], acc),
                _ => {
                    p.block([1.5, 8.0, 6.0, 5.0, 2.5], ink, tint(ink, 40));
                    p.circle(12.0, 6.0, 3.0, acc);
                }
            }
            p.disc(3.0, 13.5, 1.0, hot);
            p.disc(13.0, 4.0, 1.0, hot);
        }
        Zebra => {
            p.circle(8.0, 8.0, 6.5, ink);
            for y in [4.0, 7.0, 10.0, 13.0] {
                p.arc(8.0, y + 5.0, 6.0, 45.0, 135.0, acc);
            }
        }
        DraftAnalysis => {
            p.fill(
                &[(2.0, 13.0), (5.0, 3.0), (8.0, 3.0), (6.0, 13.0)],
                tint(ok, 160),
            );
            p.fill(
                &[(6.0, 13.0), (8.0, 3.0), (11.0, 3.0), (10.0, 13.0)],
                tint(warn, 160),
            );
            p.fill(
                &[(10.0, 13.0), (11.0, 3.0), (14.0, 3.0), (14.0, 13.0)],
                soft,
            );
            p.line(&[(8.0, 1.0), (8.0, 15.0)], ink);
        }
        SurfaceAnalysis => {
            p.fill(&[(2.0, 12.0), (6.0, 4.0), (8.0, 12.0)], tint(warn, 160));
            p.fill(&[(8.0, 12.0), (6.0, 4.0), (11.0, 4.0)], tint(ok, 160));
            p.fill(&[(8.0, 12.0), (11.0, 4.0), (14.0, 12.0)], soft);
            p.closed(&[(2.0, 12.0), (6.0, 4.0), (11.0, 4.0), (14.0, 12.0)], ink);
        }
        SectionAnalysis => {
            p.block([2.0, 6.0, 9.0, 7.0, 3.5], ink, tint(ink, 40));
            p.closed(&[(6.5, 3.5), (9.0, 1.5), (9.0, 11.5), (6.5, 13.5)], acc);
        }
        InsertFeatureTemplate | ExtractFeatureTemplate => {
            p.block([5.0, 7.0, 8.0, 6.0, 3.0], ink, tint(ink, 40));
            p.text(3.0, 4.5, "i", 8.0, acc);
            if icon == InsertFeatureTemplate {
                p.line(&[(9.0, 1.0), (9.0, 3.5)], acc);
                p.head((9.0, 5.0), (0.0, 1.0), acc);
            } else {
                p.line(&[(9.0, 5.0), (12.5, 2.5)], acc);
                p.head((13.5, 1.8), (1.0, -0.7), acc);
            }
        }
        CreatePartFamily => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(1.5, 6.0), (14.5, 6.0)], ink);
            p.line(&[(6.0, 2.5), (6.0, 13.5)], ink);
            p.line(&[(1.5, 9.5), (14.5, 9.5)], acc);
            p.text(3.8, 4.2, "i", 5.0, acc);
        }
        MakePart => {
            p.block([1.5, 8.0, 5.5, 5.0, 2.5], ink, tint(ink, 40));
            p.block([9.5, 4.0, 5.0, 4.5, 2.5], acc, soft);
            p.line(&[(7.5, 10.0), (10.0, 8.5)], acc);
        }
        AuthorFrameProfile => {
            // An I section with a pencil: the user's own profile.
            p.closed(
                &[
                    (2.0, 3.0),
                    (10.0, 3.0),
                    (10.0, 5.0),
                    (7.0, 5.0),
                    (7.0, 11.0),
                    (10.0, 11.0),
                    (10.0, 13.0),
                    (2.0, 13.0),
                    (2.0, 11.0),
                    (5.0, 11.0),
                    (5.0, 5.0),
                    (2.0, 5.0),
                ],
                ink,
            );
            p.line(&[(9.0, 10.0), (14.5, 4.5)], acc);
            p.line(&[(9.0, 10.0), (8.5, 11.5), (10.0, 11.0)], acc);
        }
        MakeComponents => {
            p.block([1.5, 9.0, 4.0, 4.0, 2.0], ink, tint(ink, 40));
            p.block([6.5, 9.0, 4.0, 4.0, 2.0], ink, tint(ink, 40));
            p.rect(1.0, 3.0, 15.0, 15.0, acc);
            p.text(12.5, 6.0, "A", 6.0, acc);
        }
        InsertObject => {
            p.rect(3.0, 1.5, 13.0, 14.5, ink);
            for y in [5.0, 8.0, 11.0] {
                p.line(&[(5.0, y), (11.0, y)], acc);
            }
        }
        Customize => {
            p.rect(1.5, 3.0, 14.5, 7.0, ink);
            p.line(&[(6.0, 14.5), (13.0, 7.5)], acc);
            p.line(&[(6.0, 14.5), (5.0, 15.0), (5.5, 13.5)], acc);
        }
        S3Line => {
            paint(painter, rect, Line, k);
            badge3d(p, hot);
        }
        S3Spline => {
            paint(painter, rect, SplineInterp, k);
            badge3d(p, hot);
        }
        S3Arc => {
            paint(painter, rect, ArcThree, k);
            badge3d(p, hot);
        }
        S3Helix => {
            paint(painter, rect, Coil, k);
            badge3d(p, hot);
        }
        S3Bend => {
            paint(painter, rect, Fillet2d, k);
            badge3d(p, hot);
        }
        S3AutoBend => {
            paint(painter, rect, Fillet2d, k);
            badge3d(p, hot);
            // "A": automatic.
            p.text(12.5, 4.5, "A", 6.0, acc);
        }
        S3Point => {
            paint(painter, rect, Point, k);
            badge3d(p, hot);
        }
        S3Equation => {
            paint(painter, rect, Spline, k);
            badge3d(p, hot);
        }
        S3Include => {
            paint(painter, rect, ProjectGeometry, k);
            badge3d(p, hot);
        }
        S3ProjectSurface => {
            paint(painter, rect, ProjectCutEdges, k);
            badge3d(p, hot);
        }
        S3Intersection => {
            paint(painter, rect, Split, k);
            badge3d(p, hot);
        }
        S3Silhouette => {
            paint(painter, rect, ProjectFlatPattern, k);
            badge3d(p, hot);
        }
        S3Dimension => {
            paint(painter, rect, Dimension, k);
            badge3d(p, hot);
        }
        S3Angle => {
            paint(painter, rect, ArcCenter, k);
            badge3d(p, hot);
        }
        S3Coincident => {
            paint(painter, rect, Coincident, k);
            badge3d(p, hot);
        }
        S3Parallel => {
            paint(painter, rect, Parallel, k);
            badge3d(p, hot);
        }
        S3Perpendicular => {
            paint(painter, rect, Perpendicular, k);
            badge3d(p, hot);
        }
        S3AlongAxis => {
            paint(painter, rect, Horizontal, k);
            badge3d(p, hot);
        }
        S3Equal => {
            paint(painter, rect, Equal, k);
            badge3d(p, hot);
        }
        S3Fix => {
            paint(painter, rect, Fix, k);
            badge3d(p, hot);
        }
        S3Move => {
            paint(painter, rect, Move, k);
            badge3d(p, hot);
        }
        S3Mirror => {
            paint(painter, rect, Mirror, k);
            badge3d(p, hot);
        }
        S3Finish => {
            paint(painter, rect, Finish, k);
            badge3d(p, hot);
        }
        Sketch3d => {
            p.line(&[(3.0, 12.0), (3.0, 3.0)], ink);
            p.line(&[(3.0, 12.0), (13.0, 12.0)], ink);
            p.line(&[(3.0, 12.0), (9.0, 8.0)], ink);
            p.line(&[(5.0, 5.0), (10.0, 4.0), (13.0, 9.0)], acc);
        }
        Shadows => {
            p.block([4.0, 4.0, 6.0, 5.0, 3.0], ink, tint(ink, 40));
            p.fill(
                &[(2.0, 13.0), (10.0, 13.0), (14.0, 11.0), (6.0, 11.0)],
                tint(ink, 110),
            );
        }
        Reflections => {
            p.block([4.0, 2.0, 7.0, 5.0, 2.5], ink, tint(ink, 40));
            p.line(&[(1.0, 9.0), (15.0, 9.0)], ink);
            p.rect(4.0, 10.0, 11.0, 14.0, tint(acc, 120));
        }
        GroundPlane => {
            p.block([5.0, 3.0, 6.0, 5.0, 2.5], ink, tint(ink, 40));
            p.closed(&[(1.0, 14.0), (4.0, 10.0), (15.0, 10.0), (12.0, 14.0)], acc);
            p.line(&[(6.0, 14.0), (9.0, 10.0)], acc);
        }
        RayTracing => {
            p.circle(4.0, 4.0, 2.0, hot);
            for (x, y) in [(13.0, 6.0), (12.0, 12.0), (6.0, 13.0)] {
                p.line(&[(5.5, 5.5), (x, y)], acc);
            }
        }
        CenterOfGravity => {
            p.circle(8.0, 8.0, 5.5, ink);
            p.fill(&[(8.0, 8.0), (8.0, 2.5), (13.5, 8.0)], ink);
            p.fill(&[(8.0, 8.0), (8.0, 13.5), (2.5, 8.0)], ink);
        }
        AnalysisVisibility => {
            p.arc(8.0, 12.0, 7.0, 30.0, 150.0, ink);
            p.arc(8.0, 4.0, 7.0, 210.0, 330.0, ink);
            p.circle(8.0, 8.0, 2.0, acc);
        }
        Studio => {
            p.rect(1.5, 5.0, 11.0, 12.0, ink);
            p.closed(&[(11.0, 7.0), (15.0, 5.0), (15.0, 12.0), (11.0, 10.0)], acc);
            p.circle(6.0, 8.5, 2.0, acc);
        }
        FaBegin => {
            p.line(&[(2.0, 13.0), (2.0, 4.0), (14.0, 4.0), (14.0, 13.0)], ink);
            p.line(&[(8.0, 4.0), (8.0, 12.0)], acc);
            p.head((8.0, 14.0), (0.0, 1.0), acc);
        }
        FaCreate => {
            p.line(&[(2.0, 12.0), (14.0, 12.0)], ink);
            p.circle(3.0, 12.0, 1.3, ink);
            p.circle(13.0, 12.0, 1.3, ink);
            p.line(&[(8.0, 2.5), (8.0, 8.5)], acc);
            p.line(&[(5.0, 5.5), (11.0, 5.5)], acc);
        }
        FaSimulate => {
            p.closed(&[(4.0, 2.5), (13.0, 8.0), (4.0, 13.5)], acc);
        }
        FaBeam => {
            p.rect(1.5, 5.0, 14.5, 11.0, ink);
            p.line(&[(1.5, 8.0), (14.5, 8.0)], acc);
        }
        FaNode => {
            p.line(&[(1.5, 8.0), (14.5, 8.0)], ink);
            p.circle(8.0, 8.0, 2.5, acc);
        }
        FaFixed => {
            p.line(&[(4.0, 2.0), (4.0, 14.0)], ink);
            p.line(&[(4.0, 8.0), (14.0, 8.0)], acc);
            for y in [3.5, 7.0, 10.5] {
                p.line(&[(4.0, y), (1.5, y + 2.5)], ink);
            }
        }
        FaPinned => {
            p.closed(&[(8.0, 5.0), (3.5, 12.0), (12.5, 12.0)], ink);
            p.line(&[(1.5, 5.0), (14.5, 5.0)], acc);
            p.line(&[(2.5, 14.0), (13.5, 14.0)], ink);
        }
        FaFloating => {
            p.closed(&[(8.0, 4.0), (4.0, 10.0), (12.0, 10.0)], ink);
            p.line(&[(1.5, 4.0), (14.5, 4.0)], acc);
            p.circle(5.5, 12.5, 1.5, ink);
            p.circle(10.5, 12.5, 1.5, ink);
        }
        FaCustom => {
            p.line(&[(1.5, 6.0), (14.5, 6.0)], acc);
            p.circle(8.0, 11.0, 3.0, ink);
            p.line(&[(8.0, 6.0), (8.0, 8.0)], ink);
        }
        FaForce => {
            p.line(&[(1.5, 13.0), (14.5, 13.0)], ink);
            p.line(&[(8.0, 2.0), (8.0, 9.5)], warn);
            p.head((8.0, 11.5), (0.0, 1.0), warn);
        }
        FaContinuous => {
            p.line(&[(1.5, 13.0), (14.5, 13.0)], ink);
            p.line(&[(2.5, 3.0), (13.5, 3.0)], warn);
            for x in [3.0, 8.0, 13.0] {
                p.line(&[(x, 3.0), (x, 9.0)], warn);
                p.head((x, 11.0), (0.0, 1.0), warn);
            }
        }
        FaMoment => {
            p.arc(8.0, 8.0, 5.5, 20.0, 300.0, warn);
            p.circle(8.0, 8.0, 1.5, ink);
        }
        FaAxial => {
            p.line(&[(1.5, 8.0), (14.5, 8.0)], ink);
            p.arc(8.0, 8.0, 4.5, 30.0, 330.0, warn);
        }
        FaBending => {
            p.arc(8.0, 15.0, 11.0, 215.0, 325.0, ink);
            p.arc(8.0, 8.0, 3.0, 20.0, 300.0, warn);
        }
        FaGravity => {
            p.circle(8.0, 4.0, 2.5, ink);
            p.line(&[(8.0, 7.0), (8.0, 12.0)], warn);
            p.head((8.0, 14.0), (0.0, 1.0), warn);
        }
        FaRelease => {
            p.line(&[(1.5, 8.0), (6.0, 8.0)], ink);
            p.line(&[(10.0, 8.0), (14.5, 8.0)], ink);
            p.circle(8.0, 8.0, 2.2, acc);
        }
        FaLink => {
            p.circle(3.5, 12.0, 1.8, ink);
            p.circle(12.5, 4.0, 1.8, ink);
            p.line(&[(4.8, 10.8), (11.2, 5.2)], acc);
        }
        FaDetail => {
            p.line(&[(2.0, 2.0), (2.0, 14.0), (14.0, 14.0)], ink);
            p.line(&[(3.0, 12.0), (7.0, 5.0), (10.0, 9.0), (13.5, 3.5)], acc);
        }
        FaAnimate => {
            p.arc(8.0, 8.0, 5.5, 40.0, 320.0, ink);
            p.closed(&[(6.5, 5.5), (11.0, 8.0), (6.5, 10.5)], acc);
        }
        FaFinish => {
            p.closed(&[(2.5, 8.5), (6.5, 12.5), (13.5, 3.5)], acc);
        }
        FaMaterial => {
            p.rect(1.5, 9.0, 14.5, 13.0, ink);
            p.fill(&[(4.0, 2.5), (12.0, 2.5), (12.0, 7.0), (4.0, 7.0)], acc);
        }
        FaSettings => {
            p.line(&[(1.5, 13.0), (14.5, 13.0)], ink);
            p.circle(8.0, 6.5, 3.0, acc);
            for (x, y) in [(8.0, 1.5), (8.0, 11.5), (3.0, 6.5), (13.0, 6.5)] {
                p.line(
                    &[(8.0 + (x - 8.0) * 0.6, 6.5 + (y - 6.5) * 0.6), (x, y)],
                    acc,
                );
            }
        }
        FaDiagram => {
            p.line(&[(1.5, 12.0), (14.5, 12.0)], ink);
            p.closed(&[(1.5, 12.0), (8.0, 3.0), (14.5, 12.0)], warn);
            for x in [4.5, 8.0, 11.5] {
                p.line(&[(x, 12.0), (x, if x == 8.0 { 3.5 } else { 7.5 })], warn);
            }
        }
        FaColorBar => {
            p.fill(&[(5.0, 1.5), (11.0, 1.5), (11.0, 5.5), (5.0, 5.5)], warn);
            p.fill(&[(5.0, 5.5), (11.0, 5.5), (11.0, 10.0), (5.0, 10.0)], ok);
            p.fill(&[(5.0, 10.0), (11.0, 10.0), (11.0, 14.5), (5.0, 14.5)], acc);
            p.rect(5.0, 1.5, 11.0, 14.5, ink);
        }
        FaReport => {
            p.rect(3.0, 1.5, 13.0, 14.5, ink);
            p.line(&[(5.0, 4.5), (11.0, 4.5)], ink);
            p.line(&[(5.0, 11.5), (7.0, 8.0), (9.0, 10.0), (11.0, 6.5)], acc);
        }
        FaStale => {
            p.fill(&[(10.0, 1.0), (3.5, 9.0), (8.5, 9.0)], warn);
            p.fill(&[(7.5, 7.0), (12.5, 7.0), (6.0, 15.0)], warn);
        }
        StressAnalysis => {
            p.rect(1.0, 9.0, 15.0, 12.0, ink);
            p.line(&[(10.0, 2.0), (10.0, 7.0)], warn);
            p.head((10.0, 8.5), (0.0, 1.0), warn);
        }
        ShapeGenerator => {
            p.closed(
                &[
                    (1.5, 13.0),
                    (14.5, 13.0),
                    (14.5, 3.0),
                    (11.0, 3.0),
                    (11.0, 9.5),
                    (5.0, 9.5),
                ],
                ink,
            );
            p.circle(8.0, 11.0, 1.2, acc);
            p.circle(12.5, 6.5, 1.2, acc);
        }
        Print3d => {
            p.line(&[(1.5, 14.0), (14.5, 14.0)], ink);
            p.rect(4.0, 9.5, 12.0, 14.0, acc);
            p.fill(&[(6.5, 2.0), (9.5, 2.0), (8.0, 6.5)], ink);
        }
        BimContent => {
            p.closed(
                &[
                    (2.0, 14.0),
                    (2.0, 6.0),
                    (8.0, 2.0),
                    (14.0, 6.0),
                    (14.0, 14.0),
                ],
                ink,
            );
            p.rect(6.0, 9.0, 10.0, 14.0, acc);
        }
        ResetLayout => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(1.5, 4.5), (14.5, 4.5)], ink);
            p.arc(8.0, 9.0, 3.2, -60.0, 200.0, acc);
            p.head((5.0, 10.1), (0.34, 0.94), acc);
        }
        DocNewPart | DocNewAssembly | DocNewDrawing | DocNewPresentation => {
            sheet(p, ink);
            match icon {
                DocNewPart => p.block([4.0, 8.0, 5.0, 3.5, 2.5], acc, soft),
                DocNewAssembly => {
                    p.block([3.5, 9.5, 3.5, 3.0, 2.0], acc, soft);
                    p.block([6.5, 6.5, 3.5, 3.0, 2.0], ink, tint(ink, 50));
                }
                DocNewDrawing => {
                    p.rect(4.0, 6.0, 10.0, 12.0, acc);
                    p.line(&[(7.0, 10.5), (10.0, 10.5)], ink);
                }
                _ => {
                    p.block([4.0, 9.0, 3.5, 3.0, 2.0], acc, soft);
                    p.dashed((8.5, 9.0), (11.0, 6.0), acc);
                }
            }
            plus(p, hot);
        }
        DocInsert => {
            sheet(p, ink);
            p.line(&[(0.5, 9.0), (8.0, 9.0)], acc);
            p.head((8.0, 9.0), (1.0, 0.0), acc);
        }
        DocLink => {
            sheet(p, ink);
            p.closed(&[(4.0, 7.0), (8.0, 7.0), (8.0, 10.0), (4.0, 10.0)], acc);
            p.closed(&[(7.0, 9.0), (11.0, 9.0), (11.0, 12.0), (7.0, 12.0)], hot);
        }
        DocDuplicate => {
            p.closed(
                &[(1.5, 3.5), (7.0, 3.5), (9.5, 6.0), (9.5, 14.0), (1.5, 14.0)],
                ink,
            );
            p.fill(
                &[
                    (6.0, 1.5),
                    (11.5, 1.5),
                    (14.5, 4.5),
                    (14.5, 12.0),
                    (6.0, 12.0),
                ],
                soft,
            );
            p.closed(
                &[
                    (6.0, 1.5),
                    (11.5, 1.5),
                    (14.5, 4.5),
                    (14.5, 12.0),
                    (6.0, 12.0),
                ],
                acc,
            );
        }
        DocRename => {
            sheet(p, ink);
            p.line(&[(4.0, 9.0), (8.5, 9.0)], acc);
            p.line(&[(10.0, 6.5), (10.0, 11.5)], hot);
        }
        DocDelete => {
            sheet(p, ink);
            p.line(&[(5.0, 7.0), (11.0, 13.0)], warn);
            p.line(&[(11.0, 7.0), (5.0, 13.0)], warn);
        }
        Documents => {
            for (k, c) in [(0.0, ink), (4.0, acc), (8.0, ink)] {
                p.rect(1.5, 2.0 + k, 4.5, 4.5 + k, c);
                p.line(&[(6.5, 3.2 + k), (14.5, 3.2 + k)], c);
            }
        }
        DocExtract => {
            sheet(p, ink);
            p.line(&[(6.0, 9.0), (15.0, 9.0)], acc);
            p.head((15.0, 9.0), (1.0, 0.0), acc);
        }
        DocEmbed => {
            sheet(p, ink);
            p.block([4.5, 8.5, 4.0, 3.0, 2.0], acc, soft);
            p.line(&[(1.0, 4.0), (4.5, 7.0)], ok);
            p.head((4.5, 7.0), (0.76, 0.65), ok);
        }
        DocPack | DocUnpack => {
            p.fill(&[(2.0, 8.0), (14.0, 8.0), (14.0, 14.5), (2.0, 14.5)], soft);
            p.rect(2.0, 8.0, 14.0, 14.5, ink);
            if icon == DocPack {
                p.line(&[(8.0, 1.0), (8.0, 7.0)], acc);
                p.head((8.0, 7.0), (0.0, 1.0), acc);
            } else {
                p.line(&[(8.0, 7.0), (8.0, 1.0)], acc);
                p.head((8.0, 1.0), (0.0, -1.0), acc);
            }
        }
        // ---- assembly commands with an interface only (spec 3.0) ----
        Connection => {
            // A pin over the ring it lands on.
            p.rect(6.0, 1.5, 10.0, 8.0, k.ink);
            p.line(&[(2.0, 11.0), (14.0, 11.0)], k.ink);
            p.line(&[(2.0, 14.0), (14.0, 14.0)], k.ink);
            p.line(&[(6.0, 11.0), (6.0, 14.0)], k.accent);
            p.line(&[(10.0, 11.0), (10.0, 14.0)], k.accent);
            p.line(&[(8.0, 8.5), (8.0, 10.5)], k.accent);
        }
        ChangeSize => {
            // A small bolt beside a large one.
            p.rect(1.5, 6.5, 6.0, 8.5, k.ink);
            p.rect(2.8, 8.5, 4.7, 14.0, k.ink);
            p.rect(7.5, 1.5, 14.5, 4.5, k.ink);
            p.rect(9.5, 4.5, 12.5, 14.0, k.ink);
            p.line(&[(5.0, 3.5), (7.0, 2.5)], k.accent);
        }
        PlaceFromLibrary => {
            p.line(&[(1.5, 14.0), (14.5, 14.0)], ink);
            p.rect(3.0, 2.0, 7.0, 5.0, acc);
            p.line(&[(5.0, 5.0), (5.0, 12.5)], acc);
            p.rect(10.0, 6.0, 14.0, 12.0, ink);
            p.head((9.0, 9.0), (-1.0, 0.0), hot);
        }
        PlaceImported => {
            p.block([6.0, 8.5, 7.0, 5.0, 2.5], ink, soft);
            p.text(4.5, 4.0, "STP", 5.0, acc);
            p.head((7.5, 8.0), (0.7, 1.0), hot);
        }
        AsmCreate => {
            p.block([1.5, 9.0, 6.0, 5.0, 2.5], ink, tint(ink, 40));
            p.block([8.0, 6.0, 5.0, 4.0, 2.0], acc, soft);
            p.line(&[(12.0, 1.0), (12.0, 5.0)], hot);
            p.line(&[(10.0, 3.0), (14.0, 3.0)], hot);
        }
        AsmPattern => {
            for x in [1.0, 6.0, 11.0] {
                p.block([x, 9.0, 3.5, 3.5, 1.5], acc, soft);
            }
            p.dashed((1.0, 4.0), (15.0, 4.0), ink);
        }
        AsmMirror => {
            p.dashed((8.0, 1.0), (8.0, 15.0), ink);
            p.block([1.0, 7.0, 4.5, 5.0, 2.0], acc, soft);
            p.block([10.0, 7.0, 4.5, 5.0, 2.0], ink, tint(ink, 40));
        }
        AsmCopy => {
            p.block([1.0, 8.0, 5.0, 5.0, 2.0], ink, tint(ink, 40));
            p.block([7.5, 8.0, 5.0, 5.0, 2.0], acc, soft);
            p.line(&[(12.5, 1.0), (12.5, 5.0)], hot);
            p.line(&[(10.5, 3.0), (14.5, 3.0)], hot);
        }
        AsmReplace => {
            p.block([1.0, 9.0, 4.5, 4.5, 2.0], ink, tint(ink, 40));
            p.block([10.0, 4.0, 4.5, 4.5, 2.0], acc, soft);
            p.arc(8.0, 8.0, 5.0, 200.0, 290.0, hot);
            p.head((9.5, 3.2), (1.0, 0.2), hot);
            p.arc(8.0, 8.0, 5.0, 20.0, 110.0, hot);
            p.head((6.5, 12.8), (-1.0, -0.2), hot);
        }
        AsmFeatures => {
            p.block([1.0, 4.0, 6.0, 9.0, 1.5], ink, tint(ink, 40));
            p.block([9.0, 4.0, 6.0, 9.0, 1.5], acc, soft);
            p.dashed((0.5, 8.5), (15.5, 8.5), hot);
            p.circle(4.0, 8.5, 1.3, hot);
            p.circle(12.0, 8.5, 1.3, hot);
        }
        MakeLayout => {
            p.rect(1.5, 2.0, 14.5, 14.0, ink);
            p.rect(3.5, 4.0, 7.5, 8.0, acc);
            p.rect(9.0, 7.0, 13.0, 12.0, acc);
            p.dashed((7.5, 6.0), (9.0, 9.0), ink);
        }
        Simplify => {
            for (x, y) in [(2.0, 3.0), (6.0, 2.0), (3.0, 7.0)] {
                p.rect(x, y, x + 3.0, y + 3.0, ink);
            }
            p.head((10.0, 8.0), (1.0, 0.0), hot);
            p.block([9.5, 9.0, 5.0, 4.5, 1.5], acc, soft);
        }
        SimplifyPart => {
            p.rect(1.5, 3.0, 7.0, 8.5, ink);
            p.circle(4.25, 5.75, 1.2, ink);
            p.head((10.0, 8.0), (1.0, 0.0), hot);
            p.block([9.5, 9.0, 5.0, 4.5, 1.5], acc, soft);
        }
        Substitutes => {
            p.rect(1.5, 2.0, 5.0, 5.5, ink);
            p.rect(2.5, 8.0, 6.0, 11.5, ink);
            p.line(&[(7.0, 7.0), (9.5, 7.0)], hot);
            p.head((10.5, 7.0), (1.0, 0.0), hot);
            p.block([10.0, 9.0, 4.5, 4.0, 1.5], acc, soft);
        }
        RecognizeRelations => {
            p.block([1.0, 9.0, 6.0, 5.0, 1.5], ink, tint(ink, 40));
            p.block([8.5, 2.5, 5.5, 4.5, 1.5], ink, tint(ink, 40));
            p.line(&[(5.0, 8.5), (10.0, 7.5)], hot);
            p.circle(5.0, 8.5, 1.2, acc);
            p.circle(10.0, 7.5, 1.2, acc);
        }
        AsmAssemble => {
            p.block([1.0, 10.0, 7.0, 4.0, 2.0], ink, tint(ink, 40));
            p.block([8.0, 3.0, 5.0, 3.0, 2.0], acc, soft);
            p.line(&[(10.5, 7.0), (10.5, 9.5)], hot);
            p.head((10.5, 10.5), (0.0, 1.0), hot);
        }
        CreateAssemblyFamily => {
            p.rect(1.5, 2.0, 14.5, 14.0, ink);
            p.line(&[(1.5, 6.0), (14.5, 6.0)], ink);
            p.line(&[(6.0, 2.0), (6.0, 14.0)], ink);
            p.block([7.5, 8.5, 3.0, 3.0, 1.5], acc, soft);
            p.text(3.8, 4.0, "i", 6.0, acc);
        }
        Bolt => {
            p.rect(1.0, 6.0, 15.0, 8.5, ink);
            p.rect(1.0, 9.0, 15.0, 11.5, ink);
            p.fill(&[(5.0, 2.0), (11.0, 2.0), (11.0, 4.5), (5.0, 4.5)], acc);
            p.line(&[(8.0, 4.5), (8.0, 15.0)], acc);
            p.rect(5.5, 12.0, 10.5, 14.0, hot);
        }
        ClevisPin => {
            p.fill(&[(2.0, 4.0), (5.0, 4.0), (5.0, 12.0), (2.0, 12.0)], acc);
            p.rect(5.0, 6.5, 14.5, 9.5, acc);
            p.circle(12.5, 8.0, 0.8, hot);
        }
        SecurePin => {
            p.arc(4.0, 8.0, 2.5, 90.0, 270.0, acc);
            p.line(&[(4.0, 5.5), (14.5, 5.5)], acc);
            p.line(&[(4.0, 10.5), (12.0, 10.5)], acc);
            p.line(&[(4.0, 8.0), (13.0, 8.0)], ink);
        }
        RadialPin => {
            p.rect(1.5, 5.0, 14.5, 11.0, ink);
            p.rect(6.5, 1.5, 9.5, 14.5, acc);
        }
        ButtWeld => {
            p.fill(&[(1.5, 6.0), (6.5, 6.0), (6.5, 11.0), (1.5, 11.0)], soft);
            p.fill(&[(9.5, 6.0), (14.5, 6.0), (14.5, 11.0), (9.5, 11.0)], soft);
            p.closed(&[(1.5, 6.0), (6.5, 6.0), (6.5, 11.0), (1.5, 11.0)], ink);
            p.closed(&[(9.5, 6.0), (14.5, 6.0), (14.5, 11.0), (9.5, 11.0)], ink);
            p.fill(&[(6.5, 11.0), (9.5, 11.0), (10.5, 5.0), (5.5, 5.0)], acc);
        }
        FilletWeld => {
            p.line(&[(2.0, 2.0), (2.0, 14.0), (14.0, 14.0)], ink);
            p.line(&[(4.5, 2.0), (4.5, 11.5), (14.0, 11.5)], ink);
            p.fill(&[(4.5, 11.5), (4.5, 6.0), (10.0, 11.5)], acc);
        }
        FilletWeldSpatial => {
            p.line(&[(2.0, 4.0), (2.0, 14.0), (14.0, 14.0)], ink);
            p.line(&[(4.5, 4.0), (4.5, 11.5), (14.0, 11.5)], ink);
            p.fill(&[(4.5, 11.5), (4.5, 7.0), (9.0, 11.5)], acc);
            p.line(&[(11.0, 8.0), (11.0, 1.5)], hot);
            p.line(&[(9.0, 3.5), (11.0, 1.5), (13.0, 3.5)], hot);
        }
        PlugWeld => {
            p.rect(1.5, 4.0, 14.5, 8.0, ink);
            p.rect(1.5, 8.0, 14.5, 12.0, ink);
            p.fill(&[(6.0, 4.0), (10.0, 4.0), (10.0, 8.0), (6.0, 8.0)], acc);
        }
        SpotWeld => {
            p.rect(1.5, 6.0, 10.0, 8.0, ink);
            p.rect(6.0, 8.0, 14.5, 10.0, ink);
            p.circle(7.5, 8.0, 1.4, acc);
            p.fill(&[(6.6, 7.0), (8.4, 7.0), (8.4, 9.0), (6.6, 9.0)], acc);
        }
        PressFit => {
            p.fill(&[(4.0, 2.0), (12.0, 2.0), (12.0, 14.0), (4.0, 14.0)], soft);
            p.closed(&[(4.0, 2.0), (12.0, 2.0), (12.0, 14.0), (4.0, 14.0)], ink);
            p.rect(1.0, 5.5, 15.0, 10.5, acc);
            p.line(&[(4.0, 5.0), (12.0, 5.0)], hot);
            p.line(&[(4.0, 11.0), (12.0, 11.0)], hot);
        }
        ConeJoint => {
            p.fill(&[(5.0, 2.0), (12.0, 2.0), (12.0, 14.0), (5.0, 14.0)], soft);
            p.closed(&[(5.0, 2.0), (12.0, 2.0), (12.0, 14.0), (5.0, 14.0)], ink);
            p.closed(&[(1.0, 6.5), (15.0, 5.0), (15.0, 11.0), (1.0, 9.5)], acc);
        }
        PowerScrew => {
            p.line(&[(1.5, 8.0), (14.5, 8.0)], soft);
            let mut z = Vec::new();
            for k in 0..=6 {
                let x = 1.5 + k as f32 * 2.1;
                z.push((x, 5.5));
                z.push((x + 1.05, 10.5));
            }
            p.line(&z, ink);
            p.fill(
                &[(8.0, 3.0), (12.0, 3.0), (12.0, 13.0), (8.0, 13.0)],
                acc.gamma_multiply(0.6),
            );
            p.closed(&[(8.0, 3.0), (12.0, 3.0), (12.0, 13.0), (8.0, 13.0)], acc);
        }
        LimitsFits => {
            p.line(&[(1.0, 9.0), (15.0, 9.0)], ink);
            p.fill(&[(2.5, 4.0), (7.0, 4.0), (7.0, 9.0), (2.5, 9.0)], acc);
            p.fill(&[(9.0, 10.5), (13.5, 10.5), (13.5, 14.0), (9.0, 14.0)], hot);
        }
        ToleranceCalc => {
            p.line(&[(2.0, 3.0), (2.0, 13.0)], ink);
            p.line(&[(9.0, 6.0), (9.0, 9.0)], ink);
            p.line(&[(14.0, 3.0), (14.0, 13.0)], ink);
            p.line(&[(2.5, 5.0), (8.5, 5.0)], acc);
            p.head((8.5, 5.0), (1.0, 0.0), acc);
            p.line(&[(9.5, 7.5), (13.5, 7.5)], acc);
            p.head((13.5, 7.5), (1.0, 0.0), acc);
            p.dashed((2.5, 11.5), (13.5, 11.5), hot);
            p.head((13.5, 11.5), (1.0, 0.0), hot);
        }
        ToleranceAnalysis => {
            p.fill(&[(1.5, 9.0), (6.0, 9.0), (6.0, 14.0), (1.5, 14.0)], soft);
            p.rect(1.5, 9.0, 6.0, 14.0, ink);
            p.fill(
                &[(6.0, 11.0), (10.5, 11.0), (10.5, 14.0), (6.0, 14.0)],
                soft,
            );
            p.rect(6.0, 11.0, 10.5, 14.0, ink);
            p.rect(12.5, 6.0, 15.0, 14.0, ink);
            p.line(&[(10.8, 4.0), (10.8, 8.0)], hot);
            p.line(&[(12.2, 4.0), (12.2, 8.0)], hot);
            p.line(&[(1.5, 3.0), (10.5, 3.0)], acc);
            p.head((10.5, 3.0), (1.0, 0.0), acc);
        }
        SeparatedHub => {
            p.arc(8.0, 8.0, 6.0, 0.0, 180.0, ink);
            p.arc(8.0, 8.0, 6.0, 180.0, 360.0, ink);
            p.line(&[(1.5, 7.3), (14.5, 7.3)], ink);
            p.line(&[(1.5, 8.7), (14.5, 8.7)], ink);
            p.disc(8.0, 8.0, 2.6, acc);
            p.line(&[(3.0, 3.5), (3.0, 12.5)], hot);
            p.line(&[(13.0, 3.5), (13.0, 12.5)], hot);
        }
        SlottedHub => {
            p.arc(7.0, 8.0, 5.5, 20.0, 340.0, ink);
            p.line(&[(12.2, 6.1), (15.0, 6.1)], ink);
            p.line(&[(12.2, 9.9), (15.0, 9.9)], ink);
            p.disc(7.0, 8.0, 2.6, acc);
            p.line(&[(14.0, 3.5), (14.0, 12.5)], hot);
        }
        DrumBrake => {
            p.circle(8.0, 8.0, 4.5, ink);
            p.disc(8.0, 8.0, 1.0, ink);
            p.arc(8.0, 8.0, 6.0, 120.0, 240.0, acc);
            p.arc(8.0, 8.0, 6.0, -60.0, 60.0, acc);
            p.line(&[(2.0, 1.5), (2.0, 14.5)], hot);
            p.line(&[(14.0, 1.5), (14.0, 14.5)], hot);
        }
        DiscBrake => {
            p.circle(7.0, 8.0, 6.0, ink);
            p.disc(7.0, 8.0, 1.2, ink);
            p.fill(&[(10.0, 3.0), (15.0, 3.0), (15.0, 8.0), (10.0, 8.0)], acc);
            p.rect(9.5, 2.5, 15.5, 8.5, hot);
        }
        ConeBrake => {
            p.closed(&[(2.0, 3.0), (9.0, 5.0), (9.0, 11.0), (2.0, 13.0)], acc);
            p.line(&[(4.0, 2.0), (11.0, 4.0), (14.5, 4.0)], ink);
            p.line(&[(4.0, 14.0), (11.0, 12.0), (14.5, 12.0)], ink);
            p.line(&[(1.0, 8.0), (15.0, 8.0)], soft);
        }
        BandBrake => {
            p.circle(7.0, 7.0, 4.5, ink);
            p.disc(7.0, 7.0, 1.0, ink);
            p.arc(7.0, 7.0, 5.6, -100.0, 190.0, acc);
            p.line(&[(1.4, 8.0), (2.0, 14.0)], acc);
            p.line(&[(6.0, 12.6), (6.0, 14.0)], acc);
            p.line(&[(1.0, 14.0), (15.0, 14.0)], hot);
        }
        BearingCalc => {
            p.rect(1.5, 2.0, 10.5, 5.0, ink);
            p.rect(1.5, 11.0, 10.5, 14.0, ink);
            p.circle(6.0, 8.0, 2.4, acc);
            p.line(
                &[
                    (15.0, 3.0),
                    (11.8, 3.0),
                    (13.6, 6.0),
                    (11.8, 9.0),
                    (15.0, 9.0),
                ],
                hot,
            );
        }
        Handbook => {
            p.fill(&[(1.5, 3.5), (8.0, 4.5), (8.0, 14.0), (1.5, 13.0)], soft);
            p.closed(&[(1.5, 3.5), (8.0, 4.5), (8.0, 14.0), (1.5, 13.0)], ink);
            p.closed(&[(8.0, 4.5), (14.5, 3.5), (14.5, 13.0), (8.0, 14.0)], ink);
            p.line(&[(9.5, 6.5), (13.0, 6.0)], acc);
            p.line(&[(9.5, 9.0), (13.0, 8.5)], acc);
            p.line(&[(3.0, 6.5), (6.5, 7.0)], acc);
        }
        InsertFrame => {
            let l = [
                (3.0, 3.0),
                (5.0, 3.0),
                (5.0, 9.0),
                (11.0, 9.0),
                (11.0, 11.0),
                (3.0, 11.0),
            ];
            p.dashed((1.0, 14.0), (15.0, 2.0), ink);
            p.fill(&l, soft);
            p.closed(&l, acc);
        }
        FrameChange => {
            p.fill(
                &[
                    (2.0, 3.0),
                    (4.0, 3.0),
                    (4.0, 10.0),
                    (11.0, 10.0),
                    (11.0, 12.0),
                    (2.0, 12.0),
                ],
                soft,
            );
            p.closed(
                &[
                    (2.0, 3.0),
                    (4.0, 3.0),
                    (4.0, 10.0),
                    (11.0, 10.0),
                    (11.0, 12.0),
                    (2.0, 12.0),
                ],
                acc,
            );
            p.arc(11.0, 5.0, 3.0, 200.0, 430.0, hot);
            p.head((13.8, 6.2), (0.3, 1.0), hot);
        }
        EndCap => {
            p.rect(2.0, 5.0, 11.0, 11.0, acc);
            p.rect(4.0, 7.0, 11.0, 9.0, ink);
            p.fill(&[(11.0, 4.0), (14.0, 4.0), (14.0, 12.0), (11.0, 12.0)], hot);
        }
        Miter => {
            let a = [(1.0, 4.0), (8.0, 4.0), (11.0, 7.0), (1.0, 7.0)];
            let b = [(12.0, 8.0), (15.0, 11.0), (15.0, 15.0), (12.0, 15.0)];
            p.fill(&a, soft);
            p.closed(&a, acc);
            p.fill(&b, soft);
            p.closed(&b, acc);
            p.dashed((7.0, 2.0), (15.0, 10.0), hot);
        }
        CornerJoint => {
            p.fill(&[(1.0, 3.0), (12.0, 3.0), (12.0, 6.0), (1.0, 6.0)], soft);
            p.closed(&[(1.0, 3.0), (12.0, 3.0), (12.0, 6.0), (1.0, 6.0)], acc);
            p.closed(&[(9.0, 6.0), (12.0, 6.0), (12.0, 15.0), (9.0, 15.0)], hot);
        }
        TrimExtend => {
            p.fill(&[(1.0, 6.0), (10.0, 6.0), (10.0, 10.0), (1.0, 10.0)], soft);
            p.closed(&[(1.0, 6.0), (10.0, 6.0), (10.0, 10.0), (1.0, 10.0)], acc);
            p.line(&[(12.0, 1.0), (12.0, 15.0)], hot);
            p.head((11.5, 8.0), (1.0, 0.0), ink);
        }
        Notch => {
            p.rect(1.0, 2.0, 15.0, 5.0, ink);
            let n = [
                (4.0, 5.0),
                (4.0, 14.0),
                (12.0, 14.0),
                (12.0, 5.0),
                (10.0, 5.0),
                (10.0, 7.0),
                (6.0, 7.0),
                (6.0, 5.0),
            ];
            p.fill(&n, soft);
            p.closed(&n, acc);
        }
        LengthenShorten => {
            p.fill(&[(1.0, 6.0), (10.0, 6.0), (10.0, 10.0), (1.0, 10.0)], soft);
            p.closed(&[(1.0, 6.0), (10.0, 6.0), (10.0, 10.0), (1.0, 10.0)], acc);
            p.line(&[(10.0, 8.0), (14.5, 8.0)], hot);
            p.head((15.0, 8.0), (1.0, 0.0), hot);
        }
        RemoveEndTreatments => {
            p.fill(&[(1.0, 6.0), (9.0, 6.0), (12.0, 10.0), (1.0, 10.0)], soft);
            p.closed(&[(1.0, 6.0), (9.0, 6.0), (12.0, 10.0), (1.0, 10.0)], acc);
            p.line(&[(10.0, 1.0), (15.0, 6.0)], warn);
            p.line(&[(15.0, 1.0), (10.0, 6.0)], warn);
        }
        FrameReuse => {
            p.fill(&[(1.0, 3.0), (11.0, 3.0), (11.0, 6.0), (1.0, 6.0)], soft);
            p.closed(&[(1.0, 3.0), (11.0, 3.0), (11.0, 6.0), (1.0, 6.0)], acc);
            p.closed(&[(5.0, 10.0), (15.0, 10.0), (15.0, 13.0), (5.0, 13.0)], acc);
            p.line(&[(6.0, 6.5), (8.0, 9.5)], hot);
            p.head((8.3, 9.9), (0.55, 0.85), hot);
        }
        ChangeReuse => {
            p.closed(&[(1.0, 3.0), (11.0, 3.0), (11.0, 6.0), (1.0, 6.0)], acc);
            p.closed(&[(5.0, 10.0), (15.0, 10.0), (15.0, 13.0), (5.0, 13.0)], acc);
            p.arc(8.0, 8.0, 2.5, 30.0, 300.0, hot);
        }
        FrameInfo => {
            p.fill(
                &[
                    (1.0, 2.0),
                    (6.0, 2.0),
                    (6.0, 4.0),
                    (4.5, 4.0),
                    (4.5, 12.0),
                    (6.0, 12.0),
                    (6.0, 14.0),
                    (1.0, 14.0),
                    (1.0, 12.0),
                    (2.5, 12.0),
                    (2.5, 4.0),
                    (1.0, 4.0),
                ],
                acc,
            );
            p.circle(11.5, 8.0, 3.5, ink);
            p.line(&[(11.5, 7.0), (11.5, 10.0)], hot);
            p.disc(11.5, 5.8, 0.5, hot);
        }
        EditFrame => {
            // A box frame with a pencil: every member placed again.
            p.closed(&[(1.5, 5.0), (10.5, 5.0), (10.5, 14.0), (1.5, 14.0)], ink);
            p.closed(&[(3.5, 7.0), (8.5, 7.0), (8.5, 12.0), (3.5, 12.0)], ink);
            p.line(&[(9.0, 9.0), (15.0, 3.0)], acc);
            p.line(&[(9.0, 9.0), (8.4, 10.6), (10.0, 10.0)], acc);
        }
        ContactSolver => {
            p.rect(1.5, 5.0, 7.5, 11.0, ink);
            p.rect(8.5, 5.0, 14.5, 11.0, acc);
            p.line(&[(8.0, 3.0), (8.0, 13.0)], hot);
        }
        ContactSets => {
            p.rect(2.0, 2.5, 7.0, 7.5, ink);
            p.rect(9.0, 2.5, 14.0, 7.5, acc);
            p.rect(5.5, 9.0, 10.5, 14.0, ink);
            p.closed(&[(1.0, 1.5), (15.0, 1.5), (15.0, 15.0), (1.0, 15.0)], soft);
        }
        MotionLink => {
            p.circle(5.5, 8.0, 3.8, ink);
            p.circle(12.0, 8.0, 2.6, acc);
            p.line(&[(5.5, 8.0), (5.5, 5.0)], ink);
            p.line(&[(12.0, 8.0), (12.0, 10.2)], acc);
            p.disc(9.3, 8.0, 0.8, hot);
        }
        MotionStudy => {
            p.line(&[(1.5, 11.0), (14.5, 11.0)], ink);
            p.disc(4.0, 11.0, 1.2, acc);
            p.disc(9.0, 11.0, 1.2, acc);
            p.disc(13.0, 11.0, 1.2, acc);
            p.fill(&[(5.0, 2.5), (5.0, 8.0), (10.0, 5.2)], hot);
        }
        RepView => {
            p.line(
                &[(1.0, 8.0), (4.5, 4.5), (8.0, 3.5), (11.5, 4.5), (15.0, 8.0)],
                ink,
            );
            p.line(
                &[
                    (1.0, 8.0),
                    (4.5, 11.5),
                    (8.0, 12.5),
                    (11.5, 11.5),
                    (15.0, 8.0),
                ],
                ink,
            );
            p.closed(&[(6.0, 6.0), (10.0, 6.0), (10.0, 10.0), (6.0, 10.0)], acc);
        }
        RepPosition => {
            p.rect(1.5, 10.0, 14.5, 13.5, ink);
            p.line(&[(4.0, 10.0), (8.0, 3.0)], acc);
            p.line(&[(4.0, 10.0), (12.5, 6.0)], hot);
            p.head((12.5, 6.0), (0.9, -0.4), hot);
        }
        RepState => {
            p.rect(1.5, 1.5, 8.5, 6.5, ink);
            p.rect(5.5, 5.5, 14.5, 10.5, acc);
            p.rect(2.5, 9.5, 9.5, 14.5, ink);
        }
        RepTable => {
            p.rect(1.5, 2.5, 14.5, 13.5, ink);
            p.line(&[(1.5, 6.0), (14.5, 6.0)], ink);
            p.line(&[(1.5, 9.8), (14.5, 9.8)], ink);
            p.line(&[(6.0, 2.5), (6.0, 13.5)], acc);
            p.line(&[(10.3, 2.5), (10.3, 13.5)], acc);
        }
        RepVerify => {
            p.rect(1.5, 9.5, 14.5, 13.5, ink);
            p.line(&[(4.0, 9.5), (7.0, 3.5)], acc);
            p.line(&[(9.0, 5.0), (11.0, 7.0), (15.0, 1.5)], hot);
        }
        RepLock => {
            p.rect(4.0, 7.5, 12.0, 14.0, ink);
            p.arc(8.0, 7.5, 3.0, 180.0, 360.0, acc);
        }
        ExplodedView => {
            p.rect(1.5, 6.0, 5.5, 10.0, ink);
            p.rect(10.5, 6.0, 14.5, 10.0, ink);
            p.rect(6.0, 1.5, 10.0, 5.0, acc);
            p.line(&[(6.5, 8.0), (9.5, 8.0)], hot);
            p.line(&[(8.0, 6.0), (8.0, 11.5)], hot);
        }
        FrameRefresh => {
            p.rect(3.0, 5.0, 13.0, 11.0, acc);
            p.arc(8.0, 8.0, 6.0, 200.0, 340.0, hot);
            p.head((13.6, 6.0), (0.4, 0.9), hot);
        }
        BeamColumn => {
            p.fill(&[(1.0, 6.0), (15.0, 6.0), (15.0, 8.0), (1.0, 8.0)], soft);
            p.closed(&[(1.0, 6.0), (15.0, 6.0), (15.0, 8.0), (1.0, 8.0)], acc);
            p.fill(&[(2.0, 8.0), (0.5, 11.0), (3.5, 11.0)], ink);
            p.fill(&[(14.0, 8.0), (12.5, 11.0), (15.5, 11.0)], ink);
            p.line(&[(8.0, 0.5), (8.0, 5.0)], hot);
            p.head((8.0, 5.5), (0.0, 1.0), hot);
        }
        CalcReport => {
            p.fill(
                &[
                    (3.0, 1.0),
                    (11.0, 1.0),
                    (13.5, 3.5),
                    (13.5, 15.0),
                    (3.0, 15.0),
                ],
                soft,
            );
            p.closed(
                &[
                    (3.0, 1.0),
                    (11.0, 1.0),
                    (13.5, 3.5),
                    (13.5, 15.0),
                    (3.0, 15.0),
                ],
                ink,
            );
            p.line(
                &[
                    (10.5, 4.0),
                    (6.0, 4.0),
                    (8.5, 7.0),
                    (6.0, 10.0),
                    (10.5, 10.0),
                ],
                acc,
            );
            p.line(&[(5.0, 12.5), (11.5, 12.5)], ink);
        }
        Shaft => {
            p.rect(1.0, 6.0, 5.0, 10.0, acc);
            p.rect(5.0, 4.0, 10.0, 12.0, acc);
            p.rect(10.0, 6.5, 15.0, 9.5, acc);
            p.dashed((0.5, 8.0), (15.5, 8.0), ink);
        }
        SpurGear | WormGear | BevelGear => {
            let teeth = |cx: f32, cy: f32, r: f32, n: usize, c: Color32| {
                p.circle(cx, cy, r, c);
                for i in 0..n {
                    let a = i as f32 / n as f32 * std::f32::consts::TAU;
                    let (ca, sa) = (a.cos(), a.sin());
                    p.line(
                        &[
                            (cx + r * ca, cy + r * sa),
                            (cx + (r + 1.6) * ca, cy + (r + 1.6) * sa),
                        ],
                        c,
                    );
                }
            };
            match icon {
                SpurGear => {
                    teeth(5.5, 6.0, 3.5, 8, acc);
                    teeth(11.5, 11.0, 2.3, 6, ink);
                }
                WormGear => {
                    teeth(8.0, 5.5, 3.5, 8, acc);
                    p.rect(2.0, 11.0, 14.0, 14.5, ink);
                    for x in [4.0, 7.0, 10.0, 13.0] {
                        p.line(&[(x - 1.0, 11.0), (x + 1.0, 14.5)], ink);
                    }
                }
                _ => {
                    p.closed(&[(2.0, 3.0), (8.0, 6.0), (8.0, 10.0), (2.0, 13.0)], acc);
                    p.closed(&[(9.0, 9.0), (14.5, 9.0), (12.5, 14.5), (11.0, 14.5)], ink);
                }
            }
        }
        Bearing => {
            p.circle(8.0, 8.0, 6.5, ink);
            p.circle(8.0, 8.0, 2.5, ink);
            for i in 0..6 {
                let a = i as f32 / 6.0 * std::f32::consts::TAU;
                p.disc(8.0 + 4.5 * a.cos(), 8.0 + 4.5 * a.sin(), 1.1, acc);
            }
        }
        KeyJoint => {
            p.circle(8.0, 9.0, 5.5, ink);
            p.fill(&[(6.0, 2.5), (10.0, 2.5), (10.0, 5.5), (6.0, 5.5)], acc);
            p.rect(6.0, 2.5, 10.0, 5.5, hot);
        }
        VBelt | SyncBelt => {
            p.circle(4.0, 10.0, 3.0, ink);
            p.circle(12.0, 6.0, 2.0, ink);
            p.line(&[(3.0, 7.1), (11.5, 4.0)], acc);
            p.line(&[(5.0, 12.9), (12.6, 7.9)], acc);
            if icon == SyncBelt {
                for (x, y) in [(5.0, 6.4), (7.5, 5.5), (10.0, 4.6)] {
                    p.line(&[(x, y), (x + 0.3, y + 1.0)], hot);
                }
            }
        }
        Chain => {
            for x in [1.5, 6.0, 10.5] {
                p.closed(
                    &[
                        (x, 6.0),
                        (x + 4.0, 6.0),
                        (x + 5.0, 8.0),
                        (x + 4.0, 10.0),
                        (x, 10.0),
                        (x - 1.0, 8.0),
                    ],
                    acc,
                );
                p.disc(x + 0.5, 8.0, 0.8, ink);
            }
        }
        DiscCam => {
            p.circle(7.0, 10.0, 4.0, acc);
            p.arc(7.0, 7.0, 3.0, 180.0, 360.0, acc);
            p.disc(7.0, 10.0, 0.9, ink);
            p.line(&[(7.0, 4.0), (7.0, 1.0)], ink);
            p.circle(7.0, 3.0, 1.0, hot);
        }
        LinearCam => {
            let pts: Vec<(f32, f32)> = (0..=20)
                .map(|i| {
                    let t = i as f32 / 20.0;
                    (
                        1.0 + 14.0 * t,
                        10.0 - 2.5 * (t * std::f32::consts::TAU).sin(),
                    )
                })
                .collect();
            p.line(&pts, acc);
            p.line(&[(1.0, 14.0), (15.0, 14.0)], ink);
            p.circle(8.0, 6.0, 1.3, hot);
        }
        CylCam => {
            p.rect(3.0, 2.0, 13.0, 14.0, ink);
            p.line(&[(3.0, 10.0), (8.0, 5.0), (13.0, 9.0)], acc);
            p.line(&[(3.0, 12.0), (8.0, 7.0), (13.0, 11.0)], acc);
        }
        InvSpline | ParSpline => {
            p.circle(8.0, 8.0, 3.5, ink);
            for i in 0..8 {
                let a = i as f32 / 8.0 * std::f32::consts::TAU;
                let (c, s) = (a.cos(), a.sin());
                if icon == InvSpline {
                    p.line(
                        &[
                            (8.0 + 3.5 * c, 8.0 + 3.5 * s),
                            (8.0 + 6.0 * c, 8.0 + 6.0 * s),
                        ],
                        acc,
                    );
                } else {
                    p.disc(8.0 + 5.0 * c, 8.0 + 5.0 * s, 1.2, acc);
                }
            }
        }
        ORing => {
            p.rect(1.0, 4.0, 15.0, 12.0, ink);
            p.circle(8.0, 8.0, 3.0, acc);
            p.circle(8.0, 8.0, 1.5, acc);
        }
        CompSpring | ExtSpring | TorsionSpring => {
            let pts: Vec<(f32, f32)> = (0..=6)
                .map(|i| (if i % 2 == 0 { 4.0 } else { 12.0 }, 3.0 + i as f32 * 1.7))
                .collect();
            p.line(&pts, acc);
            match icon {
                CompSpring => {
                    p.line(&[(2.0, 2.0), (14.0, 2.0)], ink);
                    p.line(&[(2.0, 14.5), (14.0, 14.5)], ink);
                }
                ExtSpring => {
                    p.arc(8.0, 2.0, 1.5, 180.0, 360.0, ink);
                    p.arc(8.0, 14.5, 1.5, 0.0, 180.0, ink);
                }
                _ => {
                    p.line(&[(4.0, 3.0), (1.0, 1.0)], ink);
                    p.line(&[(4.0, 13.2), (15.0, 15.0)], ink);
                }
            }
        }
        Belleville => {
            for y in [4.0, 8.0, 12.0] {
                p.line(&[(2.0, y + 1.5), (8.0, y - 1.0), (14.0, y + 1.5)], acc);
            }
            p.dashed((8.0, 1.0), (8.0, 15.0), ink);
        }
        ShowRelations | ShowSick | HideRelations => {
            p.block([1.0, 9.0, 5.0, 4.5, 2.0], ink, tint(ink, 40));
            p.block([9.5, 9.0, 5.0, 4.5, 2.0], ink, tint(ink, 40));
            let c = if icon == ShowSick { warn } else { acc };
            p.rect(5.5, 2.0, 10.5, 6.5, c);
            p.line(&[(6.5, 5.0), (9.5, 5.0)], c);
            if icon == HideRelations {
                p.line(&[(4.5, 1.0), (11.5, 7.5)], warn);
            }
        }
        AsmShowConstraints => {
            p.block([1.0, 9.5, 14.0, 2.5, 1.5], ink, tint(ink, 40));
            p.block([3.0, 12.0, 10.0, 3.0, 1.5], ink, tint(ink, 40));
            p.rect(1.0, 1.5, 9.0, 7.0, acc);
            p.text(5.0, 4.3, "M", 5.5, acc);
            p.line(&[(9.0, 4.3), (12.0, 4.3), (12.0, 9.5)], acc);
        }
        ShowJoints => {
            p.block([1.0, 10.0, 6.0, 5.0, 2.0], ink, tint(ink, 40));
            p.block([9.0, 10.0, 6.0, 5.0, 2.0], ink, tint(ink, 40));
            p.circle(8.0, 12.5, 1.5, acc);
            p.rect(4.0, 1.0, 12.0, 6.5, acc);
            p.text(8.0, 3.8, "Ro", 5.0, acc);
            p.arc(8.0, 12.5, 3.5, 200.0, 340.0, hot);
        }
        DofGlyph => {
            p.block([5.0, 8.0, 5.0, 4.0, 2.0], ink, tint(ink, 40));
            p.line(&[(1.0, 10.0), (4.0, 10.0)], acc);
            p.head((1.0, 10.0), (-1.0, 0.0), acc);
            p.line(&[(8.0, 5.0), (8.0, 1.5)], acc);
            p.head((8.0, 1.0), (0.0, -1.0), acc);
            p.arc(13.0, 10.0, 2.0, 270.0, 450.0, hot);
        }
        TubePipe => {
            p.line(&[(1.0, 4.0), (8.0, 4.0)], acc);
            p.arc(8.0, 9.0, 5.0, 270.0, 360.0, acc);
            p.line(&[(13.0, 9.0), (13.0, 15.0)], acc);
            p.line(&[(1.0, 7.0), (8.0, 7.0)], ink);
            p.arc(8.0, 9.0, 2.0, 270.0, 360.0, ink);
            p.line(&[(10.0, 9.0), (10.0, 15.0)], ink);
        }
        CableHarness => {
            p.rect(10.0, 5.0, 15.0, 11.0, ink);
            for y in [6.5, 8.0, 9.5] {
                p.line(&[(1.0, y + 3.0 * (y - 8.0)), (6.0, y), (10.0, y)], acc);
            }
        }
        DynamicSim => {
            p.line(&[(3.0, 2.0), (13.0, 2.0)], ink);
            p.line(&[(8.0, 2.0), (12.0, 11.0)], acc);
            p.disc(12.5, 12.0, 2.0, acc);
            p.arc(8.0, 2.0, 10.0, 75.0, 105.0, hot);
        }
        Presentation => {
            p.block([1.0, 10.0, 5.0, 4.0, 2.0], ink, tint(ink, 40));
            p.block([9.0, 3.0, 5.0, 4.0, 2.0], acc, soft);
            p.dashed((5.0, 9.0), (9.5, 6.0), hot);
        }
    }
}

/// A sheet of paper with a folded corner (document icons).
fn sheet(p: &Pen, c: Color32) {
    p.closed(
        &[
            (3.0, 1.5),
            (10.0, 1.5),
            (13.0, 4.5),
            (13.0, 14.5),
            (3.0, 14.5),
        ],
        c,
    );
    p.line(&[(10.0, 1.5), (10.0, 4.5), (13.0, 4.5)], c);
}

/// The corner mark telling an Extrude's or a Revolve's operation apart in the
/// browser; a Join has none.
fn operation_badge(p: &Pen, icon: Icon, hot: Color32, acc: Color32) {
    use Icon::*;
    match icon {
        ExtrudeCut | RevolveCut => p.fill(
            &[(10.0, 12.5), (15.5, 12.5), (15.5, 14.5), (10.0, 14.5)],
            hot,
        ),
        ExtrudeIntersect | RevolveIntersect => p.line(
            &[
                (10.5, 15.5),
                (10.5, 12.0),
                (13.0, 10.5),
                (15.5, 12.0),
                (15.5, 15.5),
            ],
            hot,
        ),
        ExtrudeNewSolid | RevolveNewSolid => plus(p, acc),
        ExtrudeSurface | RevolveSurface => p.line(
            &[(9.5, 14.5), (11.5, 11.5), (13.5, 14.5), (15.5, 11.5)],
            hot,
        ),
        _ => {}
    }
}

/// The "new" sign in a document icon's corner.
fn plus(p: &Pen, c: Color32) {
    p.line(&[(12.5, 10.5), (12.5, 15.5)], c);
    p.line(&[(10.0, 13.0), (15.0, 13.0)], c);
}

#[cfg(test)]
mod key_tests {
    use super::split_key;

    #[test]
    fn a_menu_key_is_split_off() {
        assert_eq!(split_key("Home View (F6)"), ("Home View", Some("F6")));
        assert_eq!(
            split_key("Visibility (Alt+V)"),
            ("Visibility", Some("Alt+V"))
        );
        assert_eq!(split_key("OK (Ctrl+Enter)"), ("OK", Some("Ctrl+Enter")));
    }

    #[test]
    fn other_brackets_stay_in_the_name() {
        assert_eq!(
            split_key("Shell (remove these faces)"),
            ("Shell (remove these faces)", None)
        );
        assert_eq!(
            split_key("Extrude (Press/Pull)"),
            ("Extrude (Press/Pull)", None)
        );
        assert_eq!(split_key("Fit (Family)"), ("Fit (Family)", None));
        assert_eq!(split_key("Plain"), ("Plain", None));
    }
}
