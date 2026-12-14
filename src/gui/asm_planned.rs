//! The interface of the assembly commands whose logic comes later (rule 15,
//! `docs/spec/3.0-assembly-commands.md`): each command opens its whole
//! Inventor 2027 panel in Properties, with selectors that take components,
//! faces and edges in the view. The panel, the selector flow, Enter, Esc,
//! the right-click menu and the prompts are the part's planned commands'
//! (`gui/part_planned.rs`, `Planned::Asm`). OK stays disabled: nothing
//! changes the assembly (rule 5).
//!
//! In an assembly a selector's `PickKind::Body` stands for a **component**
//! (an occurrence); `Face` / `PlanarFace` and `Edge` / `StraightEdge` take a
//! component's faces and edges; `Plane`, `Axis` and `Point` take origin and
//! work geometry (from the browser, later).

use eframe::egui;

use super::CadCraftApp;
use super::icons::Icon;
use super::part_planned::{Page, PartDialog, Planned, Row, selector_defs};
use crate::command::flow::PickKind;

use Row::{Button, Check, Combo, Head, Note, Num, Radio, Sel, Text};

// ---- what the selectors take ------------------------------------------------

const COMPONENTS: &[PickKind] = &[PickKind::Body];
const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
const EDGE: &[PickKind] = &[PickKind::Edge, PickKind::StraightEdge];
const LINE: &[PickKind] = &[PickKind::StraightEdge, PickKind::Axis];
const CYLINDER: &[PickKind] = &[PickKind::Face];
/// Bolted Connection's start plane: a planar face, or an edge whose face it
/// is (a hole's rim gives the start plane and the centre at once).
const BOLT_START: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane, PickKind::Edge];
/// An existing hole: its wall or its rim.
const BOLT_HOLE: &[PickKind] = &[PickKind::Face, PickKind::Edge];
/// On Point: points, or a circular edge (its centre: Concentric).
const BOLT_POINT: &[PickKind] = &[PickKind::Point, PickKind::Edge];
/// Bolted Connection's centre: a rim or a round face (Circular: a boss).
const BOLT_CIRCLE: &[PickKind] = &[PickKind::Edge, PickKind::Face];
/// The termination: a planar face or a work plane.
const BOLT_END: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
/// A face or edge of a feature (its feature pattern).
const FEATURE_FACE: &[PickKind] = &[PickKind::Face, PickKind::Edge];
const POINT: &[PickKind] = &[PickKind::Point];
/// Pattern at Placements: a start point (vertex, round edge, hole wall).
const START_POINT: &[PickKind] = &[PickKind::Point, PickKind::Edge, PickKind::Face];
/// Pattern at Placements: places (rims, points, planes, orientation edges).
const PLACES: &[PickKind] = &[
    PickKind::Point,
    PickKind::Edge,
    PickKind::StraightEdge,
    PickKind::Face,
    PickKind::PlanarFace,
    PickKind::Plane,
];
/// A frame member (a component of the frame).
const MEMBERS: &[PickKind] = &[PickKind::Body];
/// Skeleton geometry: model edges and sketch curves.
/// Insert Frame's edges: also faces, for Face Edges / Body Edges.
const SKELETON_OR_SOLID: &[PickKind] = &[
    PickKind::Edge,
    PickKind::StraightEdge,
    PickKind::SketchCurve,
    PickKind::Face,
    PickKind::PlanarFace,
];

const SKELETON: &[PickKind] = &[
    PickKind::Edge,
    PickKind::StraightEdge,
    PickKind::SketchCurve,
];
/// What a member's orientation can follow.
const ALIGN: &[PickKind] = &[
    PickKind::StraightEdge,
    PickKind::PlanarFace,
    PickKind::Axis,
    PickKind::Plane,
    PickKind::SketchCurve,
];
/// The end face of a member.
const END_FACE: &[PickKind] = &[PickKind::PlanarFace];
/// A face trimming members (planar or curved).
const TOOL_FACE: &[PickKind] = &[PickKind::Face, PickKind::PlanarFace];
const BOM: &[&str] = &["Normal", "Phantom", "Reference", "Purchased", "Inseparable"];
const PLACEMENT: &[&str] = &["Linear", "Concentric", "On Point", "By Hole", "Circular"];
const MODEL: &[&str] = &["Component", "Feature", "No Model"];
/// Spur Gears' model kinds: Existing = a part already in the assembly is the
/// gear (spec 6.2-design-calculators §4e; appended, so stored choices keep
/// their meaning).
/// Parallel Key's grooves (spec 6.2-design-calculators §4e).
const GROOVE_OPTION: &[&str] = &["Create New", "Select Existing", "No Groove"];
const SPUR_MODEL: &[&str] = &["Component", "Feature", "No Model", "Existing"];
const STATUS: &[&str] = &["Mirror", "Reuse", "Exclude"];
const DEST: &[&str] = &["Insert in Assembly", "Open in New Window"];
const REMOVE: &[&str] = &["None", "All", "Range", "Preserve"];

/// An assembly command with an interface and no logic yet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AsmPlanned {
    // Assemble › Component
    PlaceFromLibrary,
    /// Another size or level for placed library parts.
    ChangeSize,
    PlaceImported,
    Create,
    Pattern,
    Mirror,
    Copy,
    Replace,
    MakeLayout,
    Simplify,
    DerivedSubstitutes,
    // Inspect › Interference
    Interference,
    // Manage › Author
    CreateAssemblyFamily,
    // Design › Fasten
    BoltedConnection,
    ClevisPin,
    SecurePin,
    RadialPin,
    // Design › Frame
    InsertFrame,
    FrameChange,
    EndCap,
    Miter,
    CornerJoint,
    TrimExtend,
    Notch,
    LengthenShorten,
    RemoveEndTreatments,
    Reuse,
    ChangeReuse,
    FrameMemberInfo,
    FrameRefresh,
    EditFrame,
    BeamColumn,
    // Design › Power Transmission
    Shaft,
    SpurGear,
    WormGear,
    BevelGear,
    Bearing,
    Key,
    VBelts,
    SyncBelts,
    RollerChains,
    DiscCam,
    LinearCam,
    CylindricalCam,
    InvoluteSplines,
    ParallelSplines,
    ORing,
    // Design › Spring
    CompressionSpring,
    ExtensionSpring,
    TorsionSpring,
    BellevilleSpring,
    // Design › calculators (spec 6.2-calculators)
    ButtWeld,
    FilletWeldPlane,
    FilletWeldSpatial,
    PlugWeld,
    SpotWeld,
    PressFit,
    ConeJoint,
    PowerScrew,
    LimitsFits,
    // Design › Mechanical Calculators, Inspect › Tolerance Analysis (spec
    // 6.2-mechanical-calculators, 3.5a-tolerance-analysis)
    ToleranceCalc,
    ToleranceAnalysis,
    SeparatedHub,
    SlottedHub,
    DrumBrake,
    DiscBrake,
    ConeBrake,
    BandBrake,
    BearingCalc,
}

impl AsmPlanned {
    /// Can it run while a positional representation other than `[Primary]` is
    /// active? Only what does not change the structure (spec 3.9 §3.2).
    pub fn reps_allow_in_position(self) -> bool {
        matches!(
            self,
            AsmPlanned::Interference
                | AsmPlanned::FrameMemberInfo
                | AsmPlanned::ButtWeld
                | AsmPlanned::FilletWeldPlane
                | AsmPlanned::FilletWeldSpatial
                | AsmPlanned::PlugWeld
                | AsmPlanned::SpotWeld
                | AsmPlanned::PressFit
                | AsmPlanned::ConeJoint
                | AsmPlanned::PowerScrew
                | AsmPlanned::LimitsFits
                | AsmPlanned::ToleranceCalc
                | AsmPlanned::ToleranceAnalysis
                | AsmPlanned::SeparatedHub
                | AsmPlanned::SlottedHub
                | AsmPlanned::DrumBrake
                | AsmPlanned::DiscBrake
                | AsmPlanned::ConeBrake
                | AsmPlanned::BandBrake
                | AsmPlanned::BearingCalc
        )
    }

    #[cfg(test)]
    pub const ALL: [AsmPlanned; 69] = {
        use AsmPlanned::*;
        [
            PlaceFromLibrary,
            ChangeSize,
            PlaceImported,
            Create,
            Pattern,
            Mirror,
            Copy,
            Replace,
            MakeLayout,
            Simplify,
            DerivedSubstitutes,
            Interference,
            CreateAssemblyFamily,
            BoltedConnection,
            ClevisPin,
            SecurePin,
            RadialPin,
            InsertFrame,
            FrameChange,
            EndCap,
            Miter,
            CornerJoint,
            TrimExtend,
            Notch,
            LengthenShorten,
            RemoveEndTreatments,
            Reuse,
            ChangeReuse,
            FrameMemberInfo,
            FrameRefresh,
            EditFrame,
            BeamColumn,
            Shaft,
            SpurGear,
            WormGear,
            BevelGear,
            Bearing,
            Key,
            VBelts,
            SyncBelts,
            RollerChains,
            DiscCam,
            LinearCam,
            CylindricalCam,
            InvoluteSplines,
            ParallelSplines,
            ORing,
            CompressionSpring,
            ExtensionSpring,
            TorsionSpring,
            BellevilleSpring,
            ButtWeld,
            FilletWeldPlane,
            FilletWeldSpatial,
            PlugWeld,
            SpotWeld,
            PressFit,
            ConeJoint,
            PowerScrew,
            LimitsFits,
            ToleranceCalc,
            ToleranceAnalysis,
            SeparatedHub,
            SlottedHub,
            DrumBrake,
            DiscBrake,
            ConeBrake,
            BandBrake,
            BearingCalc,
        ]
    };

    /// The panel's title (Inventor's command name).
    pub fn title(self) -> &'static str {
        use AsmPlanned::*;
        match self {
            PlaceFromLibrary => "Place from Library",
            ChangeSize => "Change Size",
            PlaceImported => "Place Imported CAD Files",
            Create => "Create In-Place Component",
            Pattern => "Pattern Component",
            Mirror => "Mirror Components",
            Copy => "Copy Components",
            Replace => "Replace Component",
            MakeLayout => "Make Layout",
            Simplify => "Simplify",
            DerivedSubstitutes => "Create Derived Substitutes",
            Interference => "Analyze Interference",
            CreateAssemblyFamily => "Create Assembly Family",
            BoltedConnection => "Bolted Connection",
            ClevisPin => "Clevis Pin",
            SecurePin => "Secure Pin",
            RadialPin => "Radial Pin",
            ButtWeld => "Butt Weld",
            FilletWeldPlane => "Fillet Weld (Plane)",
            FilletWeldSpatial => "Fillet Weld (Spatial)",
            PlugWeld => "Plug and Groove Weld",
            SpotWeld => "Spot Weld",
            PressFit => "Cylindrical Press Fit",
            ConeJoint => "Cone Joint",
            PowerScrew => "Power Screw",
            LimitsFits => "Limits and Fits",
            ToleranceCalc => "Tolerance Calculator",
            ToleranceAnalysis => "Tolerance Analysis",
            SeparatedHub => "Separated Hub Calculator",
            SlottedHub => "Slotted Hub Calculator",
            DrumBrake => "Drum Brake Calculator",
            DiscBrake => "Disc Brake Calculator",
            ConeBrake => "Cone Brake Calculator",
            BandBrake => "Band Brake Calculator",
            BearingCalc => "Bearing Calculator",
            InsertFrame => "Insert Frame",
            FrameChange => "Change",
            EndCap => "Insert End Cap",
            Miter => "Miter",
            CornerJoint => "Corner Joint",
            TrimExtend => "Trim/Extend To Face",
            Notch => "Notch",
            LengthenShorten => "Lengthen/Shorten Frame Member",
            RemoveEndTreatments => "Remove End Treatments",
            Reuse => "Reuse",
            ChangeReuse => "Change Reuse",
            FrameMemberInfo => "Frame Member Info",
            FrameRefresh => "Refresh",
            EditFrame => "Edit Frame",
            BeamColumn => "Beam and Column Calculator",
            Shaft => "Shaft",
            SpurGear => "Spur Gears",
            WormGear => "Worm Gear",
            BevelGear => "Bevel Gears",
            Bearing => "Bearing",
            Key => "Parallel Key",
            VBelts => "V-Belts",
            SyncBelts => "Synchronous Belts",
            RollerChains => "Roller Chains",
            DiscCam => "Disc Cam",
            LinearCam => "Linear Cam",
            CylindricalCam => "Cylindrical Cam",
            InvoluteSplines => "Involute Splines",
            ParallelSplines => "Parallel Splines",
            ORing => "O-Ring",
            CompressionSpring => "Compression Spring",
            ExtensionSpring => "Extension Spring",
            TorsionSpring => "Torsion Spring",
            BellevilleSpring => "Belleville Spring",
        }
    }

    /// The panel's icon (the command's own, `gui/icons.rs`).
    pub fn icon(self) -> Icon {
        use AsmPlanned::*;
        match self {
            PlaceFromLibrary => Icon::PlaceFromLibrary,
            ChangeSize => Icon::ChangeSize,
            PlaceImported => Icon::PlaceImported,
            Create => Icon::AsmCreate,
            Pattern => Icon::AsmPattern,
            Mirror => Icon::AsmMirror,
            Copy => Icon::AsmCopy,
            Replace => Icon::AsmReplace,
            MakeLayout => Icon::MakeLayout,
            Simplify => Icon::Simplify,
            DerivedSubstitutes => Icon::Substitutes,
            Interference => Icon::Interference,
            CreateAssemblyFamily => Icon::CreateAssemblyFamily,
            BoltedConnection => Icon::Bolt,
            ClevisPin => Icon::ClevisPin,
            SecurePin => Icon::SecurePin,
            RadialPin => Icon::RadialPin,
            ButtWeld => Icon::ButtWeld,
            FilletWeldPlane => Icon::FilletWeld,
            FilletWeldSpatial => Icon::FilletWeldSpatial,
            PlugWeld => Icon::PlugWeld,
            SpotWeld => Icon::SpotWeld,
            PressFit => Icon::PressFit,
            ConeJoint => Icon::ConeJoint,
            PowerScrew => Icon::PowerScrew,
            LimitsFits => Icon::LimitsFits,
            ToleranceCalc => Icon::ToleranceCalc,
            ToleranceAnalysis => Icon::ToleranceAnalysis,
            SeparatedHub => Icon::SeparatedHub,
            SlottedHub => Icon::SlottedHub,
            DrumBrake => Icon::DrumBrake,
            DiscBrake => Icon::DiscBrake,
            ConeBrake => Icon::ConeBrake,
            BandBrake => Icon::BandBrake,
            BearingCalc => Icon::BearingCalc,
            InsertFrame => Icon::InsertFrame,
            FrameChange => Icon::FrameChange,
            EndCap => Icon::EndCap,
            Miter => Icon::Miter,
            CornerJoint => Icon::CornerJoint,
            TrimExtend => Icon::TrimExtend,
            Notch => Icon::Notch,
            LengthenShorten => Icon::LengthenShorten,
            RemoveEndTreatments => Icon::RemoveEndTreatments,
            Reuse => Icon::FrameReuse,
            ChangeReuse => Icon::ChangeReuse,
            FrameMemberInfo => Icon::FrameInfo,
            FrameRefresh => Icon::FrameRefresh,
            EditFrame => Icon::EditFrame,
            BeamColumn => Icon::BeamColumn,
            Shaft => Icon::Shaft,
            SpurGear => Icon::SpurGear,
            WormGear => Icon::WormGear,
            BevelGear => Icon::BevelGear,
            Bearing => Icon::Bearing,
            Key => Icon::KeyJoint,
            VBelts => Icon::VBelt,
            SyncBelts => Icon::SyncBelt,
            RollerChains => Icon::Chain,
            DiscCam => Icon::DiscCam,
            LinearCam => Icon::LinearCam,
            CylindricalCam => Icon::CylCam,
            InvoluteSplines => Icon::InvSpline,
            ParallelSplines => Icon::ParSpline,
            ORing => Icon::ORing,
            CompressionSpring => Icon::CompSpring,
            ExtensionSpring => Icon::ExtSpring,
            TorsionSpring => Icon::TorsionSpring,
            BellevilleSpring => Icon::Belleville,
        }
    }

    /// The `docs/FEATURES.md` section its logic belongs to.
    pub fn section(self) -> &'static str {
        use AsmPlanned::*;
        match self {
            PlaceFromLibrary | ChangeSize | BoltedConnection | ClevisPin | SecurePin
            | RadialPin => "6.3",
            PlaceImported => "7.7",
            Create | MakeLayout => "3.10",
            Pattern | Mirror => "3.7",
            Copy | Replace => "3.8",
            Simplify | DerivedSubstitutes => "3.11",
            Interference | ToleranceAnalysis => "3.5",
            CreateAssemblyFamily => "5.7",
            InsertFrame | FrameChange | EndCap | Miter | CornerJoint | TrimExtend | Notch
            | LengthenShorten | RemoveEndTreatments | Reuse | ChangeReuse | FrameMemberInfo
            | FrameRefresh | EditFrame => "6.1",
            _ => "6.2",
        }
    }

    /// One line on what the command does (under the options).
    pub fn about(self) -> &'static str {
        use AsmPlanned::*;
        match self {
            PlaceFromLibrary => {
                "Places a standard part (bolt, nut, washer, profile) from the library."
            }
            ChangeSize => "Another size or level of detail for the selected library parts.",
            PlaceImported => {
                "Places a STEP file as a component: its assembly, or one multi-body part."
            }
            Create => {
                "A new part or subassembly made in place, its first sketch on a face or plane."
            }
            Pattern => {
                "Repeats components after a feature pattern, in rows and columns, about an axis, or at picked places."
            }
            Mirror => "Mirrors components about a plane: new mirrored files or reused instances.",
            Copy => "Copies components as new independent files or reused instances.",
            Replace => {
                "Swaps components for another file; relationships are kept where the geometry still exists."
            }
            MakeLayout => "A layout part with sketches for top-down design.",
            Simplify => {
                "A simplified part from the assembly: envelopes, fewer components and features."
            }
            DerivedSubstitutes => "A derived substitute part for each first-level subassembly.",
            Interference => "Finds the volumes where components overlap.",
            CreateAssemblyFamily => {
                "A family table of the assembly: members, components, parameters."
            }
            BoltedConnection => "A bolt, washers and a nut through holes drilled in the plates.",
            ClevisPin | SecurePin | RadialPin => "A pin from the library with its hole.",
            ButtWeld => {
                "Checks a butt weld's static strength: stresses in the weld against the material's allowable stress."
            }
            FilletWeldPlane => {
                "Checks a group of fillet welds loaded in their plane: forces and torque about the group's centroid."
            }
            FilletWeldSpatial => {
                "Checks a group of fillet welds loaded in and across their plane: bending as well as shear."
            }
            PlugWeld => "Checks plug or groove (slot) welds shearing across the joined plates.",
            SpotWeld => "Checks spot welds shearing between lapped sheets.",
            PressFit => {
                "A shaft pressed into a hub: the interference the load needs and the parts take, a fit, assembly temperatures."
            }
            ConeJoint => {
                "A hub drawn onto a tapered shaft: the axial force for the torque, pressure, self-locking."
            }
            PowerScrew => {
                "A screw and nut that turn torque into thrust: torques, efficiency, stresses, thread pressure, buckling."
            }
            LimitsFits => {
                "The limits of a hole and a shaft tolerance (ISO 286), the fit's clearance or interference."
            }
            ToleranceCalc => {
                "A chain of dimensions: the closing dimension's limits worst case and statistically, or the members' limits a required closing dimension needs."
            }
            ToleranceAnalysis => {
                "A stack of parallel faces across the assembly's components: the gap's limits worst case and statistically, each member's share."
            }
            SeparatedHub => {
                "A hub in two halves clamped on a shaft by bolts: the torque friction carries, the bore pressure, design of the hub length or the shaft."
            }
            SlottedHub => {
                "A slotted hub closed on a shaft by bolts across the slot: the torque friction carries, the bore pressure, design of the hub length or the shaft."
            }
            DrumBrake => {
                "Two shoes on a drum: braking torque, lever force, pressure, energy and stop time."
            }
            DiscBrake => {
                "Pads on a disc: braking torque, pad force, pressure, energy and stop time."
            }
            ConeBrake => {
                "A cone in its cup: braking torque, axial force, pressure, energy and stop time."
            }
            BandBrake => {
                "A band round a drum: braking torque, lever force, tensions, pressure, energy and stop time."
            }
            BearingCalc => {
                "A rolling bearing's equivalent load, rating life and static safety, without placing it."
            }
            InsertFrame => "Frame members along sketch lines or edges of a skeleton.",
            FrameChange => {
                "Changes the section, size, material or orientation of placed frame members."
            }
            EndCap => "A cap plate closing the end of a tube or beam member.",
            Miter => "Mitre cuts where two frame members meet.",
            CornerJoint => "Trims or extends two members to each other at a corner.",
            TrimExtend => "Trims or extends frame members to a model face.",
            Notch => "Cuts a member to the shape of the member it meets.",
            LengthenShorten => "Makes frame members longer or shorter at one or both ends.",
            RemoveEndTreatments => "Returns frame members to their inserted state without cuts.",
            Reuse => "Places the same member part on further skeleton lines of the same length.",
            ChangeReuse => "Changes the lines or placement of reused frame members.",
            FrameMemberInfo => "Section and physical properties of a frame member.",
            FrameRefresh => "Updates frame members after their library family changed.",
            EditFrame => "Places all members of a frame again and finishes its corners again.",
            BeamColumn => {
                "Checks a frame member as a beam (bending, deflection) or a column (buckling)."
            }
            Shaft => "A shaft from sections with chamfers, fillets, grooves, keyways and threads.",
            SpurGear => "A gear pair from module, number of teeth and pressure angle.",
            BevelGear => "A straight bevel gear pair on intersecting shafts.",
            WormGear => "A worm and its worm gear on crossed shafts at a right angle.",
            Bearing => "A rolling bearing from the library sized to a shaft.",
            Key => "A parallel key with its grooves in the shaft and the hub.",
            VBelts | SyncBelts | RollerChains => {
                "A belt or chain over pulleys or sprockets in one plane."
            }
            DiscCam | LinearCam | CylindricalCam => "A cam from a motion diagram and its follower.",
            InvoluteSplines | ParallelSplines => "A splined shaft and hub from the standard.",
            ORing => "An O-ring and its groove.",
            CompressionSpring | ExtensionSpring | TorsionSpring | BellevilleSpring => {
                "A spring between two planes along an axis."
            }
        }
    }

    /// The panel content: tabs and rows (spec 3.0 §3).
    /// Whether it is one of the design generators (Design tab: shafts,
    /// gears, bearings, keys, belts, cams, splines, seals, springs).
    pub fn is_generator(self) -> bool {
        use AsmPlanned::*;
        matches!(
            self,
            Shaft
                | SpurGear
                | WormGear
                | BevelGear
                | Bearing
                | Key
                | VBelts
                | SyncBelts
                | RollerChains
                | DiscCam
                | LinearCam
                | CylindricalCam
                | InvoluteSplines
                | ParallelSplines
                | ORing
                | ExtensionSpring
                | TorsionSpring
                | CompressionSpring
                | BellevilleSpring
        )
    }

    pub fn pages(self) -> &'static [Page] {
        use AsmPlanned::*;
        match self {
            ChangeSize => &[],
            PlaceFromLibrary => &[Page(
                "Place from Library",
                &[
                    Combo(
                        "Category View",
                        &[
                            "Fasteners",
                            "Shaft Parts",
                            "Structural Shapes",
                            "Other Parts",
                        ],
                        0,
                    ),
                    Combo(
                        "Family",
                        &[
                            "Hex Head Bolt",
                            "Socket Head Cap Screw",
                            "Hex Nut",
                            "Plain Washer",
                        ],
                        0,
                    ),
                    Combo("Standard", &["ISO", "DIN", "ANSI"], 0),
                    Head("Size"),
                    Combo("Thread Description", &["M6", "M8", "M10", "M12"], 1),
                    Num("Nominal Length", 30.0, " mm"),
                    Radio("Insert", &["As Standard", "As Custom"], 0),
                    Note("Needs the standard parts library (FEATURES 6.3)"),
                ],
            )],
            PlaceImported => &[Page(
                "Options",
                &[
                    Button("Browse..."),
                    Text("File", ""),
                    Radio("Import Type", &["Reference Model", "Convert Model"], 1),
                    Head("Object Filters"),
                    Check("Solids", true),
                    Check("Surfaces", true),
                    Check("Meshes", false),
                    Check("Graphical PMI", false),
                    Check("Wires", false),
                    Check("Work Features", false),
                    Check("Points", false),
                    Check("UCS", false),
                    Combo("Length Units", &["mm", "cm", "m", "in", "ft"], 0),
                    Head("Assembly"),
                    Radio(
                        "Import as",
                        &["Assembly", "Multi-body part", "Composite Part"],
                        0,
                    ),
                    Head("Part"),
                    Radio("Surfaces as", &["Composite", "Individual"], 1),
                    Check("Stitch", false),
                    Radio("Placement", &["At the origin", "Pick a point"], 0),
                ],
            )],
            Create => &[Page(
                "Create In-Place Component",
                &[
                    Text("New Component Name", "Part1"),
                    Combo(
                        "Template",
                        &[
                            "Standard (mm).ccpart",
                            "Sheet Metal (mm).ccpart",
                            "Standard (mm).ccasm",
                        ],
                        0,
                    ),
                    Button("Browse Templates..."),
                    Text("New File Location", "(the assembly's folder)"),
                    Combo("Store", &["Separate file", "In this file"], 0),
                    Combo("Default BOM Structure", BOM, 0),
                    Check("Virtual Component", false),
                    Check("Constrain sketch plane to selected face or plane", true),
                    Sel(
                        "plane",
                        "Sketch Plane",
                        "select a face or plane for the new component's first sketch",
                        PLANE,
                    ),
                ],
            )],
            Pattern => &[
                Page(
                    "Associative",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to pattern",
                            COMPONENTS,
                        ),
                        Sel(
                            "feature",
                            "Feature Pattern",
                            "select a feature pattern of a part",
                            FEATURE_FACE,
                        ),
                        Note("Count and spacing follow the feature pattern"),
                    ],
                ),
                Page(
                    "Rectangular",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to pattern",
                            COMPONENTS,
                        ),
                        Head("Column"),
                        Sel(
                            "column",
                            "Column Direction",
                            "select an edge or axis for the columns",
                            LINE,
                        ),
                        Check("Flip column", false),
                        Num("Column Count", 2.0, ""),
                        Num("Column Spacing", 2.0, " mm"),
                        Head("Row"),
                        Sel(
                            "row",
                            "Row Direction",
                            "select an edge or axis for the rows",
                            LINE,
                        ),
                        Check("Flip row", false),
                        Num("Row Count", 2.0, ""),
                        Num("Row Spacing", 2.0, " mm"),
                    ],
                ),
                Page(
                    "Circular",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to pattern",
                            COMPONENTS,
                        ),
                        Sel(
                            "axis",
                            "Rotation Axis",
                            "select an edge or axis to turn about",
                            LINE,
                        ),
                        Check("Flip", false),
                        Num("Count", 4.0, ""),
                        Num("Angle", 90.0, "°"),
                    ],
                ),
                Page(
                    "Placements",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to pattern",
                            COMPONENTS,
                        ),
                        Head("Reference"),
                        Sel(
                            "ref_plane",
                            "Reference Plane",
                            "select the plane the components sit on (a hole's rim gives plane and point)",
                            PLANE,
                        ),
                        Sel(
                            "ref_point",
                            "Start Point",
                            "select where the components sit now (vertex, hole rim or wall)",
                            START_POINT,
                        ),
                        Sel(
                            "ref_orient",
                            "Orientation",
                            "select an edge the components are turned by, or click the first place (optional)",
                            LINE,
                        ),
                        Head("Places"),
                        Sel(
                            "places",
                            "Places",
                            "click hole rims or points; a face sets the plane, an edge turns the last place",
                            PLACES,
                        ),
                        Note("A hole's rim is a whole place: plane, centre and axis"),
                        Note("No relationships are made; the copies follow their places"),
                    ],
                ),
                Page(
                    "Path",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to pattern",
                            COMPONENTS,
                        ),
                        Sel(
                            "path",
                            "Path",
                            "select the edge the copies follow (any curve)",
                            EDGE,
                        ),
                        Check("Flip", false),
                        Num("Count", 3.0, ""),
                        Num("Spacing", 50.0, " mm"),
                        Radio("Orientation", &["Identical", "Follow Path"], 0),
                        Note(
                            "Copies at equal lengths along the edge from its start; Follow Path turns them with it",
                        ),
                    ],
                ),
            ],
            Mirror => &[
                Page(
                    "Status",
                    // Inventor 2027.2's grouping: the selections and Create Mirror
                    // Pattern on top, then the Mirror and the Reuse options (spec 0.21 P12).
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to mirror",
                            COMPONENTS,
                        ),
                        Sel(
                            "plane",
                            "Mirror Plane",
                            "select a work plane, a planar face or an origin plane",
                            PLANE,
                        ),
                        Check("Create Mirror Pattern", false),
                        Head("Mirror"),
                        Radio("Status of all", STATUS, 0),
                        Check("Mirror Relationships", false),
                        Check("Ground New Components", false),
                        Check("Link Sheet Metal Styles", false),
                        Head("Reuse"),
                        Check("Reuse Standard Content and Factory Parts", true),
                        Button("Copy List of Unsuitable Components"),
                        Check("Preview Components", true),
                    ],
                ),
                Page(
                    "File Names",
                    &[
                        Note("New Name / File Location / status per component (after Next)"),
                        Check("Prefix", false),
                        Text("Prefix text", ""),
                        Check("Suffix", true),
                        Text("Suffix text", "_MIR"),
                        Check("Increment", false),
                        Combo(
                            "File Location",
                            &["Source Path", "Workspace", "User Path"],
                            0,
                        ),
                        Radio("Component Destination", DEST, 0),
                    ],
                ),
            ],
            Copy => &[
                Page(
                    "Status",
                    &[
                        Sel(
                            "components",
                            "Components",
                            "select the components to copy",
                            COMPONENTS,
                        ),
                        Radio("Status of all", &["Copy", "Reuse", "Exclude"], 0),
                        Check("Copy Relationships", true),
                        Check("Ground New Components", false),
                        Check("Reuse Standard Content and Factory Parts", true),
                    ],
                ),
                Page(
                    "File Names",
                    &[
                        Note("New Name / File Location / status per component (after Next)"),
                        Check("Prefix", false),
                        Text("Prefix text", ""),
                        Check("Suffix", true),
                        Text("Suffix text", "_CPY"),
                        Check("Increment", false),
                        Combo(
                            "File Location",
                            &["Source Path", "Workspace", "User Path"],
                            0,
                        ),
                        Radio("Component Destination", DEST, 0),
                    ],
                ),
            ],
            Replace => &[Page(
                "Replace",
                &[
                    Sel(
                        "components",
                        "Components",
                        "select the components to replace",
                        COMPONENTS,
                    ),
                    Check("Replace All occurrences", false),
                    Text("New Component", ""),
                    Button("Browse..."),
                    Note(
                        "Relationships are found again by their face names; missing ones become sick",
                    ),
                ],
            )],
            MakeLayout => &[Page(
                "Make Layout",
                &[
                    Text("Layout Name", "Layout1"),
                    Combo("Template", &["Standard (mm).ccpart"], 0),
                    Text("Location", "(the assembly's folder)"),
                ],
            )],
            Simplify => &[
                Page(
                    "Input",
                    &[
                        Combo(
                            "Preset",
                            &[
                                "No Simplification",
                                "Remove the least detail",
                                "Remove moderate detail",
                                "Remove the most detail",
                            ],
                            0,
                        ),
                        Combo("Model State", &["Primary"], 0),
                        Combo("View", &["Default"], 0),
                        Check("Associative", false),
                        Combo("Position", &["Primary"], 0),
                    ],
                ),
                Page(
                    "Envelopes",
                    &[
                        Radio(
                            "Replace with Envelopes",
                            &[
                                "None",
                                "All in One Envelope",
                                "Each Top Level Component",
                                "Each Part",
                            ],
                            0,
                        ),
                        Combo(
                            "Type",
                            &[
                                "Orthogonal Bounding Box",
                                "Oriented Minimum Bounding Box",
                                "Oriented Minimum Bounding Cylinder",
                            ],
                            0,
                        ),
                    ],
                ),
                Page(
                    "Components",
                    &[
                        Radio("Exclude parts", &["by selection", "by size"], 0),
                        Radio("Priority", &["Part Priority", "Component Priority"], 1),
                        Check("All Occurrences", false),
                        Sel(
                            "excluded",
                            "Components",
                            "select the components to leave out",
                            COMPONENTS,
                        ),
                        Num("Max. Diagonal", 10.0, " mm"),
                        Check("Auto-detect", false),
                        Button("View Included"),
                        Button("View Excluded"),
                    ],
                ),
                Page(
                    "Features",
                    &[
                        Combo("Holes", REMOVE, 0),
                        Num("Hole size", 10.0, " mm"),
                        Combo("Fillets", REMOVE, 0),
                        Num("Fillet size", 5.0, " mm"),
                        Combo("Chamfers", REMOVE, 0),
                        Num("Chamfer size", 5.0, " mm"),
                        Combo("Pockets", REMOVE, 0),
                        Num("Pocket size", 20.0, " mm"),
                        Combo("Embosses", REMOVE, 0),
                        Num("Emboss size", 20.0, " mm"),
                        Combo("Tunnels", REMOVE, 0),
                        Check("Highlight", false),
                    ],
                ),
                Page(
                    "Output",
                    &[
                        Radio("Type", &["New Part File", "Substitute"], 0),
                        Combo(
                            "Template",
                            &["Standard (mm).ccpart", "Sheet Metal (mm).ccpart"],
                            0,
                        ),
                        Text("Name", "Assembly1_Simplified"),
                        Text("Location", "(the assembly's folder)"),
                        Combo("BOM Structure", &["Normal", "Reference"], 0),
                        Combo(
                            "Style",
                            &[
                                "Single solid without seams",
                                "Single solid with seams",
                                "Maintain each solid",
                                "Single composite",
                            ],
                            0,
                        ),
                    ],
                ),
                Page(
                    "Advanced",
                    &[
                        Check("Break link", false),
                        Check("Suppress link", false),
                        Check("Rename", false),
                        Check("Fill internal voids", false),
                        Check("Remove internal parts", true),
                        Check("Link face color from source component", true),
                        Check("Make independent bodies on failed Boolean", false),
                    ],
                ),
            ],
            DerivedSubstitutes => &[Page(
                "Create Derived Substitutes",
                &[
                    Note("Each first-level subassembly with its proposed file name and location"),
                    Radio("Naming", &["Suffix", "Prefix"], 0),
                    Text("Text", "_SUB"),
                    Combo("Template", &["Standard (mm).ccpart"], 0),
                ],
            )],
            Interference => &[Page(
                "Interference Analysis",
                &[
                    Sel(
                        "set1",
                        "Define Set #1",
                        "select the components of the first set",
                        COMPONENTS,
                    ),
                    Sel(
                        "set2",
                        "Define Set #2",
                        "select the components of the second set (empty: within set #1)",
                        COMPONENTS,
                    ),
                    Check("Treat subassemblies as components", false),
                    Check("Use precise thread analysis", true),
                    Note(
                        "OK lists the overlaps: components, volume, centroid; filters, Ignore, Copy to Clipboard",
                    ),
                ],
            )],
            CreateAssemblyFamily => &[
                Page(
                    "Components",
                    &[
                        Note("Include / exclude components per member"),
                        Button("Add Member"),
                    ],
                ),
                Page(
                    "Parameters",
                    &[Note(
                        "Parameters of the assembly and its components as columns",
                    )],
                ),
                Page(
                    "Properties",
                    &[Note("Properties as columns (Part Number, Description…)")],
                ),
                Page(
                    "Work Features",
                    &[Note("Include / exclude work features per member")],
                ),
                Page(
                    "Other",
                    &[
                        Text("Member Name", "Assembly1-01"),
                        Text("Part Number", "Assembly1-01"),
                    ],
                ),
            ],
            BoltedConnection => &[
                Page(
                    "Design",
                    &[
                        Radio("Type", &["Through All", "Blind"], 0),
                        Combo("Placement", PLACEMENT, 0),
                        Sel(
                            "start",
                            "Start Plane",
                            "select the start plane (the bolt goes in from it), or a hole's rim",
                            BOLT_START,
                        ),
                        Sel(
                            "edge1",
                            "Linear Edge 1",
                            "select the first edge to dimension the hole from",
                            EDGE,
                        ),
                        Num("Distance 1", 10.0, " mm"),
                        Sel(
                            "edge2",
                            "Linear Edge 2",
                            "select the second edge to dimension the hole from",
                            EDGE,
                        ),
                        Num("Distance 2", 10.0, " mm"),
                        Num("Count 1", 1.0, ""),
                        Num("Spacing 1", 30.0, " mm"),
                        Num("Count 2", 1.0, ""),
                        Num("Spacing 2", 30.0, " mm"),
                        Sel(
                            "circle",
                            "Circular Reference",
                            "select circular edges (a bolt in each centre)",
                            BOLT_CIRCLE,
                        ),
                        Num("Count", 4.0, ""),
                        Num("Radius", 40.0, " mm"),
                        Num("Angle", 0.0, "°"),
                        Num("Span", 360.0, "°"),
                        Sel(
                            "point",
                            "Point",
                            "select work points (a circular edge: its centre)",
                            BOLT_POINT,
                        ),
                        Sel(
                            "hole",
                            "Existing Hole",
                            "select existing holes (their wall or rim; a bolt in each)",
                            BOLT_HOLE,
                        ),
                        Check("Follow Pattern", false),
                        Sel(
                            "end",
                            "Termination",
                            "select the end face (the nut side), or keep the one found",
                            BOLT_END,
                        ),
                        Sel(
                            "blind",
                            "Blind Start Plane",
                            "select the face where the threaded hole starts, or keep the one found",
                            BOLT_END,
                        ),
                        Head("Thread"),
                        Combo("Thread", &["ISO Metric profile"], 0),
                        Combo("Diameter", &["M8"], 0),
                        Combo("Hole Fit", &["Close", "Normal", "Loose"], 1),
                        Combo("Hole Type", &["Auto", "Drilled", "Counterbore"], 0),
                        Check("Lock Rotation", true),
                        Head("Fasteners"),
                        Combo("Standard", &["All"], 0),
                        Combo("Category", &["All"], 0),
                        Button("Click to add a fastener"),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Combo(
                            "Type of Strength Calculation",
                            &[
                                "Bolt Diameter Design",
                                "Bolt Number Design",
                                "Bolt Material Design",
                                "Check Calculation",
                            ],
                            3,
                        ),
                        Head("Loads"),
                        Num("Max. Axial Force", 2000.0, " N"),
                        Num("Max. Tangent Force", 0.0, " N"),
                        Num("Tightness Factor", 1.0, ""),
                        Combo("Force Input Factor", &["0.3", "0.5", "0.7", "1"], 1),
                        Num("Joint Friction Factor", 0.15, ""),
                        Num("Required Safety Factor", 1.5, ""),
                        Num("Preload Scatter", 25.0, " %"),
                        Head("Plates Material"),
                        Combo("Material", &["From the parts"], 0),
                        Num("Functional Width", 0.0, " mm"),
                        Head("Bolt"),
                        Num("Number of Bolts", 1.0, ""),
                        Combo("Bolt Material", super::bolted_calc::GRADE_NAMES, 5),
                        Num("Yield Strength", 640.0, " MPa"),
                        Num("Tensile Strength", 800.0, " MPa"),
                        Num("Allowable Thread Pressure", 160.0, " MPa"),
                        Num("Thread Friction Factor", 0.15, ""),
                        Num("Head Friction Factor", 0.15, ""),
                        Button("Calculate"),
                    ],
                ),
                Page(
                    "Fatigue Calculation",
                    &[
                        Check("Fatigue Calculation", false),
                        Combo(
                            "Load Type",
                            &["Pulsating (0 to max)", "Alternating (± max)"],
                            0,
                        ),
                        Num("Fatigue Limit", 400.0, " MPa"),
                        Num("Fatigue Stress Concentration", 3.0, ""),
                        Num("Required Fatigue Safety", 1.5, ""),
                        Button("Calculate"),
                    ],
                ),
            ],
            ClevisPin => super::pin_window::CLEVIS_PAGES,
            SecurePin => super::pin_window::SECURE_PAGES,
            RadialPin => super::pin_window::RADIAL_PAGES,
            ButtWeld => super::calc_window::BUTT_PAGES,
            FilletWeldPlane => super::calc_window::FILLET_PLANE_PAGES,
            FilletWeldSpatial => super::calc_window::FILLET_SPATIAL_PAGES,
            PlugWeld => super::calc_window::PLUG_PAGES,
            SpotWeld => super::calc_window::SPOT_PAGES,
            PressFit => super::calc_window::PRESS_PAGES,
            ConeJoint => super::calc_window::CONE_PAGES,
            PowerScrew => super::calc_window::SCREW_PAGES,
            LimitsFits => super::calc_window::FITS_PAGES,
            ToleranceCalc => super::mech_calc::TOLERANCE_PAGES,
            ToleranceAnalysis => super::mech_calc::STACK_PAGES,
            SeparatedHub => super::mech_calc::SPLIT_PAGES,
            SlottedHub => super::mech_calc::SLOTTED_PAGES,
            DrumBrake => super::mech_calc::DRUM_PAGES,
            DiscBrake => super::mech_calc::DISC_PAGES,
            ConeBrake => super::mech_calc::CONE_PAGES,
            BandBrake => super::mech_calc::BAND_PAGES,
            BearingCalc => super::mech_calc::BEARING_PAGES,
            InsertFrame => &[Page(
                "Insert",
                &[
                    Head("Input Geometry"),
                    Radio(
                        "Placement",
                        &["Insert Members on Edges", "Between Points"],
                        0,
                    ),
                    Combo("Select", &["Edge", "Face Edges", "Body Edges"], 0),
                    Sel(
                        "edges",
                        "Edges / Lines",
                        "select skeleton edges or sketch lines (Face Edges / Body Edges: click a face)",
                        SKELETON_OR_SOLID,
                    ),
                    Sel(
                        "points",
                        "Start / End Point",
                        "click near an end of an edge or sketch line for the start, then for the end (Between Points)",
                        POINT,
                    ),
                    Button("+ Add Set"),
                    Note(
                        "+ Add Set keeps these lines with the section below; pick more lines for another family or size, OK places every set in one frame.",
                    ),
                    Button("Flip Direction"),
                    Button("Copy Properties"),
                    Head("Frame Member"),
                    Combo("Category", &["Structural Shapes"], 0),
                    Button("Refresh Categories"),
                    // The section table's lists replace these (gui/frame.rs).
                    Combo("Standard", &["EN"], 0),
                    Combo("Family", &["Square hollow section (EN 10219)"], 0),
                    Combo("Size", &["20x20x2", "30x30x3", "40x40x3"], 2),
                    Combo(
                        "Material",
                        &[
                            "Steel S235",
                            "Steel S355",
                            "Stainless Steel 304",
                            "Aluminium 6061-T6",
                        ],
                        0,
                    ),
                    Combo(
                        "Appearance",
                        &["As Material", "Steel - galvanised", "Paint - red"],
                        0,
                    ),
                    Check("Merge Frame Members", false),
                    Check("Remove Overlapping Members", false),
                    Head("Corners"),
                    Combo(
                        "Corner Type",
                        &[
                            "None",
                            "Miter",
                            "Butt - first through",
                            "Butt - second through",
                            "Butt - longer through",
                            "Butt - shorter through",
                        ],
                        0,
                    ),
                    Num("Corner Gap", 0.0, " mm"),
                    Combo("T Joints", &["None", "Butt", "Notch"], 1),
                    Note(
                        "Corners of three or more members: the column runs through, the others stop at it.",
                    ),
                    Head("Orientation"),
                    Combo("Position", &["Center", "Inside", "Outside"], 0),
                    Combo("Level", &["Auto", "Top", "Bottom"], 0),
                    Combo(
                        "Anchor",
                        &[
                            "Center",
                            "Centroid",
                            "Top Left",
                            "Top",
                            "Top Right",
                            "Left",
                            "Right",
                            "Bottom Left",
                            "Bottom",
                            "Bottom Right",
                        ],
                        0,
                    ),
                    Num("Horizontal Offset", 0.0, " mm"),
                    Num("Vertical Offset", 0.0, " mm"),
                    Num("Rotation Angle", 0.0, "°"),
                    Check("Rotate Around Selected Point", false),
                    Check("Mirror", false),
                    Sel(
                        "align",
                        "Align",
                        "select an edge, face, axis, plane or sketch line the member follows (optional)",
                        ALIGN,
                    ),
                    Head("View"),
                    Button("Look At Manipulator"),
                    Button("Zoom to Manipulator"),
                    Button("Initial View"),
                    Head("Advanced Settings"),
                    Check("Apply Appearance to Part", false),
                    Check("Frame Member Naming dialog", true),
                    Note(
                        "The first Apply asks for the frame's file names (Create New Frame), the naming dialog for each new member's.",
                    ),
                ],
            )],
            FrameChange => &[Page(
                "Change",
                &[
                    Sel(
                        "members",
                        "Frame Members",
                        "select the frame members to change",
                        MEMBERS,
                    ),
                    Button("Flip Direction"),
                    Button("Copy Properties"),
                    Head("Frame Member"),
                    Combo("Category", &["Structural Shapes"], 0),
                    Button("Refresh Categories"),
                    // The section table's lists replace these (gui/frame.rs).
                    Combo("Standard", &["EN"], 0),
                    Combo("Family", &["Square hollow section (EN 10219)"], 0),
                    Combo("Size", &["20x20x2", "30x30x3", "40x40x3"], 2),
                    Combo(
                        "Material",
                        &[
                            "Steel S235",
                            "Steel S355",
                            "Stainless Steel 304",
                            "Aluminium 6061-T6",
                        ],
                        0,
                    ),
                    Combo(
                        "Appearance",
                        &["As Material", "Steel - galvanised", "Paint - red"],
                        0,
                    ),
                    Head("Orientation"),
                    Combo(
                        "Anchor",
                        &[
                            "Center",
                            "Centroid",
                            "Top Left",
                            "Top",
                            "Top Right",
                            "Left",
                            "Right",
                            "Bottom Left",
                            "Bottom",
                            "Bottom Right",
                        ],
                        0,
                    ),
                    Num("Horizontal Offset", 0.0, " mm"),
                    Num("Vertical Offset", 0.0, " mm"),
                    Num("Rotation Angle", 0.0, "°"),
                    Check("Rotate Around Selected Point", false),
                    Check("Mirror", false),
                    Sel(
                        "align",
                        "Align",
                        "select an edge, face, axis, plane or sketch line the member follows (optional)",
                        ALIGN,
                    ),
                    Head("View"),
                    Button("Look At Manipulator"),
                    Button("Zoom to Manipulator"),
                    Button("Initial View"),
                    Head("Advanced Settings"),
                    Check("Apply Appearance to Part", false),
                    Note("End treatments of the changed members are kept and solved again."),
                ],
            )],
            EndCap => &[Page(
                "End Cap",
                &[
                    Sel(
                        "faces",
                        "Member End Faces",
                        "select the end faces of the frame members to cap",
                        END_FACE,
                    ),
                    Head("Behavior"),
                    Radio("Placement", &["Internal", "External"], 1),
                    Radio(
                        "Profile",
                        &["Filleted Corners", "Chamfered Corners", "Sharp Corners"],
                        0,
                    ),
                    Num("Thickness", 3.0, " mm"),
                    Radio("Offset Type", &["Distance", "Ratio"], 0),
                    Num("Edge Offset", 0.0, " mm"),
                    Head("Orientation"),
                    Num("Rotate", 0.0, "°"),
                    Num("Offset", 0.0, " mm"),
                    Head("Part Properties"),
                    Combo(
                        "Material",
                        &[
                            "Steel S235",
                            "Steel S355",
                            "Stainless Steel 304",
                            "Aluminium 6061-T6",
                        ],
                        0,
                    ),
                    Combo(
                        "Appearance",
                        &["As Material", "Steel - galvanised", "Paint - red"],
                        0,
                    ),
                    Head("View"),
                    Button("Look At Manipulator"),
                    Button("Zoom to Manipulator"),
                    Button("Initial View"),
                ],
            )],
            Miter => &[Page(
                "Miter",
                &[
                    Sel(
                        "members",
                        "Frame Members",
                        "select the two members to mitre (or several, a cut at each meeting)",
                        MEMBERS,
                    ),
                    Radio("Miter Type", &["Full Miter Cut", "Bisect Miter Cut"], 0),
                    Num("Distance", 0.0, " mm"),
                    Radio("Offset", &["Default", "Flipped", "Symmetric"], 0),
                    Head("Advanced Settings"),
                    Check("Delete existing end treatments", true),
                ],
            )],
            CornerJoint => &[Page(
                "Corner Joint",
                &[
                    Sel(
                        "first",
                        "First Member",
                        "select the first member (yellow)",
                        MEMBERS,
                    ),
                    Sel(
                        "second",
                        "Second Member",
                        "select the member trimmed or extended to it (blue)",
                        MEMBERS,
                    ),
                    Button("Flip Members"),
                    Num("Offset1", 0.0, " mm"),
                    Num("Offset2", 0.0, " mm"),
                    Head("Advanced Settings"),
                    Check("Delete existing end treatments", true),
                ],
            )],
            TrimExtend => &[Page(
                "Trim/Extend",
                &[
                    Sel(
                        "face",
                        "Face",
                        "select the model face to trim or extend to (planar or curved)",
                        TOOL_FACE,
                    ),
                    Sel(
                        "members",
                        "Frame Members",
                        "select the members to trim or extend",
                        MEMBERS,
                    ),
                    Button("Flip Face Normal"),
                    Num("Offset", 0.0, " mm"),
                    Check("Trim Selected Part", false),
                    Head("Advanced Settings"),
                    Check("Delete existing end treatments", true),
                    Note(
                        "The cut angles go into the member's custom properties CUTDETAIL1, CUTDETAIL2...",
                    ),
                ],
            )],
            Notch => &[Page(
                "Notch",
                &[
                    Sel(
                        "notched",
                        "Notched Members",
                        "select the members to notch",
                        MEMBERS,
                    ),
                    Sel(
                        "tools",
                        "Notching Members",
                        "select the members whose shape cuts the notch",
                        MEMBERS,
                    ),
                    Radio(
                        "Profile",
                        &[
                            "Basic Profile",
                            "Custom I Template",
                            "Custom C Template",
                            "Custom T Template",
                            "Custom Profile",
                        ],
                        0,
                    ),
                    Num("Offset", 0.0, " mm"),
                    Num("Flange Offset", 0.0, " mm"),
                    Num("Web Offset", 0.0, " mm"),
                    Check("Extend Notch Profile", false),
                    Check("Perpendicular Cut", false),
                    Head("Advanced Settings"),
                    Check("Delete existing end treatments", true),
                ],
            )],
            LengthenShorten => &[Page(
                "Lengthen/Shorten",
                &[
                    Sel(
                        "members",
                        "Frame Members",
                        "select the members near the end to change (a picked one again: its other end)",
                        MEMBERS,
                    ),
                    Radio(
                        "Offset Type",
                        &["Default", "Flipped", "Symmetric", "Asymmetric"],
                        0,
                    ),
                    Num("Offset", 0.0, " mm"),
                    Num("Offset 2", 0.0, " mm"),
                    Note("A positive offset lengthens the member, a negative one shortens it."),
                    Head("Advanced Settings"),
                    Check("Delete existing end treatments", true),
                ],
            )],
            RemoveEndTreatments => &[Page(
                "Remove End Treatments",
                &[
                    Sel(
                        "members",
                        "Frame Members",
                        "select the members to return to their inserted state",
                        MEMBERS,
                    ),
                    Note(
                        "Every mitre, corner joint, notch, trim and length change of the members is removed.",
                    ),
                ],
            )],
            Reuse => &[Page(
                "Reuse",
                &[
                    Sel(
                        "source",
                        "Source Member",
                        "select the member to reuse (a reused one finds its source)",
                        MEMBERS,
                    ),
                    Sel(
                        "edges",
                        "Edges / Lines",
                        "select skeleton lines of the same length (a window selects many)",
                        SKELETON,
                    ),
                    Button("Flip Direction"),
                    Head("Advanced Settings"),
                    Check("Apply Appearance to Part", false),
                    Note(
                        "Straight members only; end treatments of reused members are changed on the source.",
                    ),
                ],
            )],
            ChangeReuse => &[Page(
                "Change Reuse",
                &[
                    Sel(
                        "members",
                        "Reused Members",
                        "select the reused members to change",
                        MEMBERS,
                    ),
                    Sel(
                        "edges",
                        "Edges / Lines",
                        "select the skeleton lines they move to",
                        SKELETON,
                    ),
                    Button("Flip Direction"),
                    Head("Advanced Settings"),
                    Check("Apply Appearance to Part", false),
                    Note("Straight members only."),
                ],
            )],
            FrameMemberInfo => &[Page(
                "Frame Member Info",
                &[
                    Sel("member", "Frame Member", "select a frame member", MEMBERS),
                    Head("Member"),
                    Text("Family", ""),
                    Text("Size", ""),
                    Text("Material", ""),
                    Text("Length", ""),
                    Text("Mass", ""),
                    Head("Section"),
                    Text("Area", ""),
                    Text("Moment of Inertia Ix", ""),
                    Text("Moment of Inertia Iy", ""),
                    Text("Section Modulus Wx", ""),
                    Text("Section Modulus Wy", ""),
                    Text("Radius of Gyration rx", ""),
                    Text("Radius of Gyration ry", ""),
                    Text("Centroid", ""),
                ],
            )],
            EditFrame => &[Page(
                "Edit Frame",
                &[
                    Sel(
                        "members",
                        "Frame",
                        "select a member of the frame to edit",
                        MEMBERS,
                    ),
                    Head("Position"),
                    Combo("Position", &["Keep", "Center", "Inside", "Outside"], 0),
                    Combo("Level", &["Auto", "Top", "Bottom"], 0),
                    Head("Corners"),
                    Combo(
                        "Corner Type",
                        &[
                            "Keep",
                            "None",
                            "Miter",
                            "Butt - first through",
                            "Butt - second through",
                            "Butt - longer through",
                            "Butt - shorter through",
                        ],
                        0,
                    ),
                    Num("Corner Gap", 0.0, " mm"),
                    Combo("T Joints", &["None", "Butt", "Notch"], 1),
                    Note(
                        "A Corner Type other than Keep replaces the frame's Miter, Corner Joint and Notch treatments; Trim/Extend and Lengthen/Shorten stay.",
                    ),
                ],
            )],
            FrameRefresh => &[Page(
                "Refresh",
                &[
                    Sel(
                        "members",
                        "Frame Members",
                        "select the members to update (none = every member of the frame)",
                        MEMBERS,
                    ),
                    Note(
                        "Members whose family table or template changed in the library are rebuilt; a size no longer in the library keeps its data.",
                    ),
                ],
            )],
            BeamColumn => super::beam_window::PAGES,
            Shaft => &[Page(
                "Design",
                &[
                    Sel(
                        "axis",
                        "Axis",
                        "select an axis or cylindrical face for the shaft",
                        LINE,
                    ),
                    Sel(
                        "start",
                        "Start Plane",
                        "select the start plane (optional)",
                        PLANE,
                    ),
                    Check("Flip", false),
                    Head("Sections"),
                    Button("Insert Cylinder"),
                ],
            )],
            SpurGear => &[
                Page(
                    "Design",
                    &[
                        Head("Common"),
                        Combo(
                            "Design Guide",
                            &[
                                "Module",
                                "Number of Teeth",
                                "Center Distance",
                                "Total Unit Correction",
                            ],
                            0,
                        ),
                        Num("Desired Gear Ratio", 2.0, ""),
                        Num("Module", 2.0, " mm"),
                        Num("Center Distance", 60.0, " mm"),
                        Num("Pressure Angle", 20.0, "°"),
                        Num("Helix Angle", 0.0, "°"),
                        Check("Internal", false),
                        Combo("Size Type", &["Module", "Diametral Pitch"], 0),
                        Check("Helix Angle Flip", false),
                        Combo(
                            "Unit Correction Distribution",
                            &["In proportion to the teeth", "Equal", "User"],
                            0,
                        ),
                        Combo("Input Type", &["Number of Teeth", "Gear Ratio"], 0),
                        Head("Gear 1"),
                        Combo("Gear 1", SPUR_MODEL, 0),
                        Sel(
                            "cyl1",
                            "Cylindrical Face 1",
                            "select the first gear's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Sel(
                            "start1",
                            "Start Plane 1",
                            "select the first gear's start plane",
                            PLANE,
                        ),
                        Check("Flip 1", false),
                        Num("Number of Teeth 1", 20.0, ""),
                        Num("Facewidth 1", 20.0, " mm"),
                        Num("Unit Correction 1", 0.0, ""),
                        Head("Gear 2"),
                        Combo("Gear 2 Type", &["Gear", "Rack"], 0),
                        Combo("Gear 2", SPUR_MODEL, 0),
                        Sel(
                            "cyl2",
                            "Cylindrical Face 2",
                            "select the second gear's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Sel(
                            "start2",
                            "Start Plane 2",
                            "select the second gear's start plane",
                            PLANE,
                        ),
                        Check("Flip 2", false),
                        Num("Number of Teeth 2", 40.0, ""),
                        Num("Facewidth 2", 20.0, " mm"),
                        Num("Unit Correction 2", 0.0, ""),
                        Num("Rack Length", 200.0, " mm"),
                        Num("Rack Height", 20.0, " mm"),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Combo(
                            "Method of Strength Calculation",
                            &[
                                "Lewis / AGMA 218.01 per NASA RP-1152",
                                "ISO 6336",
                                "DIN 3990",
                                "ANSI/AGMA 2001",
                            ],
                            0,
                        ),
                        Combo(
                            "Type of Strength Calculation",
                            &["Check Calculation", "Material Design", "Geometry Design"],
                            0,
                        ),
                        Combo(
                            "Type of Load Calculation",
                            &[
                                "Torque from power and speed",
                                "Power from torque and speed",
                                "Speed from power and torque",
                            ],
                            0,
                        ),
                        Num("Power (kW)", 10.0, " kW"),
                        Num("Speed (rpm)", 1500.0, " rpm"),
                        Num("Efficiency", 0.98, ""),
                        Head("Material Values"),
                        Num("Allowable Contact Stress (MPa)", 1100.0, " MPa"),
                        Num("Modulus of Elasticity (MPa)", 206000.0, " MPa"),
                        Num("Poisson's Ratio", 0.3, ""),
                        Head("Bending (AGMA 218.01 per NASA RP-1152)"),
                        Num("Accuracy Level (AGMA)", 8.0, ""),
                        Check("Load at the Tip", false),
                        Num("Geometry Factor J (helical)", 0.35, ""),
                        Num("Application Factor Ka", 1.0, ""),
                        Num("Load Distribution Factor Km", 1.3, ""),
                        Num("Allowable Bending Stress (MPa)", 250.0, " MPa"),
                        Head("Surface Life (NASA RP-1152)"),
                        Num("Life Factor (material)", 1.0, ""),
                        Num("Reliability (%)", 90.0, " %"),
                        Num("Required Life (h)", 10000.0, " h"),
                        Head("Limit Values"),
                        Num("Minimal Safety Factor (bending)", 1.5, ""),
                        Button("Calculate"),
                    ],
                ),
            ],
            BevelGear => &[
                Page(
                    "Design",
                    &[
                        Head("Common"),
                        Num("Module", 3.0, " mm"),
                        Num("Shaft Angle", 90.0, "°"),
                        Num("Pressure Angle", 20.0, "°"),
                        Num("Facewidth", 20.0, " mm"),
                        Head("Gear 1"),
                        Combo("Gear 1", MODEL, 0),
                        Sel(
                            "cyl1",
                            "Cylindrical Face 1",
                            "select the first gear's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Sel(
                            "start1",
                            "Start Plane 1",
                            "select the first gear's start plane",
                            PLANE,
                        ),
                        Check("Flip 1", false),
                        Num("Number of Teeth 1", 20.0, ""),
                        Head("Gear 2"),
                        Combo("Gear 2", MODEL, 0),
                        Sel(
                            "cyl2",
                            "Cylindrical Face 2",
                            "select the second gear's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Num("Number of Teeth 2", 40.0, ""),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Num("Power (kW)", 5.0, " kW"),
                        Num("Speed (rpm)", 1500.0, " rpm"),
                        Head("Bending (AGMA 218.01 per NASA RP-1152)"),
                        Num("Accuracy Level (AGMA)", 8.0, ""),
                        Check("Load at the Tip", false),
                        Num("Application Factor Ka", 1.0, ""),
                        Num("Load Distribution Factor Km", 1.3, ""),
                        Num("Allowable Bending Stress (MPa)", 250.0, " MPa"),
                        Head("Surface Life (NASA RP-1152)"),
                        Num("Life Factor (material)", 1.0, ""),
                        Num("Reliability (%)", 90.0, " %"),
                        Num("Required Life (h)", 10000.0, " h"),
                        Head("Limit Values"),
                        Num("Minimal Safety Factor (bending)", 1.5, ""),
                        Button("Calculate"),
                    ],
                ),
            ],
            WormGear => &[
                Page(
                    "Design",
                    &[
                        Head("Common"),
                        Num("Module", 3.0, " mm"),
                        Num("Pressure Angle", 20.0, "°"),
                        Num("Diameter Factor", 10.0, ""),
                        Head("Worm"),
                        Combo("Worm", MODEL, 0),
                        Sel(
                            "cyl1",
                            "Cylindrical Face 1",
                            "select the worm's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Sel(
                            "start1",
                            "Start Plane 1",
                            "select the worm's start plane",
                            PLANE,
                        ),
                        Check("Flip 1", false),
                        Num("Number of Starts", 1.0, ""),
                        Combo("Hand", &["Right", "Left"], 0),
                        Num("Worm Length", 0.0, " mm"),
                        Head("Worm Gear"),
                        Combo("Worm Gear", MODEL, 0),
                        Sel(
                            "cyl2",
                            "Cylindrical Face 2",
                            "select the worm gear's cylindrical face or axis",
                            CYLINDER,
                        ),
                        Num("Number of Teeth 2", 30.0, ""),
                        Num("Facewidth 2", 24.0, " mm"),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Num("Power (kW)", 0.5, " kW"),
                        Num("Speed (rpm)", 1450.0, " rpm"),
                        Num("Friction Coefficient", 0.05, ""),
                        Head("Bending (AGMA 218.01 per NASA RP-1152)"),
                        Num("Accuracy Level (AGMA)", 8.0, ""),
                        Num("Application Factor Ka", 1.0, ""),
                        Num("Load Distribution Factor Km", 1.3, ""),
                        Num("Allowable Bending Stress (MPa)", 70.0, " MPa"),
                        Head("Limit Values"),
                        Num("Minimal Safety Factor (bending)", 1.5, ""),
                        Button("Calculate"),
                    ],
                ),
            ],
            Bearing => &[
                Page(
                    "Design",
                    &[
                        Sel(
                            "cyl",
                            "Cylindrical Face",
                            "select the shaft's cylindrical face",
                            CYLINDER,
                        ),
                        Sel("start", "Start Plane", "select the start plane", PLANE),
                        Sel(
                            "housing",
                            "Housing Bore",
                            "select the housing's bore (optional: the outside diameter and the seat's check)",
                            CYLINDER,
                        ),
                        Num("Diameter", 20.0, " mm"),
                        Num("Outside Diameter", 47.0, " mm"),
                        Num("Width", 14.0, " mm"),
                        Combo(
                            "Category",
                            &["Ball Bearings", "Roller Bearings", "Thrust Bearings"],
                            0,
                        ),
                        Note("The fitting bearings from the library are listed here"),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Combo(
                            "Method of Calculation",
                            &["Basic life per NASA RP-1105", "ISO 281", "ANSI/ABMA 9"],
                            0,
                        ),
                        Combo("Bearing Type", &["Ball", "Roller"], 0),
                        Num("Radial Load (N)", 2000.0, " N"),
                        Num("Axial Load (N)", 0.0, " N"),
                        Num("Speed (rpm)", 1500.0, " rpm"),
                        Num("Basic Dynamic Load Rating C (N)", 14000.0, " N"),
                        Num("Radial Factor X", 1.0, ""),
                        Num("Axial Factor Y", 0.0, ""),
                        Num("Life Adjustment Factors (D·E·F·G·H)", 1.0, ""),
                        Num("Required Reliability (%)", 90.0, " %"),
                        Num("Required Life (h)", 10000.0, " h"),
                        Num("Factor of Additional Forces", 1.0, ""),
                        Num("Operating Temperature (°C)", 80.0, " °C"),
                        Button("Calculate"),
                    ],
                ),
            ],
            Key => &[
                Page(
                    "Design",
                    &[
                        Combo("Key", &["ISO 2491 A", "DIN 6885 A"], 0),
                        Head("Shaft Groove"),
                        Combo("Shaft Groove Option", GROOVE_OPTION, 0),
                        Sel(
                            "shaft",
                            "Cylindrical Face",
                            "select the shaft's cylindrical face",
                            CYLINDER,
                        ),
                        Sel(
                            "start",
                            "Start Plane",
                            "select the start plane of the groove",
                            PLANE,
                        ),
                        Combo("Groove", &["Rounded ends", "Square ends"], 0),
                        Head("Hub Groove"),
                        Combo("Hub Groove Option", GROOVE_OPTION, 0),
                        Sel(
                            "hub",
                            "Hub Face",
                            "select the hub's cylindrical face",
                            CYLINDER,
                        ),
                        Num("Number of Keys", 1.0, ""),
                        Check("Flip Key", false),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Combo(
                            "Type of Strength Calculation",
                            &["Check Calculation", "Key Length Design"],
                            0,
                        ),
                        Num("Torque (N·m)", 100.0, " N·m"),
                        Num("Shaft Diameter", 40.0, " mm"),
                        Num("Key Length", 50.0, " mm"),
                        Num("Allowed Shear (MPa)", 80.0, " MPa"),
                        Num("Allowed Pressure (MPa)", 150.0, " MPa"),
                        Num("Allowed Pressure Hub (MPa)", 100.0, " MPa"),
                        Button("Calculate"),
                    ],
                ),
            ],
            DiscCam => super::cam_window::DISC_PAGES,
            LinearCam => super::cam_window::LINEAR_PAGES,
            CylindricalCam => super::cam_window::CYL_PAGES,
            VBelts => super::belt_window::V_PAGES,
            SyncBelts => super::belt_window::SYNC_PAGES,
            RollerChains => super::belt_window::CHAIN_PAGES,
            InvoluteSplines | ParallelSplines => &[Page(
                "Design",
                &[
                    Combo("Spline", &["ISO 4156", "DIN 5480", "ISO 14 (parallel)"], 0),
                    Sel(
                        "shaft",
                        "Shaft Groove",
                        "select the shaft's cylindrical face",
                        CYLINDER,
                    ),
                    Sel("start", "Start Plane", "select the start plane", PLANE),
                    Sel(
                        "hub",
                        "Hub Groove",
                        "select the hub's cylindrical face",
                        CYLINDER,
                    ),
                    Num("Spline Length", 30.0, " mm"),
                ],
            )],
            ORing => &[Page(
                "Design",
                &[
                    Sel(
                        "cyl",
                        "Cylindrical Face",
                        "select the cylindrical face of the seal",
                        CYLINDER,
                    ),
                    Sel("start", "Start Plane", "select the start plane", PLANE),
                    Radio("Groove", &["Radial outer", "Radial inner", "Axial"], 0),
                    Combo("O-Ring", &["ISO 3601-1"], 0),
                    Num("Offset", 5.0, " mm"),
                ],
            )],
            ExtensionSpring => super::spring_window::EXT_PAGES,
            TorsionSpring => super::spring_window::TOR_PAGES,
            BellevilleSpring => super::spring_window::BELL_PAGES,
            CompressionSpring => &[
                Page(
                    "Design",
                    &[
                        Sel(
                            "axis",
                            "Axis",
                            "select the spring's axis: a cylindrical face, circular edge or axis (optional)",
                            &[PickKind::Face, PickKind::Edge, PickKind::Axis],
                        ),
                        Sel("start", "Start Plane", "select the start plane", PLANE),
                        Sel("end", "End Plane", "select the end plane", PLANE),
                        Num("Wire Diameter", 2.0, " mm"),
                        Num("Outer Diameter", 20.0, " mm"),
                        Num("Free Length", 50.0, " mm"),
                        Num("Active Coils", 6.0, ""),
                        Head("Spring Start"),
                        Combo(
                            "Spring Start",
                            &["Closed", "Closed and Ground", "Open", "Open and Ground"],
                            1,
                        ),
                        Num("Closed Coils Start", 1.0, ""),
                        Num("Transition Coils Start", 0.5, ""),
                        Head("Spring End"),
                        Combo(
                            "Spring End",
                            &["Closed", "Closed and Ground", "Open", "Open and Ground"],
                            1,
                        ),
                        Num("Closed Coils End", 1.0, ""),
                        Num("Transition Coils End", 0.5, ""),
                    ],
                ),
                Page(
                    "Calculation",
                    &[
                        Combo(
                            "Type of Strength Calculation",
                            &[
                                "Spring Check",
                                "Work Forces Calculation",
                                "Assembly Dimensions Design",
                            ],
                            0,
                        ),
                        Num("Working Load (N)", 100.0, " N"),
                        Num("Minimum Load (N)", 50.0, " N"),
                        Num("Installed Length (mm)", 45.0, " mm"),
                        Num("Shear Modulus G (MPa)", 82_737.0, " MPa"),
                        Num("Allowed Stress (MPa)", 0.0, " MPa"),
                        Button("Calculate"),
                    ],
                ),
            ],
        }
    }
}

impl CadCraftApp {
    /// Opens the panel of planned assembly command `kind`; the selected
    /// components fill its first selector when it takes components (rule 17).
    pub(super) fn start_asm_planned(&mut self, kind: AsmPlanned) {
        self.asm.tool = None;
        // Edit Frame edits the whole frame in Insert Frame's full panel: the frame of the
        // selected member, else the first one (*Position and Corners...* is the short one).
        if kind == AsmPlanned::EditFrame {
            let all = self.frame_asm().and_then(|a| {
                let selected = self.frame_selected().first().copied();
                a.frames
                    .iter()
                    .find(|f| f.members.iter().any(|m| Some(m.occurrence) == selected))
                    .or(a.frames.first())
                    .map(|f| f.members.iter().map(|m| m.occurrence).collect::<Vec<u32>>())
            });
            match all {
                Some(ids) if !ids.is_empty() => {
                    self.edit_members_start(&ids);
                    return;
                }
                _ => {
                    self.file_status = Some(Err("Edit Frame: the assembly has no frame".into()));
                    return;
                }
            }
        }
        if kind == AsmPlanned::ChangeSize {
            let ids = self.asm.sel.clone();
            self.change_size_start(&ids);
            return;
        }
        if kind == AsmPlanned::PlaceFromLibrary {
            self.place_from_library();
            return;
        }
        let mut d = PartDialog::new(kind);
        super::bolted::start(&mut d);
        let defs = selector_defs(Planned::Asm(kind));
        if !self.frame_preselect(&mut d)
            && let Some(first) = defs.first()
            && first.3.contains(&PickKind::Body)
            && !self.asm.sel.is_empty()
        {
            let names: Vec<String> = self
                .asm
                .sel
                .iter()
                .filter_map(|&id| self.occurrence_label(id))
                .collect();
            d.picks.entry(first.0).or_default().extend(names);
            if let Some(next) = defs.get(1) {
                d.active = Some(next.0);
            }
        } else if matches!(
            kind,
            AsmPlanned::Pattern | AsmPlanned::Copy | AsmPlanned::Mirror
        ) && self.asm.sel.is_empty()
            && let Some(first) = defs.first()
        {
            // Members of a frame subassembly selected: they are the sources.
            let names: Vec<String> = self
                .frame_selected()
                .into_iter()
                .filter_map(|m| self.pattern_member_label(m))
                .collect();
            if !names.is_empty() {
                d.picks.entry(first.0).or_default().extend(names);
                if let Some(next) = defs.get(1) {
                    d.active = Some(next.0);
                }
            }
        }
        self.part_planned = Some(d);
    }

    pub(super) fn occurrence_label_pub(&self, id: u32) -> Option<String> {
        self.occurrence_label(id)
    }

    fn occurrence_label(&self, id: u32) -> Option<String> {
        self.assembly()?
            .find(id)
            .map(|o| format!("{} · component", o.name))
    }

    /// The component face / edge under `p` a selector of `kinds` takes
    /// (rule 19): `Err` with what is there when it takes none of it (`None`:
    /// nothing, or nothing worth a message).
    pub(super) fn planned_geom_at(
        &self,
        p: egui::Pos2,
        rect: egui::Rect,
        kinds: &[PickKind],
    ) -> Result<crate::assembly::GeomRef, Option<Box<crate::assembly::GeomRef>>> {
        use crate::assembly::relation::GeomRef;
        let face = kinds
            .iter()
            .any(|k| matches!(k, PickKind::Face | PickKind::PlanarFace));
        let edge = kinds
            .iter()
            .any(|k| matches!(k, PickKind::Edge | PickKind::StraightEdge));
        // An axis selector also takes a round face (its axis).
        let axis = kinds.contains(&PickKind::Axis);
        // Rule 19: what the selector does not take is never picked — no
        // faces for an edge / axis selector (a cylinder stands for its axis),
        // only straight edges for one that takes no curves.
        let (faces_too, straight_only) = geom_filter(kinds);
        let straight = |pts: &[crate::kernel::Point3]| !straight_only || pts.len() == 2;
        // A selector of faces only picks through the face picker: an edge a
        // few pixels away must not win over the face under the cursor
        // (Tolerance Analysis took a frame member's edge for its face).
        if face && !edge && !axis {
            return self.face_under_pub(p, rect).ok_or(None);
        }
        match self.geom_under_with(p, rect, &straight, faces_too) {
            Some(g @ GeomRef::Face { .. }) if face => Ok(g),
            Some(g @ GeomRef::Face { .. })
                if axis
                    && matches!(
                        self.asm_local_geom(&g),
                        Ok(crate::assembly::Geom::Cylinder { .. })
                    ) =>
            {
                Ok(g)
            }
            Some(g @ GeomRef::Edge { .. }) if edge => Ok(g),
            // A planar face under an axis selector: not taken, no message.
            Some(GeomRef::Face { .. }) if axis && !face => Err(None),
            other => Err(other.map(Box::new)),
        }
    }

    /// A design generator's picks in the view (rule 23): each selector's
    /// geometry in its colour while the panel is open (a face tinted, an
    /// edge or axis drawn, a plane as its square), a selector sharing
    /// another's pick shown with it, and what a click would take in the
    /// active selector's colour.
    pub(super) fn planned_picks_overlay(
        &self,
        painter: &egui::Painter,
        rect: egui::Rect,
        pointer: Option<egui::Pos2>,
    ) {
        let Some(d) = self.part_planned.as_ref().filter(|d| {
            matches!(d.kind, Planned::Asm(a) if a.is_generator())
                || super::calc_window::which_of(d).is_some()
        }) else {
            return;
        };
        for def in selector_defs(d.kind) {
            let key = def.0;
            if d.sel_hidden(key) {
                continue;
            }
            let col = d.sel_color(key);
            let own = d.refs.get(key).map_or(&[][..], Vec::as_slice);
            for g in own {
                self.draw_geom(painter, rect, g, col);
            }
            if own.is_empty()
                && d.shared_from(key).is_some()
                && let Some(g) = d.ref_of(key)
            {
                self.draw_geom(painter, rect, g, col.gamma_multiply(0.6));
            }
        }
        // Belts and chains: every other row's shaft too, a little fainter
        // (the Shaft selector holds only the current row's).
        let shaft = d.sel_color(super::belt_window::SHAFT);
        for (i, s) in d.belt.shafts.iter().enumerate() {
            if let Some((_, g)) = s
                && i != d.belt.current
                && d.belt.shaft_of(i).is_some()
            {
                self.draw_geom(painter, rect, g, shaft.gamma_multiply(0.6));
            }
        }
        // Their arm centres and sliding directions as well.
        let arm = d.sel_color(super::belt_window::ARM);
        let slide = d.sel_color(super::belt_window::SLIDE);
        use crate::design::belt_layout::Place;
        for (i, r) in d.belt.rows.iter().enumerate() {
            if i == d.belt.current {
                continue;
            }
            let (pick, col) = match r.place {
                Place::Rotation => (d.belt.arms.get(i), arm),
                Place::ControlledSliding => (d.belt.slides.get(i), slide),
                _ => continue,
            };
            if let Some(Some((_, g))) = pick {
                self.draw_geom(painter, rect, g, col.gamma_multiply(0.6));
            }
        }
        if let (Some(p), Some(cur)) = (pointer, d.flow().current())
            && let Ok(g) = self.planned_geom_at(p, rect, cur.accepts)
        {
            self.draw_geom(painter, rect, &g, d.sel_color(cur.key).gamma_multiply(0.75));
        }
    }

    /// A click in the assembly view while a planned panel is open: a
    /// component, or a face / edge of one, as the active selector takes.
    pub(super) fn asm_planned_click(&mut self, p: egui::Pos2, rect: egui::Rect) {
        // Edit Frame Members: the current member's anchor points first.
        if self.frame_anchor_click(p, rect) {
            return;
        }
        // Copy Properties of Insert Frame / Change: a member to copy from.
        if self.frame_copy_click(p, rect) {
            return;
        }
        // Insert Frame / Change: an anchor point of the section in the view.
        if self.frame_anchor_dot_click(p, rect) {
            return;
        }
        // Insert Frame's Between Points: ends of edges and sketch lines.
        if self.frame_between_click(p, rect) {
            return;
        }
        // Bolted Connection: the smart selectors (gui/bolted.rs).
        if self.bolt_click(p, rect) {
            return;
        }
        // Pattern at Placements: reference and places (gui/asm_pattern.rs).
        if self.pattern_place_click(p, rect) {
            return;
        }
        let Some(kinds) = self
            .part_planned
            .as_ref()
            .and_then(|d| d.flow().current().map(|s| s.accepts))
        else {
            return;
        };
        // Frame commands: a member selector takes only frame members.
        let member = self.frame_member_under(p, rect);
        if self.frame_member_click(member) {
            return;
        }
        if kinds.contains(&PickKind::Body) {
            // Pattern Component: a member of a frame subassembly is picked
            // itself, not the frame (spec 6.1 §3.14).
            if self.part_planned.as_ref().is_some_and(|d| {
                matches!(
                    d.kind,
                    Planned::Asm(AsmPlanned::Pattern | AsmPlanned::Copy | AsmPlanned::Mirror)
                )
            }) && let Some(w) = member.and_then(|(m, _)| self.pattern_member_label(m))
            {
                if let Some(d) = self.part_planned.as_mut() {
                    d.pick(w);
                }
                return;
            }
            let hit = self.asm_pick_pub(p, rect);
            let what = hit.and_then(|(h, _)| self.occurrence_label(h.occurrence));
            if let (Some(w), Some(d)) = (what, self.part_planned.as_mut()) {
                if let Some((_, at)) = hit {
                    d.clicks.push((w.clone(), [at.x, at.y, at.z]));
                }
                d.pick(w);
            }
            return;
        }
        // Insert Frame: a line of a component's sketch under the cursor.
        if self.frame_pick_sketch_line(p, rect) {
            return;
        }
        let g = match self.planned_geom_at(p, rect, kinds) {
            Ok(g) => g,
            Err(other) => {
                if let (Some(d), Some(s)) = (&self.part_planned, other) {
                    let what = self.geom_label(&s);
                    self.file_status = Some(Err(format!(
                        "{}: {what} cannot be used here",
                        d.kind.title()
                    )));
                }
                return;
            }
        };
        self.planned_take_ref(g);
    }

    /// Gives a component's geometry (a click in the view or an origin /
    /// work row of the browser) to the open planned panel's selector.
    pub(super) fn planned_take_ref(&mut self, g: crate::assembly::GeomRef) {
        use crate::assembly::relation::GeomRef;
        if self.pattern_places_active() {
            self.pattern_place_take(g);
            return;
        }
        let mut label = self.geom_label(&g);
        // Pattern's Feature Pattern row: the pattern's name, not the face.
        if self
            .part_planned
            .as_ref()
            .is_some_and(|d| d.active == Some("feature"))
        {
            let names = match &g {
                GeomRef::Face { name, .. } => vec![name.clone()],
                GeomRef::Edge { edge, .. } => edge.faces.to_vec(),
                _ => Vec::new(),
            };
            let found = self
                .geom_part(&g)
                .and_then(|(component, _)| {
                    self.with_part(component, |p| {
                        names
                            .iter()
                            .find_map(|n| crate::assembly::pattern::pattern_of_face(p, n))
                    })
                })
                .flatten();
            match found {
                Some(id) => label = format!("{id} · feature pattern"),
                None => {
                    self.file_status = Some(Err(
                        "Pattern Component: that face belongs to no feature pattern".into(),
                    ));
                    return;
                }
            }
        }
        let mode = match &self.part_planned {
            Some(d)
                if matches!(
                    d.kind,
                    Planned::Asm(
                        AsmPlanned::InsertFrame | AsmPlanned::Reuse | AsmPlanned::ChangeReuse
                    )
                ) && d.active == Some("edges") =>
            {
                Some(d.index(0, "Select"))
            }
            Some(_) => None,
            None => return,
        };
        if let Some(mode) = mode {
            let face = match &g {
                GeomRef::Face { name, .. } => Some(name.clone()),
                _ => None,
            };
            if mode == 0 {
                if face.is_some() {
                    self.file_status = Some(Err(
                        "Insert Frame: pick an edge, or set Select to Face Edges / Body Edges"
                            .into(),
                    ));
                } else if let Some(d) = self.part_planned.as_mut() {
                    d.pick_skeleton(label, crate::assembly::frame::Skeleton::Edge(g));
                }
                return;
            }
            // Face Edges: the clicked face's straight edges (an edge click:
            // that edge); Body Edges: every straight edge of the body.
            let only = if mode == 1 { face.clone() } else { None };
            if mode == 1 && only.is_none() {
                if let Some(d) = self.part_planned.as_mut() {
                    d.pick_skeleton(label, crate::assembly::frame::Skeleton::Edge(g));
                }
                return;
            }
            let (occurrence, sub) = (g.occurrence(), g.sub().to_vec());
            let edges = self
                .geom_part(&g)
                .and_then(|(c, _)| {
                    self.with_part(c, |p| super::frame::body_edges(p, &g, only.as_deref()))
                })
                .unwrap_or_default();
            let refs: Vec<GeomRef> = edges
                .into_iter()
                .map(|edge| GeomRef::Edge {
                    occurrence,
                    sub: sub.clone(),
                    edge,
                })
                .collect();
            let labels: Vec<String> = refs.iter().map(|r| self.geom_label(r)).collect();
            let Some(d) = self.part_planned.as_mut() else {
                return;
            };
            let mut added = 0;
            for (r, w) in refs.into_iter().zip(labels) {
                let s = crate::assembly::frame::Skeleton::Edge(r);
                if !d.skeletons.contains(&s) {
                    d.pick_skeleton(w, s);
                    added += 1;
                }
            }
            self.file_status = Some(Ok(format!("Insert Frame: {added} edge(s) added")));
            return;
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        // Pattern Component's directions and axis take one pick each, so do
        // Bolted Connection's selectors but its points.
        let single = (d.kind == Planned::Asm(AsmPlanned::Pattern)
            && matches!(d.active, Some("column" | "row" | "axis" | "feature")))
            || (super::bolted::is_bolted(d) && d.active != Some("point"));
        d.pick_ref(label, g, single);
    }
}

/// What a planned selector's view click looks for (rule 19): whether faces
/// are taken at all (a face selector, or an axis selector's round face), and
/// whether only straight edges are.
pub(super) fn geom_filter(kinds: &[PickKind]) -> (bool, bool) {
    let faces = kinds
        .iter()
        .any(|k| matches!(k, PickKind::Face | PickKind::PlanarFace | PickKind::Axis));
    let straight_only = kinds.contains(&PickKind::StraightEdge) && !kinds.contains(&PickKind::Edge);
    (faces, straight_only)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Rule 19: a direction selector (straight edges, axes) takes no planar
    /// face and no curve; a face selector takes faces; an edge selector curves.
    #[test]
    fn view_clicks_look_only_for_what_the_selector_takes() {
        assert_eq!(geom_filter(LINE), (true, true));
        assert_eq!(geom_filter(&[PickKind::StraightEdge]), (false, true));
        assert_eq!(geom_filter(EDGE), (false, false));
        assert_eq!(geom_filter(PLANE), (true, false));
    }
    use crate::gui::commands::COMMANDS;
    use crate::gui::ribbon::Action;

    /// Every planned assembly command has a panel, its own icon (not shared
    /// with the part's planned commands either), a registry command with an
    /// alias, and its FEATURES section exists.
    #[test]
    fn every_planned_assembly_command_has_a_panel_and_a_command() {
        let features = std::fs::read_to_string(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("docs/FEATURES.md"),
        )
        .unwrap_or_default();
        let mut icons: Vec<Icon> = super::super::part_planned::PartPlanned::ALL
            .iter()
            .map(|p| p.icon())
            .collect();
        for k in AsmPlanned::ALL {
            assert!(!k.title().is_empty() && !k.about().is_empty());
            assert!(!icons.contains(&k.icon()), "{} shares an icon", k.title());
            icons.push(k.icon());
            assert!(
                features.contains(&format!("## {} ", k.section())),
                "{}: no FEATURES section {}",
                k.title(),
                k.section()
            );
            for pg in k.pages() {
                assert!(!pg.1.is_empty(), "{} {}", k.title(), pg.0);
            }
            let d = PartDialog::new(k);
            assert!(d.prompt().starts_with(k.title()));
            let Some(cmd) = COMMANDS
                .iter()
                .find(|c| c.action == Some(Action::AsmPlanned(k)))
            else {
                panic!("{} has no command", k.title());
            };
            assert!(!cmd.aliases.is_empty(), "{} has no alias", cmd.id);
            assert_eq!(cmd.icon, k.icon(), "{}", cmd.id);
        }
    }

    /// Pattern Component's panel gives its numbers, check boxes and the
    /// geometry of its picks; a direction takes one pick (a new one
    /// replaces it), and clearing a pick drops its geometry with it.
    #[test]
    fn pattern_panel_values_and_geometry() {
        use crate::assembly::relation::{ASSEMBLY, GeomRef, OriginItem};
        let mut d = PartDialog::new(AsmPlanned::Pattern);
        assert_eq!(d.num(1, "Column Count"), Some(2.0));
        assert_eq!(d.num(2, "Angle"), Some(90.0));
        d.set_num(1, "Column Count", 5.0);
        d.set_check(2, "Flip", true);
        assert_eq!(d.num(1, "Column Count"), Some(5.0));
        assert!(d.check(2, "Flip") && !d.check(1, "Flip row"));
        let axis = |item| GeomRef::Origin {
            sub: Vec::new(),
            occurrence: ASSEMBLY,
            item,
        };
        d.set_tab(1);
        d.active = Some("column");
        d.pick_ref("X Axis".into(), axis(OriginItem::XAxis), true);
        assert_eq!(d.active, Some("row"), "on to the next empty selector");
        d.active = Some("column");
        d.pick_ref("Y Axis".into(), axis(OriginItem::YAxis), true);
        assert_eq!(d.refs["column"], vec![axis(OriginItem::YAxis)]);
        assert_eq!(d.picks_of("column"), ["Y Axis".to_owned()]);
        d.active = Some("column");
        d.pick("Y Axis".into());
        assert!(d.picks_of("column").is_empty() && d.refs["column"].is_empty());
    }

    /// Spur Gears: every axis and start-plane selector takes one pick (a new
    /// one replaces it and the next selector becomes active), the second
    /// gear's start plane is the first's until picked, and each pick has an
    /// icon for its row.
    #[test]
    fn gear_selectors_take_one_pick_and_share_the_start_plane() {
        use crate::assembly::relation::{ASSEMBLY, GeomRef, OriginItem};
        let plane = |item| GeomRef::Origin {
            sub: Vec::new(),
            occurrence: ASSEMBLY,
            item,
        };
        let face = |name: &str| GeomRef::Face {
            occurrence: 1,
            sub: Vec::new(),
            name: name.into(),
            hint: [0.0; 3],
        };
        let mut d = PartDialog::new(AsmPlanned::SpurGear);
        for key in ["cyl1", "start1", "cyl2", "start2"] {
            assert!(d.single_key(key), "{key}");
        }
        assert!(!PartDialog::new(AsmPlanned::VBelts).single_key("pulleys"));
        d.active = Some("cyl1");
        d.pick_ref("Face A".into(), face("Ext1:Side"), false);
        assert_eq!(d.active, Some("start1"), "on to the next empty selector");
        d.active = Some("cyl1");
        d.pick_ref("Face B".into(), face("Ext2:Side"), false);
        assert_eq!(d.refs["cyl1"], vec![face("Ext2:Side")], "replaced");
        assert_eq!(d.picks_of("cyl1"), ["Face B".to_owned()]);
        assert_eq!(d.pick_icon("cyl1"), Some(Icon::Cylinder));
        // The start planes: Start Plane 2 follows Start Plane 1.
        assert_eq!(d.ref_of("start2"), None);
        d.active = Some("start1");
        d.pick_ref("XY Plane".into(), plane(OriginItem::XyPlane), false);
        d.active = Some("start1");
        d.pick_ref("XZ Plane".into(), plane(OriginItem::XzPlane), false);
        assert_eq!(d.refs["start1"], vec![plane(OriginItem::XzPlane)]);
        assert_eq!(d.ref_of("start2"), Some(&plane(OriginItem::XzPlane)));
        assert!(d.picks_of("start2").is_empty(), "nothing of its own");
        assert_eq!(d.pick_icon("start2"), Some(Icon::WorkPlane));
        d.active = Some("start2");
        d.pick_ref("YZ Plane".into(), plane(OriginItem::YzPlane), false);
        assert_eq!(d.ref_of("start2"), Some(&plane(OriginItem::YzPlane)));
        assert_eq!(d.ref_of("start1"), Some(&plane(OriginItem::XzPlane)));
        // Cleared again: back to the first gear's plane.
        d.clear_ref("start2");
        assert_eq!(d.ref_of("start2"), Some(&plane(OriginItem::XzPlane)));
        // Other panels share nothing.
        assert_eq!(PartDialog::new(AsmPlanned::Key).shared_from("start"), None);
    }

    /// Selector keys are unique within a panel, labels within a tab (a
    /// selector row's label is its widget id).
    #[test]
    fn selector_keys_are_unique() {
        for k in AsmPlanned::ALL {
            let defs = selector_defs(Planned::Asm(k));
            for (i, a) in defs.iter().enumerate() {
                assert!(
                    defs[i + 1..].iter().all(|b| b.0 != a.0),
                    "{}: key {}",
                    k.title(),
                    a.0
                );
            }
            for pg in k.pages() {
                let labels: Vec<&str> =
                    pg.1.iter()
                        .filter_map(|r| match *r {
                            Sel(_, l, ..) => Some(l),
                            _ => None,
                        })
                        .collect();
                for (i, l) in labels.iter().enumerate() {
                    assert!(
                        !labels[i + 1..].contains(l),
                        "{} {}: {l} twice",
                        k.title(),
                        pg.0
                    );
                }
            }
        }
    }

    /// Pattern: the components, then the feature pattern.
    #[test]
    fn pattern_advances_from_components() {
        let mut d = PartDialog::new(AsmPlanned::Pattern);
        assert_eq!(d.active, Some("components"));
        d.pick("bracket:1 · component".into());
        assert_eq!(d.active, Some("feature"));
    }
}
