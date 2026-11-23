//! Sheet metal parts (`docs/spec/5.6-sheet-metal.md`, stage S1): the
//! document's Sheet Metal Defaults (one rule: thickness, bend radius,
//! K-factor, reliefs, gap), the **Face** (a plate from a sketch profile)
//! and **Flange** (bends on sheet edges) features, and the flat pattern.
//! The sheet model itself is SolidCraft's, behind
//! `kernel::exact::sheet_metal`; regeneration keeps one model per sheet body
//! (`PartDocument::sheet_models`, runtime) next to the exact solids.

use serde::{Deserialize, Serialize};

use super::extrude::ProfileRef;
use crate::kernel::Real;
use crate::kernel::exact::sheet_metal as ksm;

/// Sheet Metal Defaults: the part's rule. `None` values follow the
/// thickness as Inventor's default rule does (`BendRadius = Thickness`…).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetMetalDefaults {
    /// Thickness (mm).
    pub thickness: Real,
    /// Inner bend radius (mm); `None`: the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend_radius: Option<Real>,
    /// K-factor of the linear unfold rule (0..1).
    #[serde(default = "k_default")]
    pub k_factor: Real,
    /// Bend relief width; `None`: the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief_width: Option<Real>,
    /// Bend relief depth; `None`: half the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relief_depth: Option<Real>,
    /// Corner relief size; `None`: four times the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_relief: Option<Real>,
    /// Gap between flanges meeting at a corner; `None`: the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Real>,
    /// The relief where two bends meet at a corner.
    #[serde(default, skip_serializing_if = "CornerRelief::is_default")]
    pub corner_shape: CornerRelief,
    /// The sheet metal rule these values were copied from (`sheet_rules`);
    /// the part keeps the values, so it builds the same without the table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rule: Option<String>,
}

/// Corner Relief Shape (Inventor's sheet rule; SolidWorks' Corner Relief
/// types): what is cut where two bends meet at a corner of the base.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CornerRelief {
    /// Round, the Corner Relief size across, centred on the corner.
    #[default]
    Round,
    /// Square, the Corner Relief size across.
    Square,
    /// Tear: no material removed; each bend tears straight to its panel.
    Tear,
    /// None: both bends end square at the corner (Trim to Bend).
    Trim,
}

/// Where a Round or Square corner relief is centred (Inventor's
/// `CornerReliefPlacementEnum`): where the two bends' centre lines cross
/// (its default; a cut-out through both bends, one clean outline in the
/// flat pattern) or at the base's vertex the two bends share (the bends
/// stop at the relief). Flanges saved before 2026-10-26 had the vertex.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ReliefPlacement {
    /// At the base's vertex (files made before the option).
    #[default]
    Vertex,
    /// Where the bends' centre lines cross.
    Intersection,
}

impl ReliefPlacement {
    /// Both, in menu order.
    pub const ALL: [ReliefPlacement; 2] = [ReliefPlacement::Intersection, ReliefPlacement::Vertex];

    /// Label (Corner section).
    pub fn label(self) -> &'static str {
        match self {
            ReliefPlacement::Intersection => "Bend Centerlines",
            ReliefPlacement::Vertex => "Base Vertex",
        }
    }
}

fn is_vertex(p: &ReliefPlacement) -> bool {
    *p == ReliefPlacement::Vertex
}

impl CornerRelief {
    /// Every shape, in menu order.
    pub const ALL: [CornerRelief; 4] = [
        CornerRelief::Round,
        CornerRelief::Square,
        CornerRelief::Tear,
        CornerRelief::Trim,
    ];

    /// Label (Defaults window).
    pub fn label(self) -> &'static str {
        match self {
            CornerRelief::Round => "Round",
            CornerRelief::Square => "Square",
            CornerRelief::Tear => "Tear",
            CornerRelief::Trim => "Trim to Bend",
        }
    }

    fn is_default(&self) -> bool {
        *self == CornerRelief::Round
    }

    pub(super) fn kernel_pub(self) -> ksm::CornerShape {
        self.kernel()
    }

    fn kernel(self) -> ksm::CornerShape {
        match self {
            CornerRelief::Round => ksm::CornerShape::Round,
            CornerRelief::Square => ksm::CornerShape::Rectangular,
            CornerRelief::Tear => ksm::CornerShape::Tear,
            CornerRelief::Trim => ksm::CornerShape::Notch,
        }
    }
}

fn k_default() -> Real {
    0.44
}

impl Default for SheetMetalDefaults {
    fn default() -> Self {
        Self {
            thickness: 2.0,
            bend_radius: None,
            k_factor: k_default(),
            relief_width: None,
            relief_depth: None,
            corner_relief: None,
            gap: None,
            corner_shape: CornerRelief::Round,
            rule: None,
        }
    }
}

impl SheetMetalDefaults {
    /// The values with their defaults filled in.
    pub fn values(&self) -> ksm::RuleValues {
        let t = self.thickness;
        ksm::RuleValues {
            thickness: t,
            k_factor: self.k_factor,
            bend_radius: self.bend_radius.unwrap_or(t),
            relief_width: self.relief_width.unwrap_or(t),
            relief_depth: self.relief_depth.unwrap_or(t * 0.5),
            corner_relief: self.corner_relief.unwrap_or(t * 4.0),
            gap: self.gap.unwrap_or(t),
            corner_shape: self.corner_shape.kernel(),
        }
    }

    /// Checks the rule (an error names what is wrong).
    pub fn validate(&self) -> Result<(), String> {
        let v = self.values();
        if !(v.thickness.is_finite() && v.thickness > 0.0) {
            return Err("the thickness must be positive".into());
        }
        if !(v.bend_radius.is_finite() && v.bend_radius > 0.0) {
            return Err("the bend radius must be positive".into());
        }
        if !(0.0..=1.0).contains(&v.k_factor) {
            return Err("the K-factor must be between 0 and 1".into());
        }
        Ok(())
    }
}

/// Face: a plate from closed profiles of a sketch, the rule's thickness
/// thick.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetFaceFeature {
    /// Immutable id (`Face1`): the sheet body's name and its faces' prefix.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The sketch.
    pub sketch: String,
    /// Its profile(s) (the first makes the sheet).
    pub profiles: Vec<ProfileRef>,
    /// The thickness on the other side of the sketch plane.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

/// Where a flange's bend lies against its edge (Inventor's Bend Position).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlangePosition {
    /// Inside of the base face extents: the base keeps its size.
    #[default]
    Inside,
    /// Outside of the base face extents: the bend starts at the edge.
    Outside,
    /// The bend centred on the edge.
    Middle,
}

impl FlangePosition {
    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            FlangePosition::Inside => "Inside of base face extents",
            FlangePosition::Outside => "Outside of base face extents",
            FlangePosition::Middle => "Bend centred on the edge",
        }
    }

    /// The kernel's value.
    pub(super) fn kernel_pub(self) -> ksm::BendPosition {
        match self {
            FlangePosition::Inside => ksm::BendPosition::Inside,
            FlangePosition::Outside => ksm::BendPosition::Outside,
            FlangePosition::Middle => ksm::BendPosition::Middle,
        }
    }
}

/// A sheet edge by the sheet's persistent edge name and a point near the
/// pick (part coordinates).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetEdge {
    /// The sheet's name of the edge.
    pub name: String,
    /// Where it was picked.
    pub hint: [Real; 3],
}

/// A Corner Override of a Flange (Inventor: Relief Override per corner): the
/// corner between its flanges on edges `a` and `b` (indices into its edges).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerOverride {
    /// The first flange's edge index (the one that overlaps with Overlap).
    pub a: usize,
    /// The other's.
    pub b: usize,
    /// The seam.
    pub seam: SeamType,
    /// The gap (`None`: the feature's or the rule's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Real>,
    /// Overlap: share of the thickness past the other's inner face.
    #[serde(default = "ratio_default", skip_serializing_if = "is_one")]
    pub ratio: Real,
}

/// What a sheet metal Cut removes (Inventor's Cut extents).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutExtent {
    /// Through the face the sketch lies on (Thickness).
    #[default]
    Thickness,
    /// `depth` into the material from that face.
    Distance,
    /// Through every wall along the sketch normal.
    ThroughAll,
    /// Up to a plane or planar face parallel to the sketch (format revision 52).
    To,
    /// Through the next wall along the direction (format revision 52).
    ToNext,
}

impl CutExtent {
    /// Every extent, in menu order.
    pub const ALL: [CutExtent; 5] = [
        CutExtent::Thickness,
        CutExtent::Distance,
        CutExtent::ThroughAll,
        CutExtent::To,
        CutExtent::ToNext,
    ];

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            CutExtent::Thickness => "Thickness",
            CutExtent::Distance => "Distance",
            CutExtent::ThroughAll => "Through All",
            CutExtent::To => "To",
            CutExtent::ToNext => "To Next",
        }
    }

    fn is_default(&self) -> bool {
        *self == CutExtent::Thickness
    }

    /// Whether the extent takes a Direction (Distance, Through All, To Next).
    pub fn has_direction(self) -> bool {
        matches!(
            self,
            CutExtent::Distance | CutExtent::ThroughAll | CutExtent::ToNext
        )
    }
}

/// Which way a sheet metal Cut goes from its sketch (Inventor's Direction).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CutDirection {
    /// Into the material: towards the nearest wall parallel to the sketch
    /// (the one it lies on).
    #[default]
    Default,
    /// The other way.
    Flipped,
    /// Both ways (Distance: half on each side).
    Symmetric,
}

impl CutDirection {
    /// Every direction, in panel order.
    pub const ALL: [CutDirection; 3] = [Self::Default, Self::Flipped, Self::Symmetric];

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Default",
            Self::Flipped => "Flipped",
            Self::Symmetric => "Symmetric",
        }
    }
}

/// Width Extents of a flange (Inventor: Edge / Width / Offset; SolidWorks:
/// Edit Flange Profile; Solid Edge: the flange's sides dragged): how much
/// of each picked edge the flange covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FlangeWidth {
    /// The whole edge.
    #[default]
    Edge,
    /// `width` long, `offset1` from the edge's start (or centred).
    Width,
    /// Held back `offset1` from the start and `offset2` from the end.
    Offset,
    /// Between two references (`from`, `to`: points or planes) projected
    /// onto the edge (Inventor's From/To; format revision 53).
    Between,
}

/// A reference a Flange's extent ends at: a point (vertex, edge midpoint,
/// work point) or a plane (planar face, work or origin plane) — Width
/// Extents Between and Height Extents To (format revision 53).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum FlangeRef {
    /// A point.
    Point(super::PointRef),
    /// A plane.
    Plane(super::PlaneRef),
}

impl FlangeWidth {
    /// Every kind, in menu order.
    pub const ALL: [FlangeWidth; 4] = [
        FlangeWidth::Edge,
        FlangeWidth::Width,
        FlangeWidth::Offset,
        FlangeWidth::Between,
    ];

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            FlangeWidth::Edge => "Edge",
            FlangeWidth::Width => "Width",
            FlangeWidth::Offset => "Offset",
            FlangeWidth::Between => "Between",
        }
    }

    fn is_edge(&self) -> bool {
        *self == FlangeWidth::Edge
    }
}

fn is_zero(v: &Real) -> bool {
    *v == 0.0
}

/// Flange: bends on sheet edges, all with one height and angle.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetFlangeFeature {
    /// Immutable id (`Flange1`).
    pub id: String,
    /// Display name.
    pub name: String,
    /// The sheet body (its Face's id).
    pub body: String,
    /// The edges.
    pub edges: Vec<SheetEdge>,
    /// Height to the outer face, from the virtual sharp (mm).
    pub height: Real,
    /// Bend angle (radians, 0..π).
    pub angle: Real,
    /// Bend radius; `None`: the rule's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<Real>,
    /// Bend Position.
    #[serde(default)]
    pub position: FlangePosition,
    /// The flange to the other side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// Width Extents.
    #[serde(default, skip_serializing_if = "FlangeWidth::is_edge")]
    pub extents: FlangeWidth,
    /// Offset from the edge's start (Width, Offset).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset1: Real,
    /// Offset from the edge's end (Offset).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub offset2: Real,
    /// The flange's width (Width).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub width: Real,
    /// Width centred on the edge (Width).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub centered: bool,
    /// Corner relief shape where two of its bends meet (`None`: the rule's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_shape: Option<CornerRelief>,
    /// Corner relief size (`None`: the rule's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_size: Option<Real>,
    /// Gap between its flanges at a corner (`None`: the rule's).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_gap: Option<Real>,
    /// Where its Round / Square corner reliefs are centred (new flanges:
    /// where the bend centre lines cross; old files: the base vertex).
    #[serde(default, skip_serializing_if = "is_vertex")]
    pub relief_placement: ReliefPlacement,
    /// Laser-ready corners (new flanges; files made before 2026-10-26 keep
    /// SolidCraft's): flanges on flanges meeting at a corner are mitred
    /// through their bends, and one narrower than the edge it stands on gets
    /// the rule's bend relief there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub laser_corners: bool,
    /// Corner Overrides: single corners between two of its flanges.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub seams: Vec<CornerOverride>,
    /// Between: where the flange starts along each edge; Width (not
    /// centred): the reference its Offset is measured from (none: the
    /// edge's start).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<FlangeRef>,
    /// Between: where it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<FlangeRef>,
    /// Height Extents To: the flange's outer face reaches this point or
    /// plane (the height is measured from the virtual sharp along the
    /// flange); `None`: Distance (`height`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height_to: Option<FlangeRef>,
    /// Further bends (SolidCraft's `then`): bend `k + 2` is a flange on the
    /// far edge of every panel of the bend before it, all in this feature.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<FlangeBend>,
    /// Equations of the fields (`height`, `angle`, `offset1`, `offset2`,
    /// `width`, a further bend's `height<k>` / `angle<k>`).
    #[serde(
        default,
        skip_serializing_if = "super::params::FeatureParams::is_empty"
    )]
    pub params: super::params::FeatureParams,
}

/// A further bend of a Flange: a flange of `height` at `angle` on the far
/// edge of the bend before it (SolidCraft's `then`; Inventor makes each a
/// Flange of its own).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlangeBend {
    /// Height to the outer face, from the virtual sharp (mm).
    pub height: Real,
    /// Bend angle (radians, 0..π).
    pub angle: Real,
    /// Turns the other way than the bend before it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
}

/// Most further bends one Flange may have (SolidCraft's limit).
pub const MAX_FLANGE_BENDS: usize = 16;

/// The parameter fields of further bend `k` (0-based; the feature's own
/// bend is bend 1, so these are `height2` / `angle2` …).
const BEND_FIELDS: [(&str, &str); MAX_FLANGE_BENDS] = [
    ("height2", "angle2"),
    ("height3", "angle3"),
    ("height4", "angle4"),
    ("height5", "angle5"),
    ("height6", "angle6"),
    ("height7", "angle7"),
    ("height8", "angle8"),
    ("height9", "angle9"),
    ("height10", "angle10"),
    ("height11", "angle11"),
    ("height12", "angle12"),
    ("height13", "angle13"),
    ("height14", "angle14"),
    ("height15", "angle15"),
    ("height16", "angle16"),
    ("height17", "angle17"),
];

/// The (height, angle) field names of further bend `k` (0-based).
pub fn bend_fields(k: usize) -> Option<(&'static str, &'static str)> {
    BEND_FIELDS.get(k).copied()
}

/// Which further bend (0-based) a field belongs to, and whether it is the
/// angle.
fn bend_field(field: &str) -> Option<(usize, bool)> {
    BEND_FIELDS.iter().enumerate().find_map(|(k, &(h, a))| {
        if field == h {
            Some((k, false))
        } else if field == a {
            Some((k, true))
        } else {
            None
        }
    })
}

impl SheetFlangeFeature {
    /// Its numeric fields (parameters).
    pub fn fields(&self) -> Vec<(&'static str, super::expr::Unit)> {
        use super::expr::Unit;
        let mut v = vec![("height", Unit::Mm), ("angle", Unit::Deg)];
        for (h, a) in BEND_FIELDS.iter().take(self.bends.len()) {
            v.extend([(*h, Unit::Mm), (*a, Unit::Deg)]);
        }
        match self.extents {
            FlangeWidth::Edge | FlangeWidth::Between => {}
            FlangeWidth::Width => {
                v.push(("width", Unit::Mm));
                if !self.centered {
                    v.push(("offset1", Unit::Mm));
                }
            }
            FlangeWidth::Offset => v.extend([("offset1", Unit::Mm), ("offset2", Unit::Mm)]),
        }
        v
    }

    /// Width from an offset measured from a reference (`from`, Inventor's
    /// offset reference): the flange starts `offset1` from where the
    /// reference lies along the edge (`at`, mm from the edge's start) and
    /// runs `width` towards the edge's farther end.
    pub fn width_from_reference(&self) -> bool {
        self.extents == FlangeWidth::Width && !self.centered && self.from.is_some()
    }

    /// The direction (+1 towards the edge's end, -1 towards its start) a
    /// Width measured from a reference at `at` runs on an edge `len` long.
    pub fn width_sense(at: Real, len: Real) -> Real {
        if at <= len * 0.5 { 1.0 } else { -1.0 }
    }

    /// [`Self::spans`] with the offset reference's place along the edge
    /// (`Some(at)` when [`Self::width_from_reference`]).
    pub fn spans_at(&self, len: Real, at: Option<Real>) -> Result<(Real, Real), String> {
        let Some(at) = at.filter(|_| self.width_from_reference()) else {
            return self.spans(len);
        };
        if self.width.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
            return Err("the flange's width must be positive".into());
        }
        let (lo, hi) = if Self::width_sense(at, len) > 0.0 {
            let lo = at + self.offset1;
            (lo, lo + self.width)
        } else {
            let hi = at - self.offset1;
            (hi - self.width, hi)
        };
        if !(lo >= -1e-6 && hi <= len + 1e-6 && hi - lo > 1e-6) {
            return Err(format!(
                "the width and offset from the reference do not fit the edge ({len:.3} mm long)"
            ));
        }
        Ok((lo.max(0.0), (len - hi).max(0.0)))
    }

    /// How far the flange stays off the start and end of an edge `len`
    /// long, or why it cannot (the error names the edge's length).
    pub fn spans(&self, len: Real) -> Result<(Real, Real), String> {
        let (a, b) = match self.extents {
            FlangeWidth::Edge => return Ok((0.0, 0.0)),
            FlangeWidth::Width if self.centered => {
                let rest = (len - self.width) * 0.5;
                (rest, rest)
            }
            FlangeWidth::Width => (self.offset1, len - self.offset1 - self.width),
            FlangeWidth::Offset => (self.offset1, self.offset2),
            FlangeWidth::Between => {
                return Err("select the two references the flange runs between".into());
            }
        };
        if self.extents == FlangeWidth::Width
            && self.width.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater)
        {
            return Err("the flange's width must be positive".into());
        }
        if !(a >= -1e-9 && b >= -1e-9 && a + b < len - 1e-6) {
            return Err(format!(
                "the width and offsets do not fit the edge ({len:.3} mm long)"
            ));
        }
        Ok((a.max(0.0), b.max(0.0)))
    }

    /// A field's value.
    pub fn value(&self, field: &str) -> Option<Real> {
        match field {
            "height" => Some(self.height),
            "angle" => Some(self.angle),
            "offset1" => Some(self.offset1),
            "offset2" => Some(self.offset2),
            "width" => Some(self.width),
            _ => {
                let (k, angle) = bend_field(field)?;
                let b = self.bends.get(k)?;
                Some(if angle { b.angle } else { b.height })
            }
        }
    }

    /// Sets a field.
    pub fn set(&mut self, field: &str, v: Real) {
        match field {
            "height" => self.height = v,
            "angle" => self.angle = v,
            "offset1" => self.offset1 = v,
            "offset2" => self.offset2 = v,
            "width" => self.width = v,
            _ => {
                if let Some((k, angle)) = bend_field(field)
                    && let Some(b) = self.bends.get_mut(k)
                {
                    if angle {
                        b.angle = v;
                    } else {
                        b.height = v;
                    }
                }
            }
        }
    }

    /// Adds a further bend after the last one (the same height and angle),
    /// unless there are [`MAX_FLANGE_BENDS`] already.
    pub fn add_bend(&mut self) -> bool {
        if self.bends.len() >= MAX_FLANGE_BENDS {
            return false;
        }
        let (height, angle) = self
            .bends
            .last()
            .map_or((self.height, self.angle), |b| (b.height, b.angle));
        self.bends.push(FlangeBend {
            height,
            angle,
            flip: false,
        });
        true
    }

    /// Removes further bend `k` (0-based); the equations of the bends after
    /// it move up with them.
    pub fn remove_bend(&mut self, k: usize) {
        if k >= self.bends.len() {
            return;
        }
        self.bends.remove(k);
        for j in k..MAX_FLANGE_BENDS {
            for pick in [0, 1] {
                let field = |i: usize| {
                    let (h, a) = BEND_FIELDS[i];
                    if pick == 0 { h } else { a }
                };
                let next = BEND_FIELDS.get(j + 1).map(|_| field(j + 1));
                let moved = next.and_then(|n| self.params.0.remove(n));
                match moved {
                    Some(p) => {
                        self.params.0.insert(field(j).to_owned(), p);
                    }
                    None => {
                        self.params.0.remove(field(j));
                    }
                }
            }
        }
    }

    /// A flange of `height` at 90° on `edges` of `body`.
    pub fn new(body: &str, edges: Vec<SheetEdge>, height: Real) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            body: body.to_owned(),
            edges,
            height,
            angle: std::f64::consts::FRAC_PI_2,
            radius: None,
            position: FlangePosition::Inside,
            flip: false,
            extents: FlangeWidth::Edge,
            offset1: 0.0,
            offset2: 0.0,
            width: 0.0,
            centered: false,
            corner_shape: None,
            corner_size: None,
            corner_gap: None,
            relief_placement: ReliefPlacement::Intersection,
            laser_corners: true,
            seams: Vec::new(),
            from: None,
            to: None,
            height_to: None,
            bends: Vec::new(),
            params: Default::default(),
        }
    }
}

/// Convert to Sheet Metal of a solid (SolidWorks' Convert to Sheet Metal,
/// Solid Edge's Transform to Sheet Metal; Inventor converts a thin part by
/// its base face): the face that stays put and the sharp edges that become
/// bends. A shelled body keeps its wall thickness; any other body becomes the
/// outside of a sheet of the rule's thickness. Edges between faces that are
/// not picked are cut open (rips).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetConvertFeature {
    /// Immutable id (`Convert1`): the prefix of the sheet's face names.
    pub id: String,
    /// Display name.
    pub name: String,
    /// The solid converted (its persistent name; the sheet keeps it).
    pub body: String,
    /// The fixed face.
    pub face: super::shell::FaceRef,
    /// The bend edges.
    pub bends: Vec<super::blend::EdgeRef>,
    /// The body is sheet metal already (an imported part): its round bends
    /// are found from the fixed face, `bends` stays empty (format revision
    /// 46; spec 5.6 §6.1e).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub recognize: bool,
}

impl SheetConvertFeature {
    /// One line for the browser's hover / Properties.
    pub fn describe(&self) -> String {
        if self.recognize {
            format!(
                "Convert {} to sheet metal (its round bends found)",
                self.body
            )
        } else {
            format!(
                "Convert {} to sheet metal ({} bends)",
                self.body,
                self.bends.len()
            )
        }
    }
}

/// Which way a Contour Flange's width runs from its sketch plane
/// (Inventor's Direction).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ContourDirection {
    /// Along the sketch normal.
    #[default]
    Default,
    /// Against the sketch normal.
    Flipped,
    /// Half each way.
    Symmetric,
    /// `width` along the normal, `width2` against it.
    Asymmetric,
}

impl ContourDirection {
    /// Every direction, in panel order.
    pub const ALL: [ContourDirection; 4] = [
        ContourDirection::Default,
        ContourDirection::Flipped,
        ContourDirection::Symmetric,
        ContourDirection::Asymmetric,
    ];

    fn is_default(&self) -> bool {
        *self == ContourDirection::Default
    }

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            ContourDirection::Default => "Default",
            ContourDirection::Flipped => "Flipped",
            ContourDirection::Symmetric => "Symmetric",
            ContourDirection::Asymmetric => "Asymmetric",
        }
    }

    /// The width's span along the sketch normal (from, to).
    pub fn span(self, width: Real, width2: Real) -> (Real, Real) {
        match self {
            ContourDirection::Default => (0.0, width),
            ContourDirection::Flipped => (-width, 0.0),
            ContourDirection::Symmetric => (-width / 2.0, width / 2.0),
            ContourDirection::Asymmetric => (-width2, width),
        }
    }
}

/// Where a Fold's sketch line lies in the bend (Inventor's Fold Location).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FoldLocation {
    /// The line is the bend's centre line.
    #[default]
    Centerline,
    /// The line is where the bend starts (on the fixed side).
    Start,
    /// The line is where the bend ends.
    End,
    /// The line is the mould line (the outer faces' intersection).
    Mould,
}

impl FoldLocation {
    /// Every location, in menu order.
    pub const ALL: [FoldLocation; 4] = [
        FoldLocation::Centerline,
        FoldLocation::Start,
        FoldLocation::End,
        FoldLocation::Mould,
    ];

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            FoldLocation::Centerline => "Centerline of Bend",
            FoldLocation::Start => "Start of Bend",
            FoldLocation::End => "End of Bend",
            FoldLocation::Mould => "Mould Line",
        }
    }

    pub(super) fn kernel(self) -> ksm::FoldLine {
        match self {
            FoldLocation::Centerline => ksm::FoldLine::Centerline,
            FoldLocation::Start => ksm::FoldLine::Start,
            FoldLocation::End => ksm::FoldLine::End,
            FoldLocation::Mould => ksm::FoldLine::Mould,
        }
    }
}

/// How Corner Seam closes a corner (Inventor's Seam types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SeamType {
    /// Symmetric Gap: both flanges stop half the gap from the plane between them.
    #[default]
    SymmetricGap,
    /// Overlap: the first flange runs over the second one's edge.
    Overlap,
    /// Reverse Overlap: the second flange over the first.
    ReverseOverlap,
}

impl SeamType {
    /// Every type, in menu order.
    pub const ALL: [SeamType; 3] = [
        SeamType::SymmetricGap,
        SeamType::Overlap,
        SeamType::ReverseOverlap,
    ];

    /// Label (panel).
    pub fn label(self) -> &'static str {
        match self {
            SeamType::SymmetricGap => "Symmetric Gap",
            SeamType::Overlap => "Overlap",
            SeamType::ReverseOverlap => "Reverse Overlap",
        }
    }

    pub(super) fn kernel(self) -> ksm::Seam {
        match self {
            SeamType::SymmetricGap => ksm::Seam::Gap,
            SeamType::Overlap => ksm::Seam::Overlap,
            SeamType::ReverseOverlap => ksm::Seam::ReverseOverlap,
        }
    }
}

fn ratio_default() -> Real {
    1.0
}

fn is_one(v: &Real) -> bool {
    *v == 1.0
}

/// A corner edge of a sheet (Corner Round / Corner Chamfer): the two rim
/// faces meeting there, by persistent name (`Face1:base:rim.L1`,
/// `Face1:Flange2.0:rim.far`), and a point on it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerEdge {
    /// The rim faces (Two Distances' Distance 1 runs along the first).
    pub faces: [String; 2],
    /// A point of the edge (the corner where the names find several).
    pub hint: [Real; 3],
}

/// One Corner Edge Set of a Corner Round: corners with one radius.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerSet {
    /// The corners.
    pub corners: Vec<CornerEdge>,
    /// The radius (mm).
    pub radius: Real,
}

/// Corner Chamfer's method.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ChamferMethod {
    /// The same distance along both edges.
    #[default]
    Distance,
    /// A distance along an edge and the angle to it.
    DistanceAngle,
    /// Distance 1 along the first face, Distance 2 along the second.
    TwoDistances,
}

impl ChamferMethod {
    fn is_default(&self) -> bool {
        *self == Self::Distance
    }
}

/// The field of each Corner Edge Set's radius (set 1 is `radius`).
pub const ROUND_FIELDS: [&str; 9] = [
    "radius", "radius2", "radius3", "radius4", "radius5", "radius6", "radius7", "radius8",
    "radius9",
];

/// Inventor's hem types (spec 5.6, Hem; format revision 43).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HemType {
    /// One 180° bend: Gap between the inner faces, Length.
    #[default]
    Single,
    /// A bend past 180° (Radius, Angle) and a run back towards the face.
    Teardrop,
    /// A bend (Radius, Angle) without a straight run.
    Rolled,
    /// Folded twice, three layers: Gap, Length.
    Double,
}

impl HemType {
    /// Every type in Inventor's order.
    pub const ALL: [HemType; 4] = [Self::Single, Self::Teardrop, Self::Rolled, Self::Double];

    /// The name in the panel.
    pub fn label(self) -> &'static str {
        match self {
            Self::Single => "Single",
            Self::Teardrop => "Teardrop",
            Self::Rolled => "Rolled",
            Self::Double => "Double",
        }
    }

    /// Whether it is given by Radius and Angle (else Gap and Length).
    pub fn by_radius(self) -> bool {
        matches!(self, Self::Teardrop | Self::Rolled)
    }
}

/// A Teardrop / Rolled hem's angle when none is given: 270°.
pub const HEM_ANGLE: Real = 1.5 * std::f64::consts::PI;

/// A corner between two flanges of a sheet (Corner Seam picks).
#[derive(Clone, Debug, PartialEq)]
pub struct SheetCorner {
    /// The sheet body.
    pub body: String,
    /// The first flange's tag (`Flange1.2`).
    pub a: String,
    /// The second's.
    pub b: String,
    /// The corner on the base.
    pub at: crate::kernel::Point3,
    /// The way the flanges rise.
    pub up: crate::kernel::Vector3,
}

/// The further sheet metal operations (stage S2), one feature type:
/// Hem, Fold, Contour Flange, Unfold / Refold and Cut.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind")]
pub enum SheetOp {
    /// Hem: folded back at each edge, of one of Inventor's types.
    Hem {
        /// The sheet body.
        body: String,
        /// The edges.
        edges: Vec<SheetEdge>,
        /// Length to the hem's outer face (mm).
        length: Real,
        /// Gap between the hem's inner faces (Single, Double); `None`: half
        /// the thickness. In a hem without `hem_type` (saved before format
        /// revision 43) it is the bend's inner radius, as it was built then.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<Real>,
        /// Folded to the other face.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        /// The type; `None`: a Single hem saved before revision 43 (its gap
        /// was the inner radius — old files keep their geometry).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hem_type: Option<HemType>,
        /// Inner bend radius (Teardrop, Rolled); `None`: the thickness.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<Real>,
        /// Turn (radians; Teardrop, Rolled); `None`: [`HEM_ANGLE`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        angle: Option<Real>,
    },
    /// Fold: bends the sheet along a sketch line on one of its faces.
    Fold {
        /// The sheet body.
        body: String,
        /// The sketch with the line.
        sketch: String,
        /// The line (sketch entity key).
        line: String,
        /// Bend angle (radians).
        angle: Real,
        /// Bend radius; `None`: the rule's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<Real>,
        /// Where the line lies in the bend.
        #[serde(default)]
        location: FoldLocation,
        /// The other way.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        /// The other side moves (by default the larger side stays).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip_side: bool,
    },
    /// Contour Flange: a new sheet from an open chain of sketch lines.
    Contour {
        /// The sketch.
        sketch: String,
        /// Width along the sketch normal (mm); Asymmetric: the first side.
        width: Real,
        /// The material on the other side of the chain (Position Flipped).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        /// Which way the width runs from the sketch plane.
        #[serde(default, skip_serializing_if = "ContourDirection::is_default")]
        direction: ContourDirection,
        /// Asymmetric: the width on the other side (mm).
        #[serde(default, skip_serializing_if = "is_zero")]
        width2: Real,
        /// The thickness centred on the chain (Position Symmetric).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        centered: bool,
    },
    /// Unfold: the whole sheet flat, or only the chosen bends; features after
    /// it work on the unfolded sheet.
    Unfold {
        /// The sheet body.
        body: String,
        /// The bends to unfold (their flanges' tags, `Flange1.2`); empty: the
        /// whole sheet (format revision 48 for chosen ones).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bends: Vec<String>,
        /// The Stationary Reference: the panel that keeps its place (`base`
        /// or a flange's tag); `None`: the base.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stationary: Option<String>,
    },
    /// Refold: back to the folded sheet (with what was cut while flat), or
    /// only the chosen unfolded bends.
    Refold {
        /// The sheet body.
        body: String,
        /// The unfolded bends to fold again; empty: all of them.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bends: Vec<String>,
    },
    /// Corner Seam: the corner between two flanges (by their tags) closed again.
    CornerSeam {
        /// The sheet body.
        body: String,
        /// The first flange (`Flange1.2`): the one that overlaps with Overlap.
        a: String,
        /// The second flange.
        b: String,
        /// The seam.
        #[serde(default)]
        seam: SeamType,
        /// The gap; `None`: the rule's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<Real>,
        /// Overlap: how much of the thickness the flange runs past the other's
        /// inner face (1 = flush with its outer face).
        #[serde(default = "ratio_default", skip_serializing_if = "is_one")]
        ratio: Real,
    },
    /// Cut: closed sketch profiles cut through the face their sketch lies on.
    Cut {
        /// The sketch.
        sketch: String,
        /// The profiles.
        profiles: Vec<ProfileRef>,
        /// How deep.
        #[serde(default, skip_serializing_if = "CutExtent::is_default")]
        extent: CutExtent,
        /// Depth for Distance (mm).
        #[serde(default, skip_serializing_if = "is_zero")]
        depth: Real,
        /// Cut Across Bend: the profile wraps across the bends past its face.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        across: bool,
        /// The Direction (format revision 52); `None`: a Cut saved before it
        /// (Distance from the face the sketch lies on, Through All every wall
        /// on both sides — old files keep their geometry).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<CutDirection>,
        /// To: the plane or planar face the cut ends at.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        to: Option<super::PlaneRef>,
    },
    /// Corner Round: corners through the thickness rounded, set by set.
    CornerRound {
        /// The sheet body.
        body: String,
        /// The Corner Edge Sets.
        sets: Vec<CornerSet>,
    },
    /// Corner Chamfer: corners through the thickness cut straight.
    CornerChamfer {
        /// The sheet body.
        body: String,
        /// The corners.
        corners: Vec<CornerEdge>,
        /// How the cut is given.
        #[serde(default, skip_serializing_if = "ChamferMethod::is_default")]
        method: ChamferMethod,
        /// Distance (mm); Two Distances: Distance 1.
        distance: Real,
        /// Distance and Angle: the angle (radians).
        #[serde(default, skip_serializing_if = "is_zero")]
        angle: Real,
        /// Two Distances: Distance 2 (mm).
        #[serde(default, skip_serializing_if = "is_zero")]
        distance2: Real,
        /// Two Distances: the distances swapped; Distance and Angle without
        /// an edge: measured from the second face.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        /// Distance and Angle: the rim face the angle is measured from.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<String>,
    },
    /// Bend: joins a second face's sheet to this one with material between
    /// an edge of each (format revision 45; spec 5.6 §6.1d).
    Bend {
        /// The sheet that keeps its name (the first edge's).
        body: String,
        /// The first edge.
        edge1: SheetEdge,
        /// The second face's sheet (it becomes part of `body`).
        other: String,
        /// The second edge (on `other`).
        edge2: SheetEdge,
        /// Parallel faces: how they are joined.
        #[serde(default, skip_serializing_if = "DoubleBendType::is_default")]
        double: DoubleBendType,
        /// Parallel faces: the first edge moves instead of the second.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip_fixed: bool,
        /// Inner bend radius (mm); `None`: the rule's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<Real>,
        /// Extend Bend *Aligned to Side Face*: edges of different lengths
        /// extend each face over its whole edge (default: only over the part
        /// both edges share, *Perpendicular to Side Face*).
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aligned: bool,
    },
    /// Rip (format revision 50): a gap through a face, or a bend's face
    /// removed, so that a closed shape can unfold.
    Rip {
        /// The sheet body.
        body: String,
        /// The face ripped.
        face: super::shell::FaceRef,
        /// Single Point, Point to Point or Face Extents.
        #[serde(default)]
        rip_type: RipType,
        /// The rip point (Single Point), or the start and end (Point to
        /// Point), in part coordinates.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        points: Vec<[Real; 3]>,
        /// The gap; `None`: the rule's (GapSize).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        gap: Option<Real>,
        /// Which side of the line the gap lies on.
        #[serde(default, skip_serializing_if = "RipSide::is_default")]
        side: RipSide,
    },
    /// Lofted Flange (format revision 56): a transition between the profiles
    /// of two sketches (lines and arcs, both open or both closed), smooth (Die
    /// Form) or of flat facets (Press Brake); the flat pattern is the strip
    /// developed.
    LoftedFlange {
        /// The first profile's sketch.
        sketch1: String,
        /// The second's.
        sketch2: String,
        /// Press Brake (facets with bend lines); otherwise Die Form.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        press_brake: bool,
        /// Press Brake: how arcs become facets.
        #[serde(default)]
        facet: FacetControl,
        /// Where the profiles lie in the thickness.
        #[serde(default, skip_serializing_if = "RipSide::is_default")]
        side: RipSide,
        /// Bend radius of the facets' bends (flat pattern notes); `None`: the rule's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<Real>,
    },
    /// Contour Roll (format revision 55): an open chain of sketch lines,
    /// thickened and bent at its corners, revolved about a line of the same
    /// sketch; its flat pattern is the chain developed, as long as the angle
    /// times the neutral radius.
    ContourRoll {
        /// The sketch.
        sketch: String,
        /// The axis: a line of the sketch (entity key; not part of the profile).
        axis: String,
        /// Rolled Angle (radians).
        angle: Real,
        /// The thickness: on the profile's default side, the other, or centred.
        #[serde(default, skip_serializing_if = "RipSide::is_default")]
        side: RipSide,
        /// The roll's direction about the axis: Default, Flipped, Both (half each way).
        #[serde(default, skip_serializing_if = "RipSide::is_default")]
        direction: RipSide,
        /// Unroll Method.
        #[serde(default)]
        unroll: RollMethod,
        /// Bend radius at the profile's corners; `None`: the rule's.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        radius: Option<Real>,
    },
}

/// How a Press Brake Lofted Flange splits its arcs into facets.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FacetControl {
    /// The chord stays this close to the arc (mm).
    ChordTolerance(Real),
    /// The chord turns at most this much from the arc's tangent (radians).
    FacetAngle(Real),
    /// No facet wider than this (mm).
    FacetDistance(Real),
}

impl Default for FacetControl {
    fn default() -> Self {
        Self::ChordTolerance(0.1)
    }
}

impl FacetControl {
    /// How many facets an arc of `radius` turning `sweep` gets.
    pub fn facets(self, radius: Real, sweep: Real) -> usize {
        let step = match self {
            Self::ChordTolerance(c) if c > 0.0 && c < radius => 2.0 * (1.0 - c / radius).acos(),
            Self::ChordTolerance(_) => std::f64::consts::PI,
            Self::FacetAngle(a) => 2.0 * a,
            Self::FacetDistance(d) => 2.0 * (d / (2.0 * radius)).min(1.0).asin(),
        };
        let step = step.max(1e-3);
        ((sweep.abs() / step).ceil() as usize).clamp(1, 720)
    }
}

/// A Contour Roll's Unroll Method: where its neutral cylinder lies.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum RollMethod {
    /// Through the section's centroid.
    #[default]
    CentroidCylinder,
    /// A line of the sketch, parallel to the axis (entity key).
    CustomCylinder {
        /// The line.
        line: String,
    },
    /// The unrolled length given.
    DevelopedLength {
        /// Length (mm).
        length: Real,
    },
    /// The neutral radius given.
    NeutralRadius {
        /// Radius (mm).
        radius: Real,
    },
    /// Inner radius + K · thickness (a profile of one line).
    KFactor {
        /// The K-factor.
        k: Real,
    },
}

/// Rip Type.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RipType {
    /// Across the face from a point on one of its edges, square to the edge.
    #[default]
    SinglePoint,
    /// Along the line from a start to an end point.
    PointToPoint,
    /// The whole face (a bend's round face) removed.
    FaceExtents,
}

/// The side of a rip's line its gap lies on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RipSide {
    /// Inventor's default side.
    #[default]
    Default,
    /// Flip Side: the other side.
    Flipped,
    /// Both Sides: centred on the line.
    Both,
}

impl RipSide {
    fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// The gap's span along the side direction (`ksm::RipKind`).
    pub fn span(self, gap: Real) -> (Real, Real) {
        match self {
            Self::Default => (0.0, gap),
            Self::Flipped => (-gap, 0.0),
            Self::Both => (-gap * 0.5, gap * 0.5),
        }
    }
}

impl SheetOp {
    /// Unfold of the whole sheet `body`.
    pub fn unfold(body: impl Into<String>) -> Self {
        SheetOp::Unfold {
            body: body.into(),
            bends: Vec::new(),
            stationary: None,
        }
    }

    /// Refold of the whole sheet `body`.
    pub fn refold(body: impl Into<String>) -> Self {
        SheetOp::Refold {
            body: body.into(),
            bends: Vec::new(),
        }
    }
}

/// Bend between parallel faces (Inventor's Double Bend).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DoubleBendType {
    /// Both edges stay; two opposite bends and a panel tangent to both (a Z).
    #[default]
    FixEdges,
    /// Two opposite 45° bends (a Z); one edge moves.
    Deg45,
    /// One 180° bend, half the gap between the inner faces (a U).
    FullRadius,
    /// Two 90° bends and a wall (a U).
    Deg90,
}

impl DoubleBendType {
    /// Every type in Inventor's order.
    pub const ALL: [DoubleBendType; 4] =
        [Self::FixEdges, Self::Deg45, Self::FullRadius, Self::Deg90];

    fn is_default(&self) -> bool {
        *self == Self::FixEdges
    }

    /// The name in the panel.
    pub fn label(self) -> &'static str {
        match self {
            Self::FixEdges => "Fix Edges",
            Self::Deg45 => "45 Degree",
            Self::FullRadius => "Full Radius",
            Self::Deg90 => "90 Degree",
        }
    }
}

/// A further sheet metal feature (`Hem1`, `Fold1`, `ContourFlange1`,
/// `Unfold1`, `Refold1`, `Cut1`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetOpFeature {
    /// Immutable id (faces and bends of the new panels are named after it).
    pub id: String,
    /// Display name.
    pub name: String,
    /// What it does.
    pub op: SheetOp,
    /// Equations of the fields (`length`, `gap`, `angle`, `width`).
    #[serde(
        default,
        skip_serializing_if = "super::params::FeatureParams::is_empty"
    )]
    pub params: super::params::FeatureParams,
}

impl SheetOpFeature {
    /// A feature of this kind (its id is given by `add_sheet_op`).
    pub fn new(op: SheetOp) -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            op,
            params: Default::default(),
        }
    }

    /// The command's name (the id's prefix).
    pub fn kind_name(&self) -> &'static str {
        match self.op {
            SheetOp::Hem { .. } => "Hem",
            SheetOp::Fold { .. } => "Fold",
            SheetOp::Contour { .. } => "ContourFlange",
            SheetOp::Unfold { .. } => "Unfold",
            SheetOp::Refold { .. } => "Refold",
            SheetOp::Cut { .. } => "Cut",
            SheetOp::CornerSeam { .. } => "CornerSeam",
            SheetOp::CornerRound { .. } => "CornerRound",
            SheetOp::CornerChamfer { .. } => "CornerChamfer",
            SheetOp::Bend { .. } => "Bend",
            SheetOp::Rip { .. } => "Rip",
            SheetOp::ContourRoll { .. } => "ContourRoll",
            SheetOp::LoftedFlange { .. } => "LoftedFlange",
        }
    }

    /// The sketch it uses.
    pub fn sketch(&self) -> Option<&str> {
        match &self.op {
            SheetOp::Fold { sketch, .. }
            | SheetOp::Contour { sketch, .. }
            | SheetOp::ContourRoll { sketch, .. }
            | SheetOp::Cut { sketch, .. } => Some(sketch),
            SheetOp::LoftedFlange { sketch1, .. } => Some(sketch1),
            _ => None,
        }
    }

    /// The body it creates (Contour Flange).
    pub fn creates_body(&self) -> bool {
        matches!(
            self.op,
            SheetOp::Contour { .. } | SheetOp::ContourRoll { .. } | SheetOp::LoftedFlange { .. }
        )
    }

    /// Its numeric fields (parameters).
    pub fn fields(&self) -> Vec<(&'static str, super::expr::Unit)> {
        use super::expr::Unit;
        match &self.op {
            SheetOp::Hem {
                gap,
                hem_type,
                radius,
                ..
            } => {
                if hem_type.is_some_and(HemType::by_radius) {
                    let mut v = vec![("angle", Unit::Deg)];
                    if radius.is_some() {
                        v.insert(0, ("radius", Unit::Mm));
                    }
                    return v;
                }
                let mut v = vec![("length", Unit::Mm)];
                if gap.is_some() {
                    v.push(("gap", Unit::Mm));
                }
                v
            }
            SheetOp::Fold { .. } => vec![("angle", Unit::Deg)],
            SheetOp::Contour {
                direction: ContourDirection::Asymmetric,
                ..
            } => vec![("width", Unit::Mm), ("width2", Unit::Mm)],
            SheetOp::Contour { .. } => vec![("width", Unit::Mm)],
            SheetOp::Cut {
                extent: CutExtent::Distance,
                across: false,
                ..
            } => vec![("depth", Unit::Mm)],
            SheetOp::CornerSeam { gap, .. } | SheetOp::Rip { gap, .. } => {
                if gap.is_some() {
                    vec![("gap", Unit::Mm)]
                } else {
                    Vec::new()
                }
            }
            SheetOp::CornerRound { sets, .. } => ROUND_FIELDS
                .iter()
                .take(sets.len())
                .map(|f| (*f, Unit::Mm))
                .collect(),
            SheetOp::Bend {
                radius: Some(_), ..
            } => vec![("radius", Unit::Mm)],
            SheetOp::CornerChamfer { method, .. } => match method {
                ChamferMethod::Distance => vec![("distance", Unit::Mm)],
                ChamferMethod::DistanceAngle => {
                    vec![("distance", Unit::Mm), ("angle", Unit::Deg)]
                }
                ChamferMethod::TwoDistances => {
                    vec![("distance", Unit::Mm), ("distance2", Unit::Mm)]
                }
            },
            _ => Vec::new(),
        }
    }

    /// A field's value.
    pub fn value(&self, field: &str) -> Option<Real> {
        match (&self.op, field) {
            (SheetOp::Hem { length, .. }, "length") => Some(*length),
            (SheetOp::Hem { gap, .. }, "gap") => *gap,
            (SheetOp::Hem { radius, .. }, "radius") => *radius,
            (SheetOp::Hem { angle, .. }, "angle") => Some(angle.unwrap_or(HEM_ANGLE)),
            (SheetOp::Fold { angle, .. }, "angle") => Some(*angle),
            (SheetOp::Contour { width, .. }, "width") => Some(*width),
            (SheetOp::Contour { width2, .. }, "width2") => Some(*width2),
            (SheetOp::Cut { depth, .. }, "depth") => Some(*depth),
            (SheetOp::CornerSeam { gap, .. }, "gap") => *gap,
            (SheetOp::Rip { gap, .. }, "gap") => *gap,
            (SheetOp::CornerRound { sets, .. }, f) => {
                let k = ROUND_FIELDS.iter().position(|x| *x == f)?;
                sets.get(k).map(|s| s.radius)
            }
            (SheetOp::Bend { radius, .. }, "radius") => *radius,
            (SheetOp::CornerChamfer { distance, .. }, "distance") => Some(*distance),
            (SheetOp::CornerChamfer { angle, .. }, "angle") => Some(*angle),
            (SheetOp::CornerChamfer { distance2, .. }, "distance2") => Some(*distance2),
            _ => None,
        }
    }

    /// Sets a field.
    pub fn set(&mut self, field: &str, v: Real) {
        match (&mut self.op, field) {
            (SheetOp::Hem { length, .. }, "length") => *length = v,
            (SheetOp::Hem { gap, .. }, "gap") => *gap = Some(v),
            (SheetOp::Hem { radius, .. }, "radius") => *radius = Some(v),
            (SheetOp::Hem { angle, .. }, "angle") => *angle = Some(v),
            (SheetOp::Fold { angle, .. }, "angle") => *angle = v,
            (SheetOp::Contour { width, .. }, "width") => *width = v,
            (SheetOp::Contour { width2, .. }, "width2") => *width2 = v,
            (SheetOp::Cut { depth, .. }, "depth") => *depth = v,
            (SheetOp::CornerSeam { gap, .. }, "gap") => *gap = Some(v),
            (SheetOp::Rip { gap, .. }, "gap") => *gap = Some(v),
            (SheetOp::CornerRound { sets, .. }, f) => {
                if let Some(s) = ROUND_FIELDS
                    .iter()
                    .position(|x| *x == f)
                    .and_then(|k| sets.get_mut(k))
                {
                    s.radius = v;
                }
            }
            (SheetOp::Bend { radius, .. }, "radius") => *radius = Some(v),
            (SheetOp::CornerChamfer { distance, .. }, "distance") => *distance = v,
            (SheetOp::CornerChamfer { angle, .. }, "angle") => *angle = v,
            (SheetOp::CornerChamfer { distance2, .. }, "distance2") => *distance2 = v,
            _ => {}
        }
    }

    /// One line for the browser's hover / Properties.
    pub fn describe(&self) -> String {
        match &self.op {
            SheetOp::Hem {
                edges,
                length,
                hem_type,
                radius,
                angle,
                ..
            } => {
                let t = hem_type.unwrap_or_default();
                if t.by_radius() {
                    let r = radius.map_or("R = Thickness".into(), |r| format!("R {r:.2} mm"));
                    format!(
                        "{} Hem on {} edge(s), {r}, {:.1}°",
                        t.label(),
                        edges.len(),
                        angle.unwrap_or(HEM_ANGLE).to_degrees()
                    )
                } else {
                    format!(
                        "{} Hem on {} edge(s), {length:.2} mm",
                        t.label(),
                        edges.len()
                    )
                }
            }
            SheetOp::Fold { angle, line, .. } => {
                format!("Fold along {line}, {:.1}°", angle.to_degrees())
            }
            SheetOp::Contour { sketch, width, .. } => {
                format!("Contour Flange of {sketch}, {width:.2} mm wide")
            }
            SheetOp::Unfold { body, bends, .. } if bends.is_empty() => format!("Unfold {body}"),
            SheetOp::Unfold { body, bends, .. } => {
                format!("Unfold {} bend(s) of {body}", bends.len())
            }
            SheetOp::Refold { body, bends } if bends.is_empty() => format!("Refold {body}"),
            SheetOp::Refold { body, bends } => format!("Refold {} bend(s) of {body}", bends.len()),
            SheetOp::Cut {
                sketch,
                extent,
                depth,
                across,
                direction,
                ..
            } => {
                let how = match (across, extent) {
                    (true, _) => "across bends".to_owned(),
                    (false, CutExtent::Thickness) => "through the sheet".to_owned(),
                    (false, CutExtent::Distance) => format!("{depth:.2} mm deep"),
                    (false, x) => x.label().to_owned(),
                };
                match direction {
                    Some(d) if extent.has_direction() && *d != CutDirection::Default && !across => {
                        format!("Cut of {sketch}, {how}, {}", d.label())
                    }
                    _ => format!("Cut of {sketch}, {how}"),
                }
            }
            SheetOp::CornerSeam { a, b, seam, .. } => {
                format!("Corner Seam {a} / {b}: {}", seam.label())
            }
            SheetOp::CornerRound { sets, .. } => {
                let n: usize = sets.iter().map(|s| s.corners.len()).sum();
                match sets.first() {
                    Some(s) if sets.len() == 1 => {
                        format!("Corner Round of {n} corner(s), R{:.2} mm", s.radius)
                    }
                    _ => format!("Corner Round of {n} corner(s) in {} sets", sets.len()),
                }
            }
            SheetOp::CornerChamfer {
                corners, distance, ..
            } => format!(
                "Corner Chamfer of {} corner(s), {distance:.2} mm",
                corners.len()
            ),
            SheetOp::Bend {
                edge1,
                edge2,
                radius,
                ..
            } => match radius {
                Some(r) => format!("Bend {} – {}, R{r:.2} mm", edge1.name, edge2.name),
                None => format!("Bend {} – {}", edge1.name, edge2.name),
            },
            SheetOp::Rip { face, rip_type, .. } => match rip_type {
                RipType::SinglePoint => format!("Rip of {} at a point", face.face),
                RipType::PointToPoint => format!("Rip of {} point to point", face.face),
                RipType::FaceExtents => format!("Rip: {} removed", face.face),
            },
            SheetOp::ContourRoll { sketch, angle, .. } => {
                format!("Contour Roll of {sketch}, {:.1}°", angle.to_degrees())
            }
            SheetOp::LoftedFlange {
                sketch1,
                sketch2,
                press_brake,
                ..
            } => format!(
                "Lofted Flange {sketch1} – {sketch2}, {}",
                if *press_brake {
                    "Press Brake"
                } else {
                    "Die Form"
                }
            ),
        }
    }
}

/// A sheet body's model with the face count the sheet steps left it with:
/// a Hole or Cut on it later is not in the model yet (stage S2), so a
/// further flange would drop it — that is refused.
#[derive(Clone, Debug)]
pub struct SheetState {
    /// The model.
    pub model: ksm::SheetModel,
    /// Faces of the solid when the last sheet step made it.
    pub faces: usize,
    /// The flat pattern, built on first use: the Flat Pattern view, its
    /// Properties, the BOM and drawings ask for it every frame (unfolding
    /// took 50–150 ms each time).
    flat: std::sync::OnceLock<Option<FlatPattern>>,
    /// The flat's extents, built on first use.
    extents: std::sync::OnceLock<Option<FlatExtents>>,
    /// The flat solid as our B-rep (the view's triangles), built on first use.
    flat_brep: std::sync::OnceLock<Option<crate::kernel::BRep>>,
    /// A converted shape that closes on itself: no flat pattern until a Rip
    /// opens it (`model` is then the sheet walked without the closing bends).
    pub closed: Option<std::sync::Arc<ClosedSheet>>,
    /// A Contour Roll or Lofted Flange: `model` is its flat pattern's (the
    /// profile developed), not its shape, so no further sheet feature works
    /// on it yet.
    pub rolled: bool,
    /// Bend lines of the flat the model does not hold (a Press Brake Lofted
    /// Flange's facet edges).
    pub extra_bends: Vec<ksm::BendLine>,
}

/// A converted sheet that closes on itself (spec 5.6 §6.1g): the body stays
/// as it was converted; a Rip finds the sheet again from it with its cut.
#[derive(Clone)]
pub struct ClosedSheet {
    /// The body as converted.
    pub solid: crate::kernel::exact::ExactSolid,
    /// A point on the base face.
    pub face: crate::kernel::Point3,
    /// The Convert's id (the panels' tags and face names).
    pub prefix: String,
    /// The rips so far.
    pub rips: Vec<ksm::Rip>,
    /// Bends that close a loop.
    pub loops: usize,
}

impl std::fmt::Debug for ClosedSheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClosedSheet")
            .field("prefix", &self.prefix)
            .field("rips", &self.rips)
            .field("loops", &self.loops)
            .finish()
    }
}

impl SheetState {
    /// A sheet step's result (flat caches empty).
    pub fn new(model: ksm::SheetModel, faces: usize) -> Self {
        Self {
            model,
            faces,
            flat: Default::default(),
            extents: Default::default(),
            flat_brep: Default::default(),
            closed: None,
            rolled: false,
            extra_bends: Vec::new(),
        }
    }

    /// The flat's bend lines.
    pub fn bend_lines(&self) -> Vec<ksm::BendLine> {
        let mut v = ksm::bends(&self.model);
        v.extend(self.extra_bends.iter().cloned());
        v
    }

    /// A Contour Roll's state: `model` gives its flat pattern only.
    pub fn rolled(model: ksm::SheetModel, faces: usize) -> Self {
        Self {
            rolled: true,
            ..Self::new(model, faces)
        }
    }

    /// Why no further sheet feature can work on this sheet (closed, rolled).
    pub fn blocked(&self) -> Option<String> {
        self.closed_note().or_else(|| {
            self.rolled.then(|| {
                "not yet: sheet metal features on a Contour Roll or Lofted Flange (its flat pattern works)".to_owned()
            })
        })
    }

    /// A converted sheet that closes on itself (no flat pattern).
    pub fn closed(model: ksm::SheetModel, faces: usize, closed: ClosedSheet) -> Self {
        Self {
            closed: Some(std::sync::Arc::new(closed)),
            ..Self::new(model, faces)
        }
    }

    /// Why this sheet has no flat pattern: it closes on itself.
    pub fn closed_note(&self) -> Option<String> {
        self.closed.as_ref().map(|c| {
            format!(
                "the sheet closes on itself ({} {} a loop): add a Rip to unfold it",
                c.loops,
                if c.loops == 1 {
                    "bend closes"
                } else {
                    "bends close"
                }
            )
        })
    }

    /// The flat solid of this sheet body (named `body`) as a B-rep, cached.
    pub fn flat_brep(&self, body: &str) -> Option<&crate::kernel::BRep> {
        self.flat_brep
            .get_or_init(|| {
                let f = self.flat(body)?;
                crate::kernel::exact::to_brep(std::slice::from_ref(&f.solid)).ok()
            })
            .as_ref()
    }

    /// The flat pattern of this sheet body (named `body`), cached.
    fn flat(&self, body: &str) -> Option<&FlatPattern> {
        self.flat
            .get_or_init(|| {
                if self.closed.is_some() {
                    return None;
                }
                Some(FlatPattern {
                    body: body.to_owned(),
                    size: ksm::flat_size(&self.model).ok()?,
                    bends: self.bend_lines(),
                    solid: ksm::flat_solid(&self.model, body).ok()?,
                })
            })
            .as_ref()
    }

    /// The flat's extents, cached.
    fn extents(&self) -> Option<FlatExtents> {
        *self.extents.get_or_init(|| {
            if self.closed.is_some() {
                return None;
            }
            let (a, b) = match self.flat.get() {
                Some(Some(f)) => f.size,
                _ => ksm::flat_size(&self.model).ok()?,
            };
            Some(FlatExtents {
                length: a.max(b),
                width: a.min(b),
                area: ksm::flat_area(&self.model).ok()?,
            })
        })
    }
}

/// The flat pattern of a sheet body.
#[derive(Clone, Debug)]
pub struct FlatPattern {
    /// The sheet body's name.
    pub body: String,
    /// Length and width of the flat (mm).
    pub size: (Real, Real),
    /// Its bend lines.
    pub bends: Vec<ksm::BendLine>,
    /// The flat solid (for the view).
    pub solid: crate::kernel::exact::ExactSolid,
}

/// A flat pattern's extents (Inventor's FLAT PATTERN EXTENTS LENGTH /
/// WIDTH / AREA): the material it needs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatExtents {
    /// Length (mm, the longer side of the box).
    pub length: Real,
    /// Width (mm).
    pub width: Real,
    /// Area of the flat (outlines minus cut-outs, mm²).
    pub area: Real,
}

/// A bend of the flat pattern in the part's coordinates (on the flat's top
/// face): its centre line and the two lines where the bend zone ends.
#[derive(Clone, Debug)]
pub struct FlatBendLines {
    /// The bend (angle, radius, up / down, allowance).
    pub bend: ksm::BendLine,
    /// Centre line.
    pub centre: [crate::kernel::Point3; 2],
    /// The bend zone's two edges (allowance / 2 each side).
    pub zone: [[crate::kernel::Point3; 2]; 2],
}

/// A minimal DXF (R12 entities) of a flat pattern: the loops' lines, arcs
/// and circles as LINE / ARC / CIRCLE (what a laser or CAM program expects;
/// a polyline of short chords is not an arc to them), other curves as open
/// POLYLINEs, bend lines as LINEs.
fn dxf(loops: &[Vec<ksm::FlatSeg>], bends: &[ksm::BendLine]) -> String {
    use std::fmt::Write;
    let mut s = String::new();
    let mut put = |code: i32, v: &str| {
        let _ = writeln!(s, "{code}\n{v}");
    };
    put(0, "SECTION");
    put(2, "TABLES");
    put(0, "TABLE");
    put(2, "LAYER");
    for (name, colour) in [("OUTER", "7"), ("BEND_UP", "3"), ("BEND_DOWN", "1")] {
        put(0, "LAYER");
        put(2, name);
        put(70, "0");
        put(62, colour);
        put(6, "CONTINUOUS");
    }
    put(0, "ENDTAB");
    put(0, "ENDSEC");
    put(0, "SECTION");
    put(2, "ENTITIES");
    let num = |v: Real| format!("{v:.6}");
    // DXF angles are degrees in [0, 360), arcs always counter-clockwise.
    let deg = |a: Real| {
        let d = a.to_degrees().rem_euclid(360.0);
        if d >= 360.0 - 1e-9 { 0.0 } else { d }
    };
    for seg in loops.iter().flatten() {
        match seg {
            ksm::FlatSeg::Line(a, b) => {
                put(0, "LINE");
                put(8, "OUTER");
                put(10, &num(a[0]));
                put(20, &num(a[1]));
                put(30, "0.0");
                put(11, &num(b[0]));
                put(21, &num(b[1]));
                put(31, "0.0");
            }
            ksm::FlatSeg::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let (a0, a1) = if *sweep >= 0.0 {
                    (*start, start + sweep)
                } else {
                    (start + sweep, *start)
                };
                put(0, "ARC");
                put(8, "OUTER");
                put(10, &num(center[0]));
                put(20, &num(center[1]));
                put(30, "0.0");
                put(40, &num(*radius));
                put(50, &num(deg(a0)));
                put(51, &num(deg(a1)));
            }
            ksm::FlatSeg::Circle { center, radius } => {
                put(0, "CIRCLE");
                put(8, "OUTER");
                put(10, &num(center[0]));
                put(20, &num(center[1]));
                put(30, "0.0");
                put(40, &num(*radius));
            }
            ksm::FlatSeg::Curve(pts) => {
                put(0, "POLYLINE");
                put(8, "OUTER");
                put(66, "1");
                put(10, "0.0");
                put(20, "0.0");
                put(30, "0.0");
                put(70, "0");
                for p in pts {
                    put(0, "VERTEX");
                    put(8, "OUTER");
                    put(10, &num(p[0]));
                    put(20, &num(p[1]));
                    put(30, "0.0");
                }
                put(0, "SEQEND");
            }
        }
    }
    for b in bends {
        put(0, "LINE");
        put(8, if b.up { "BEND_UP" } else { "BEND_DOWN" });
        put(10, &num(b.start[0]));
        put(20, &num(b.start[1]));
        put(30, "0.0");
        put(11, &num(b.end[0]));
        put(21, &num(b.end[1]));
        put(31, "0.0");
    }
    put(0, "ENDSEC");
    put(0, "EOF");
    s
}

/// The rule of a part: its defaults, or Inventor's default rule.
pub fn rule_of(part: &super::PartDocument) -> SheetMetalDefaults {
    part.sheet_metal.clone().unwrap_or_default()
}

impl super::PartDocument {
    /// Makes the part a sheet metal part (Convert to Sheet Metal / a new
    /// Sheet Metal part): its rule is `rule` (Inventor's default if `None`).
    pub fn make_sheet_metal(&mut self, rule: Option<SheetMetalDefaults>) {
        self.sheet_metal = Some(rule.unwrap_or_default());
    }

    /// **Face**: a plate from the first default profile of sketch
    /// `sketch` (id `Face<N>`). On failure nothing changes.
    pub fn add_sheet_face(
        &mut self,
        sketch: usize,
        profiles: Vec<ProfileRef>,
        flip: bool,
    ) -> Result<String, super::PartError> {
        if self.sheet_metal.is_none() {
            self.make_sheet_metal(None);
        }
        let ps = self
            .sketches
            .get(sketch)
            .ok_or_else(|| super::PartError::Feature("no such sketch".into()))?;
        let id = self.next_feature_id("Face");
        let def = SheetFaceFeature {
            id: id.clone(),
            name: id.clone(),
            sketch: ps.id.clone(),
            profiles,
            flip,
        };
        // The sketch is consumed: hidden (Inventor), or shared when another
        // feature used it already.
        let used = [def.sketch.clone()];
        self.add_consuming(super::Feature::SheetFace(def), &used)?;
        Ok(id)
    }

    /// **Convert to Sheet Metal** of a solid (id `Convert<N>`); makes the
    /// part a sheet metal part first. On failure nothing changes.
    pub fn add_sheet_convert(
        &mut self,
        mut def: SheetConvertFeature,
    ) -> Result<String, super::PartError> {
        let had = self.sheet_metal.clone();
        if self.sheet_metal.is_none() {
            self.make_sheet_metal(None);
        }
        let id = self.next_feature_id("Convert");
        (def.id, def.name) = (id.clone(), id.clone());
        match self.insert_feature_checked(super::Feature::SheetConvert(def)) {
            Ok(_) => Ok(id),
            Err(e) => {
                self.sheet_metal = had;
                Err(e)
            }
        }
    }

    /// **Hem / Fold / Contour Flange / Unfold / Refold / Cut** (id
    /// `<Kind><N>`). On failure nothing changes.
    pub fn add_sheet_op(&mut self, mut def: SheetOpFeature) -> Result<String, super::PartError> {
        if self.sheet_metal.is_none() {
            self.make_sheet_metal(None);
        }
        let id = self.next_feature_id(def.kind_name());
        (def.id, def.name) = (id.clone(), id.clone());
        // A Cut's / Contour Flange's / Fold's sketch is consumed like a Face's.
        let used: Vec<String> = def.sketch().map(str::to_owned).into_iter().collect();
        self.add_consuming(super::Feature::SheetOp(def), &used)?;
        Ok(id)
    }

    /// The sheet body the edge or point `at` is on, if one.
    pub fn sheet_body_at(&self, at: crate::kernel::Point3) -> Option<String> {
        self.sheet_edge_at(at).map(|(b, _)| b)
    }

    /// The corners between flanges of every sheet (Corner Seam).
    pub fn sheet_corners(&self) -> Vec<SheetCorner> {
        let mut v: Vec<SheetCorner> = self
            .sheet_models
            .iter()
            .flat_map(|(body, st)| {
                ksm::corners(&st.model)
                    .into_iter()
                    .map(move |c| SheetCorner {
                        body: body.clone(),
                        a: c.a,
                        b: c.b,
                        at: c.at,
                        up: c.up,
                    })
            })
            .collect();
        v.sort_by(|x, y| (&x.body, &x.a, &x.b).cmp(&(&y.body, &y.a, &y.b)));
        v
    }

    /// The corner nearest `at` (part coordinates): distance to the corner's
    /// edge, from the base up the flanges' height.
    pub fn sheet_corner_near(&self, at: crate::kernel::Point3, reach: Real) -> Option<SheetCorner> {
        self.sheet_corners()
            .into_iter()
            .map(|c| {
                let h = (at - c.at).dot(&c.up).clamp(0.0, reach);
                ((at - (c.at + c.up * h)).norm(), c)
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, c)| c)
    }

    /// Whether the sheet body `body` is unfolded now.
    pub fn sheet_is_flat(&self, body: &str) -> bool {
        self.sheet_models
            .get(body)
            .is_some_and(|st| ksm::is_flat(&st.model))
    }

    /// The flat pattern of `body` as DXF text (outline and cut-outs on layer
    /// `OUTER`, bend lines on `BEND_UP` / `BEND_DOWN`).
    pub fn flat_pattern_dxf(&self, body: &str) -> Result<String, String> {
        let st = self
            .sheet_models
            .get(body)
            .ok_or_else(|| format!("{body} is not a sheet metal body"))?;
        if let Some(why) = st.closed_note() {
            return Err(why);
        }
        let loops = ksm::flat_profile(&st.model)?;
        let bends = st.bend_lines();
        Ok(dxf(&loops, &bends))
    }

    /// **Flange** (id `Flange<N>`). On failure nothing changes.
    pub fn add_sheet_flange(
        &mut self,
        mut def: SheetFlangeFeature,
    ) -> Result<String, super::PartError> {
        let id = self.next_feature_id("Flange");
        (def.id, def.name) = (id.clone(), id.clone());
        self.insert_feature_checked(super::Feature::SheetFlange(def))?;
        Ok(id)
    }

    /// The folded bend under `at` (on any sheet): its sheet and its flange's
    /// tag (Unfold of chosen bends).
    pub fn sheet_bend_at(&self, at: crate::kernel::Point3) -> Option<(String, String)> {
        self.sheet_models
            .iter()
            .find_map(|(body, st)| Some((body.clone(), ksm::bend_tag_at(&st.model, at)?)))
    }

    /// The panel whose flat face holds `at`: its sheet and its name (`base`
    /// or a flange's tag) — Unfold's Stationary Reference.
    pub fn sheet_panel_at(&self, at: crate::kernel::Point3) -> Option<(String, String)> {
        self.sheet_models
            .iter()
            .find_map(|(body, st)| Some((body.clone(), ksm::panel_at(&st.model, at)?)))
    }

    /// The bends of sheet `body` unfolded on their own (their tags), and its
    /// folded ones.
    pub fn sheet_bend_states(&self, body: &str) -> (Vec<String>, Vec<String>) {
        self.sheet_models
            .get(body)
            .map_or_else(Default::default, |st| {
                (
                    ksm::open_bend_tags(&st.model),
                    ksm::closed_bend_tags(&st.model),
                )
            })
    }

    /// The sheet edge nearest `at` (part coordinates): (sheet body, edge
    /// name) — what a Flange stores.
    pub fn sheet_edge_at(&self, at: crate::kernel::Point3) -> Option<(String, SheetEdge)> {
        self.sheet_models
            .iter()
            .filter_map(|(body, st)| {
                let name = ksm::edge_name(&st.model, at)?;
                let p = ksm::edge_point(&st.model, &name, at)?;
                Some(((p - at).norm(), body.clone(), name))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, body, name)| {
                (
                    body,
                    SheetEdge {
                        name,
                        hint: [at.x, at.y, at.z],
                    },
                )
            })
    }

    /// The ends of a sheet edge (start, end: the order Width Extents count
    /// them in), for the drag handles of Flange.
    pub fn sheet_edge_ends(
        &self,
        body: &str,
        e: &SheetEdge,
    ) -> Option<(crate::kernel::Point3, crate::kernel::Point3)> {
        let st = self.sheet_models.get(body)?;
        let at = ksm::edge_point(&st.model, &e.name, crate::kernel::Point3::from(e.hint))?;
        ksm::edge_ends(&st.model, at).map(|(a, b, _)| (a, b))
    }

    /// Whether a Flange (or Hem) can stand on sheet `body`'s edge nearest
    /// `at` (part coordinates, mm): free of a bend, not taken by a cut-out,
    /// room for a bend.
    pub fn sheet_edge_can_flange(&self, body: &str, at: crate::kernel::Point3) -> bool {
        self.sheet_models
            .get(body)
            .is_some_and(|st| ksm::can_flange(&st.model, at))
    }

    /// A sheet edge's frame for the manipulators: (start, end, the normal of
    /// the face it was picked on, the direction out of its panel).
    pub fn sheet_edge_frame(
        &self,
        body: &str,
        e: &SheetEdge,
    ) -> Option<(
        crate::kernel::Point3,
        crate::kernel::Point3,
        crate::kernel::Vector3,
        crate::kernel::Vector3,
    )> {
        let st = self.sheet_models.get(body)?;
        let at = ksm::edge_point(&st.model, &e.name, crate::kernel::Point3::from(e.hint))?;
        ksm::edge_frame(&st.model, at)
    }

    /// The flat pattern's extents of the first sheet body (cheap: no
    /// solid is built, so a BOM can ask every frame).
    pub fn flat_extents(&self) -> Option<FlatExtents> {
        let mut bodies: Vec<&String> = self.sheet_models.keys().collect();
        bodies.sort();
        self.flat_extents_of(bodies.first()?)
    }

    /// The flat pattern's extents of sheet `body`.
    pub fn flat_extents_of(&self, body: &str) -> Option<FlatExtents> {
        self.sheet_models.get(body)?.extents()
    }

    /// The bend lines of sheet `body`'s flat pattern, placed on the flat
    /// solid's top face (as the Flat Pattern view shows them).
    pub fn flat_bend_lines(&self, body: &str) -> Vec<FlatBendLines> {
        let Some(st) = self.sheet_models.get(body) else {
            return Vec::new();
        };
        let z = ksm::thickness(&st.model) * 1.002;
        st.bend_lines()
            .into_iter()
            .map(|b| {
                let (s, e) = (b.start, b.end);
                let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
                let l = (dx * dx + dy * dy).sqrt().max(1e-12);
                let h = b.allowance / 2.0;
                let (nx, ny) = (-dy / l * h, dx / l * h);
                let at = |p: [Real; 2]| ksm::flat_point(&st.model, p, z);
                let side = |k: Real| {
                    [
                        at([s[0] + nx * k, s[1] + ny * k]),
                        at([e[0] + nx * k, e[1] + ny * k]),
                    ]
                };
                FlatBendLines {
                    centre: [at(s), at(e)],
                    zone: [side(1.0), side(-1.0)],
                    bend: b,
                }
            })
            .collect()
    }

    /// The flat patterns of the sheet bodies (Create Flat Pattern).
    pub fn flat_patterns(&self) -> Vec<FlatPattern> {
        let mut v: Vec<FlatPattern> = self
            .sheet_models
            .iter()
            .filter_map(|(body, st)| st.flat(body).cloned())
            .collect();
        v.sort_by(|a, b| a.body.cmp(&b.body));
        v
    }
}

#[cfg(test)]
mod tests {
    use crate::kernel::{Point3, Real};
    use crate::part::{OriginPlane, PartDocument, SketchOptions, SketchPlacement};
    use crate::sketch::Point2;

    fn volume(p: &PartDocument) -> Real {
        p.exact_bodies
            .0
            .iter()
            .filter_map(|s| s.volume_at(1e-3))
            .sum()
    }

    /// A 100 × 60 plate 2 thick (Face), a 25 mm flange on its front edge;
    /// the flat pattern is longer by the developed flange; save / load
    /// keeps both; a missing edge makes the flange sick.
    #[test]
    fn face_flange_and_flat_pattern_in_a_part() {
        let mut p = PartDocument::default();
        p.make_sheet_metal(None);
        let o = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = p
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &o)
            .unwrap();
        p.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(0.0, 0.0), Point2::new(100.0, 60.0))
            .unwrap();
        let r = p.sketches[i].sketch.regions();
        let prof = vec![crate::part::ProfileRef::of(&r[0], r[0].interior_point())];
        let face = p.add_sheet_face(i, prof, false).unwrap();
        assert!(p.exact);
        // The Face consumes its sketch: hidden, like an Extrude's.
        assert!(!p.sketches[i].visible);
        assert!((volume(&p) - 12_000.0).abs() < 1.0, "{}", volume(&p));
        let (body, edge) = p
            .sheet_edge_at(Point3::new(50.0, 0.0, 2.0))
            .expect("an edge");
        assert_eq!(body, face);
        let fl = super::SheetFlangeFeature::new(&body, vec![edge], 25.0);
        p.add_sheet_flange(fl).unwrap();
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        let flats = p.flat_patterns();
        assert_eq!(flats.len(), 1);
        let (a, b) = flats[0].size;
        let ba = std::f64::consts::FRAC_PI_2 * (2.0 + 0.44 * 2.0);
        let want = 60.0 - 4.0 + ba + (25.0 - 4.0);
        assert!((a.min(b) - want).abs() < 0.05, "{a} × {b}, want {want}");
        assert_eq!(flats[0].bends.len(), 1);
        // Cached: asked again, the same flat (no second unfolding).
        let st = &p.sheet_models[&body];
        assert!(std::ptr::eq(
            st.flat_brep(&body).unwrap(),
            st.flat_brep(&body).unwrap()
        ));
        assert_eq!(p.flat_extents_of(&body), p.flat_extents_of(&body));
        // The sheet's faces are named.
        assert!(p.body.faces().all(|(_, f)| f.name.is_some()));
        // Round trip through JSON (the file's part document).
        let json = serde_json::to_string(&p).unwrap();
        let mut q: PartDocument = serde_json::from_str(&json).unwrap();
        q.regenerate().unwrap();
        assert!((volume(&q) - volume(&p)).abs() < 1e-6 * volume(&p));
        assert_eq!(q.flat_patterns()[0].size, flats[0].size);
        // A thicker rule: everything follows.
        q.sheet_metal.as_mut().unwrap().thickness = 3.0;
        q.regenerate().unwrap();
        assert!(q.feature_health.is_empty(), "{:?}", q.feature_health);
        assert!(volume(&q) > volume(&p) * 1.4);
    }
}
