//! The Sheet Metal environment (`docs/spec/5.6-sheet-metal.md`, §3.5 for the
//! panels): the Sheet Metal tab of a sheet metal part. Every command opens a
//! property panel like Inventor's — breadcrumb name, **Input Geometry**
//! selectors (`command_ui` rows: the active one takes the clicks in the view,
//! single picks move on), **Behavior** / **Bend Properties** / **Corner**
//! sections with expression fields, **OK / Apply / Cancel** — shows the result
//! as a see-through preview computed on a worker thread (`sm_preview`), and
//! has drag handles where a value can be dragged (`sm_handles`): Flange
//! height and angle (of every further bend too) and width offsets, Hem
//! length, Contour Flange distance. Edit Feature
//! reopens the same panel (`sm_edit`). Sheet Metal Defaults is a window;
//! Flat Pattern shows the unfolded part.

use std::cell::RefCell;
use std::collections::HashSet;
use std::f64::consts::PI;
use std::sync::mpsc::{Receiver, TryRecvError};

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};

use super::CadCraftApp;
use super::command_ui::{NameCrumb, name_crumb, selector_rows};
use super::panels::{Fields, field_row, plabel, psection, warning_box};
use super::sm_planned::{Planned, PlannedKind};
use super::valuefield::ExprValue;
use crate::command::flow::{Flow, PickKind, Selector};
use crate::kernel::{Point3, Vector3};
use crate::part::sheet_metal::{
    ContourDirection, CornerOverride, CornerRelief, CutDirection, CutExtent, FlangePosition,
    FlangeWidth, FoldLocation, HemType, ReliefPlacement, SeamType, SheetConvertFeature, SheetEdge,
    SheetFaceFeature, SheetFlangeFeature, SheetMetalDefaults, SheetOp, SheetOpFeature, rule_of,
};
use crate::part::{Feature, PartDocument, PartError, ProfileRef};

/// Hover highlight.
fn pick_color() -> Color32 {
    crate::gui::theme::canvas().hover_edge
}
/// What a selector holds.
const CHOSEN: Color32 = Color32::from_rgb(40, 120, 230);
/// The preview's edges.
const PREVIEW: Color32 = Color32::from_rgb(230, 120, 20);
/// Selector dots.
const C_INPUT: [u8; 3] = [40, 120, 230];
const C_SECOND: [u8; 3] = [200, 90, 40];

/// An open sheet metal command: the feature being defined.
#[derive(Clone, Debug)]
pub(super) struct SmDraft {
    /// The definition (a `SheetFace`, `SheetFlange`, `SheetConvert` or
    /// `SheetOp`; id and name are given on OK).
    pub feature: Feature,
    /// The sketch (index) of a Face, Contour Flange, Fold or Cut.
    pub sketch: Option<usize>,
    /// The active selector.
    pub active: &'static str,
    /// Edit Feature of this feature index.
    pub edit: Option<usize>,
    /// The breadcrumb (a rename is applied on OK).
    pub crumb: NameCrumb,
    /// A command whose panel is there and its logic not yet
    /// (`sm_planned`): its panel state; `feature` is then a stand-in.
    pub planned: Option<Planned>,
    /// Flange: Height Extents To chosen (its reference may still be missing).
    pub height_to: bool,
    /// Flange: a face click takes its whole outer loop (Edge Select Mode Loop).
    pub loop_mode: bool,
}

impl SmDraft {
    fn new(feature: Feature, active: &'static str) -> Self {
        let height_to = matches!(&feature, Feature::SheetFlange(f) if f.height_to.is_some());
        Self {
            feature,
            sketch: None,
            active,
            edit: None,
            crumb: Default::default(),
            planned: None,
            height_to,
            loop_mode: false,
        }
    }

    /// A planned command's panel (its first selector active).
    fn planned(p: Planned) -> Self {
        let active = p.selectors().first().map_or("", |s| s.key);
        let mut d = Self::new(
            Feature::SheetOp(SheetOpFeature::new(SheetOp::unfold(String::new()))),
            active,
        );
        d.planned = Some(p);
        d
    }

    /// A planned command whose logic is not there yet (OK disabled).
    pub(super) fn stub(&self) -> bool {
        self.planned.as_ref().is_some_and(|p| !p.has_logic())
    }

    /// A planned command with logic: `feature` follows its panel.
    fn sync(&mut self) {
        if let Some(op) = self.planned.as_ref().and_then(Planned::op) {
            let mut f = SheetOpFeature::new(op);
            if let Feature::SheetOp(old) = &self.feature {
                f.params = old.params.clone();
            }
            self.feature = Feature::SheetOp(f);
        }
    }

    /// The command's name.
    pub(super) fn title(&self) -> &'static str {
        if let Some(p) = &self.planned {
            return p.kind.title();
        }
        feature_title(&self.feature)
    }

    /// The command's icon.
    pub(super) fn icon(&self) -> super::icons::Icon {
        command_icon(self.title())
    }

    /// The prefix of a new feature's id.
    fn prefix(&self) -> &'static str {
        if let Some(p) = &self.planned {
            return p.kind.prefix();
        }
        match &self.feature {
            Feature::SheetFace(_) => "Face",
            Feature::SheetFlange(_) => "Flange",
            Feature::SheetConvert(_) => "Convert",
            Feature::SheetOp(o) => o.kind_name(),
            _ => "Feature",
        }
    }

    /// Its selectors (Inventor's Input Geometry rows).
    pub(super) fn flow(&self) -> Flow {
        if let Some(p) = &self.planned {
            return Flow::new(p.selectors(), Some(self.active));
        }
        let sel = |key, label, prompt, accepts, single, count| Selector {
            key,
            label,
            prompt,
            accepts,
            single,
            required: true,
            count,
            color: if key == "bends" { C_SECOND } else { C_INPUT },
        };
        let s = match &self.feature {
            Feature::SheetFace(f) => vec![sel(
                "profile",
                "Profile",
                "click the closed profile of a sketch",
                &[PickKind::Region][..],
                true,
                f.profiles.len(),
            )],
            Feature::SheetFlange(f) => {
                let refs = &[PickKind::Point, PickKind::PlanarFace, PickKind::Plane][..];
                let mut v = vec![sel(
                    "edges",
                    "Edges",
                    if self.loop_mode {
                        "click a face of the sheet: every free edge of its outline"
                    } else {
                        "click the sheet edges to bend (again: the other face's edge, Ctrl+click removes)"
                    },
                    &[PickKind::Edge][..],
                    false,
                    f.edges.len(),
                )];
                if f.extents == FlangeWidth::Width && !f.centered {
                    // Inventor: the Offset is measured from a reference;
                    // none picked: from the edge's start.
                    v.push(Selector {
                        required: false,
                        ..sel(
                            "offset_from",
                            "Offset From",
                            "click the vertex, face or work plane the Offset is measured from (none: the edge's start)",
                            refs,
                            true,
                            usize::from(f.from.is_some()),
                        )
                    });
                }
                if f.extents == FlangeWidth::Between {
                    v.push(sel(
                        "between_from",
                        "From",
                        "click the vertex, face or work plane the flange starts at",
                        refs,
                        true,
                        usize::from(f.from.is_some()),
                    ));
                    v.push(sel(
                        "between_to",
                        "To",
                        "click the vertex, face or work plane the flange ends at",
                        refs,
                        true,
                        usize::from(f.to.is_some()),
                    ));
                }
                if self.height_to {
                    v.push(sel(
                        "height_to",
                        "Height To",
                        "click the vertex, face or work plane the flange reaches",
                        refs,
                        true,
                        usize::from(f.height_to.is_some()),
                    ));
                }
                v
            }
            Feature::SheetConvert(c) => vec![
                sel(
                    "face",
                    "Base Face",
                    "click the face that stays put",
                    &[PickKind::PlanarFace][..],
                    true,
                    usize::from(!c.face.face.is_empty()),
                ),
                Selector {
                    // None picked: the body's own round bends are found
                    // (an imported sheet).
                    required: false,
                    ..sel(
                        "bends",
                        "Bends",
                        "only for a solid with sharp edges: click the edges that become bends (none: the round bends are found)",
                        &[PickKind::Edge][..],
                        false,
                        c.bends.len(),
                    )
                },
            ],
            Feature::SheetOp(o) => match &o.op {
                SheetOp::Hem { edges, .. } => vec![sel(
                    "edges",
                    "Edges",
                    "click the sheet edges to hem (again: the other face's edge, Ctrl+click removes)",
                    &[PickKind::Edge][..],
                    false,
                    edges.len(),
                )],
                SheetOp::Fold { line, .. } => vec![sel(
                    "line",
                    "Bend Line",
                    "click a sketch line on a face of the sheet",
                    &[PickKind::SketchCurve][..],
                    true,
                    usize::from(!line.is_empty()),
                )],
                SheetOp::Contour { sketch, .. } => vec![sel(
                    "profile",
                    "Profile",
                    "click a line of the open profile (a sketch of lines)",
                    &[PickKind::SketchCurve][..],
                    true,
                    usize::from(!sketch.is_empty()),
                )],
                SheetOp::Cut {
                    profiles,
                    extent,
                    to,
                    across,
                    ..
                } => {
                    let mut v = vec![sel(
                        "profiles",
                        "Profiles",
                        "click the closed profiles to cut (a second click removes one)",
                        &[PickKind::Region][..],
                        false,
                        profiles.len(),
                    )];
                    if *extent == CutExtent::To && !*across {
                        v.push(sel(
                            "to",
                            "To",
                            "click the face or work plane the cut ends at (parallel to the sketch)",
                            &[PickKind::PlanarFace, PickKind::Plane][..],
                            true,
                            usize::from(to.is_some()),
                        ));
                    }
                    v
                }
                SheetOp::CornerSeam { a, .. } => vec![sel(
                    "corner",
                    "Corner",
                    "click a numbered corner dot (or a flange edge next to the corner)",
                    &[PickKind::Edge][..],
                    true,
                    usize::from(!a.is_empty()),
                )],
                // Neither is required: no bend = the whole sheet, no face = the base.
                SheetOp::Unfold {
                    bends, stationary, ..
                } if self.planned.is_none() => vec![
                    Selector {
                        required: false,
                        ..sel(
                            "stationary",
                            "Stationary Reference",
                            "click a flat face of the sheet that stays where it is (none: the base)",
                            &[PickKind::PlanarFace][..],
                            true,
                            usize::from(stationary.is_some()),
                        )
                    },
                    Selector {
                        required: false,
                        ..sel(
                            "bends",
                            "Bends",
                            "click the bends to unfold (none: the whole sheet; a second click removes one)",
                            &[PickKind::Face][..],
                            false,
                            bends.len(),
                        )
                    },
                ],
                // Their selectors are the planned panel's (`flow` returns early).
                SheetOp::Unfold { .. }
                | SheetOp::Refold { .. }
                | SheetOp::CornerRound { .. }
                | SheetOp::CornerChamfer { .. }
                | SheetOp::Bend { .. }
                | SheetOp::Rip { .. }
                | SheetOp::ContourRoll { .. }
                | SheetOp::LoftedFlange { .. } => Vec::new(),
            },
            _ => Vec::new(),
        };
        Flow::new(s, Some(self.active))
    }
}

/// The preview: the new or changed faces as triangles and edges.
#[derive(Clone, Debug, Default)]
pub(super) struct SmPreview {
    tris: Vec<[Point3; 3]>,
    edges: Vec<Vec<Point3>>,
    /// A Flange's corners between two of its flanges: (edge index a, edge
    /// index b, the corner) — the rows of its Corner Overrides.
    corners: Vec<(usize, usize, Point3)>,
    /// Convert of an imported sheet: the bends found and the thickness.
    found: Option<(usize, f64)>,
}

/// A preview shared without copying its triangles (it is handed out every
/// frame).
type SmResult = Result<std::sync::Arc<SmPreview>, String>;

/// The preview projected for one camera, view rectangle and preview: its
/// see-through mesh and edge lines (re-projecting thousands of triangles
/// every frame took 23–38 ms).
struct SmDrawn {
    view: super::HoverKey,
    preview: std::sync::Arc<SmPreview>,
    mesh: std::sync::Arc<egui::Mesh>,
    lines: Vec<Vec<Pos2>>,
}

/// The environment's state.
#[derive(Default)]
pub(super) struct SheetUi {
    pub draft: Option<SmDraft>,
    /// Sheet Metal Defaults being edited.
    pub defaults: Option<SheetMetalDefaults>,
    /// The view shows the flat pattern.
    pub flat: bool,
    /// The flat pattern's DXF waiting for the Export dialog's path.
    pub dxf: Option<String>,
    /// The running preview job (its key).
    job: RefCell<Option<(String, Receiver<SmResult>)>>,
    /// The last finished preview.
    ready: RefCell<Option<(String, SmResult)>>,
    /// The preview as last drawn (kept while the camera and the preview stay).
    drawn: RefCell<Option<SmDrawn>>,
    /// The corners of the last good Flange preview (Corner Overrides).
    corners: RefCell<Vec<(usize, usize, Point3)>>,
    /// Whether a flange can stand on an edge, by (model key, edge).
    free: RefCell<std::collections::HashMap<(String, String), bool>>,
    /// The sheet metal rules (built in + the user's table) and the problems
    /// reading them; read when Sheet Metal Defaults opens, again on Reload.
    pub rules: Option<(crate::sheet_rules::RuleLibrary, Vec<String>)>,
    /// Sheet Metal Defaults' material filter of the rule list (`None`: all).
    pub rule_material: Option<String>,
    /// The last Edit Rules File / Reload message.
    pub rules_note: Option<String>,
}

/// A pick in the graphics window.
#[derive(Clone, Debug)]
enum Pick {
    Region(usize, ProfileRef),
    Line(usize, String),
    SheetEdge(String, SheetEdge),
    Corner(crate::part::sheet_metal::SheetCorner),
    Face(String, Point3),
    Bend(crate::part::EdgeRef),
    /// A folded bend of a sheet (Unfold): the sheet and its flange's tag.
    SheetBend(String, String),
    /// A planned command's pick: its name and highlight.
    Item(String, Vec<Vec<Point3>>),
    /// Several at once (Corner Round by Feature: the feature's corners).
    Items(Vec<(String, Vec<Vec<Point3>>)>),
    /// A face or work / origin plane (Cut To).
    Plane(crate::part::PlaneRef),
    /// A Flange's Between / Height To reference.
    Ref(crate::part::sheet_metal::FlangeRef),
    /// Flange Edge Loop: the free edges of a face's outline.
    SheetEdges(Vec<(String, SheetEdge)>),
}

/// Builds the draft's feature into `part` (a new one, or Edit Feature).
/// The smallest bend angle a dragged arc gives (1°).
const MIN_ANGLE: f64 = PI / 180.0;

/// A Flange bend's angle arc: about the bend line through `mid`, from the
/// panel's own plane (`out`, 0°) to the flange (`angle` towards `up`), at
/// half the flange's height; its grip drags `field` (Inventor's angle
/// manipulator).
fn flange_angle_handle(
    field: &'static str,
    mid: Point3,
    out: Vector3,
    up: Vector3,
    angle: f64,
    height: f64,
) -> super::manip::Handle {
    use super::manip::{AngleMap, DragGeom, Handle};
    let r = (height * 0.5).clamp(4.0, 40.0);
    let at = |t: f64| mid + (out * t.cos() + up * t.sin()) * r;
    let n = ((angle / (PI / 48.0)).ceil() as usize).max(2);
    Handle {
        field,
        path: (0..=n).map(|k| at(angle * k as f64 / n as f64)).collect(),
        grip: at(angle),
        geom: DragGeom::Angle {
            center: mid,
            axis: out.cross(&up),
            reference: out * r,
            map: AngleMap::Plain,
        },
        arrow: None,
        angle: true,
        signed: false,
    }
}

fn build(
    part: &mut PartDocument,
    feature: Feature,
    edit: Option<usize>,
    sketch: Option<usize>,
) -> Result<String, PartError> {
    if let Some(k) = edit {
        return part.replace_feature(k, feature);
    }
    match feature {
        Feature::SheetFace(f) => {
            let i = sketch.ok_or_else(|| PartError::Feature("select the profile".into()))?;
            part.add_sheet_face(i, f.profiles, f.flip)
        }
        Feature::SheetFlange(f) => part.add_sheet_flange(f),
        Feature::SheetConvert(f) => part.add_sheet_convert(f),
        Feature::SheetOp(f) => part.add_sheet_op(f),
        _ => Err(PartError::Feature("not a sheet metal feature".into())),
    }
}

/// A face's shape signature: its area and box (a changed face — a flange a
/// Corner Seam ran on, a wall a Cut went through — has another). Not the
/// triangle count: a sheet rebuilt by a Cut meshes every face anew.
pub(super) type FaceSig = (f64, [f64; 6]);

fn face_sig(f: &crate::kernel::Face) -> Option<FaceSig> {
    let m = f.mesh.as_ref()?;
    let mut b = [f64::MAX, f64::MAX, f64::MAX, f64::MIN, f64::MIN, f64::MIN];
    for p in &m.positions {
        for k in 0..3 {
            b[k] = b[k].min(p[k]);
            b[k + 3] = b[k + 3].max(p[k]);
        }
    }
    let at = |i: u32| {
        m.positions
            .get(i as usize)
            .map(|p| Vector3::new(p[0], p[1], p[2]))
    };
    let area = m
        .triangles
        .iter()
        .filter_map(|t| {
            Some(
                (at(t[1])? - at(t[0])?)
                    .cross(&(at(t[2])? - at(t[0])?))
                    .norm()
                    / 2.0,
            )
        })
        .sum();
    Some((area, b))
}

/// The same face shape: box within 1 µm, area within 0.5 % (a curved face
/// meshed again differs a little).
fn same_sig(a: &Option<FaceSig>, b: &Option<FaceSig>) -> bool {
    match (a, b) {
        (Some((aa, ab)), Some((ba, bb))) => {
            ab.iter().zip(bb).all(|(x, y)| (x - y).abs() < 1e-3)
                && (aa - ba).abs() <= 1e-3 + 5e-3 * aa.abs().max(ba.abs())
        }
        (None, None) => true,
        _ => false,
    }
}

/// The faces of a part by name with their shape (the preview's "before").
fn face_sigs(part: &PartDocument) -> std::collections::HashMap<String, Option<FaceSig>> {
    part.body
        .faces()
        .filter_map(|(_, f)| Some((f.name.clone()?, face_sig(f))))
        .collect()
}

/// A Convert that recognised an imported sheet: its bends and thickness.
fn convert_found(part: &PartDocument, feature: &Feature) -> Option<(usize, f64)> {
    use crate::kernel::exact::sheet_metal as ksm;
    let Feature::SheetConvert(c) = feature else {
        return None;
    };
    if !c.recognize {
        return None;
    }
    let st = part.sheet_models.get(&c.body)?;
    Some((ksm::bends(&st.model).len(), ksm::thickness(&st.model)))
}

/// The faces of `part` that are new or changed against `before` (by name
/// and shape) or carry `id`: their triangles and edges.
fn new_faces(
    part: &PartDocument,
    before: &std::collections::HashMap<String, Option<FaceSig>>,
    id: &str,
) -> SmPreview {
    let body = &part.body;
    let opts = crate::kernel::TessellationOptions::default();
    let key = format!("{id}.");
    let key2 = format!(":{id}");
    let mut out = SmPreview::default();
    let mut seen = HashSet::new();
    // Corner Round / Chamfer shorten every rim they touch: only their own
    // faces are shown (a tray's 16 corners lit the whole sheet).
    let own_only = id.starts_with("CornerRound") || id.starts_with("CornerChamfer");
    for (fid, f) in body.faces() {
        let Some(n) = f.name.as_deref() else {
            continue;
        };
        let same = own_only || before.get(n).is_some_and(|s| same_sig(s, &face_sig(f)));
        if same && !n.contains(&key) && !n.contains(&key2) {
            continue;
        }
        if let Some(m) = &f.mesh {
            for t in &m.triangles {
                if let (Some(a), Some(b), Some(c)) = (
                    m.positions.get(t[0] as usize),
                    m.positions.get(t[1] as usize),
                    m.positions.get(t[2] as usize),
                ) {
                    out.tris.push([*a, *b, *c]);
                }
            }
        }
        for e in crate::part::select::edges_of_face(body, fid) {
            if seen.insert(e)
                && let Ok(p) = body.sample_edge(e, &opts)
            {
                out.edges.push(p);
            }
        }
    }
    // The new feature's corners: tags `<id>.<k>` are its k-th edge.
    let index = |tag: &str| -> Option<usize> {
        tag.strip_prefix(&key)?
            .parse::<usize>()
            .ok()?
            .checked_sub(1)
    };
    out.corners = part
        .sheet_corners()
        .into_iter()
        .filter_map(|c| Some((index(&c.a)?, index(&c.b)?, c.at + c.up * 2.0)))
        .collect();
    out
}

impl CadCraftApp {
    /// Whether the active part is a sheet metal part.
    pub(super) fn is_sheet_metal(&self) -> bool {
        !self.is_assembly() && self.part().sheet_metal.is_some()
    }

    /// Opens a command panel (the flat view goes back to the folded part).
    fn sm_open(&mut self, d: SmDraft) {
        self.finish_sketch();
        self.mode = super::Mode::Normal;
        self.cancel_extrude();
        self.work_draft = None;
        self.blend_draft = None;
        if self.sm.flat {
            self.sm.flat = false;
            self.scene_dirty = true;
        }
        self.sm.draft = Some(d);
    }

    /// The sheet bodies by name.
    fn sm_sheets(&self) -> Vec<String> {
        let mut v: Vec<String> = self.part().sheet_models.keys().cloned().collect();
        v.sort();
        v
    }

    /// The Sheet Metal commands.
    pub(super) fn sm_apply(&mut self, a: super::ribbon::Action) {
        use super::ribbon::Action;
        let needs_sheet = !matches!(
            a,
            Action::SmConvert
                | Action::SmDefaults
                | Action::SmFace
                | Action::SmContour
                | Action::SmPlanned(PlannedKind::ContourRoll | PlannedKind::LoftedFlange)
        );
        // The first sheet still in its open Convert / Face panel (owner's journal:
        // Flat Pattern pressed before OK): a ready panel is taken as OK first.
        if needs_sheet
            && self.part().sheet_models.is_empty()
            && let Some(d) = &self.sm.draft
            && matches!(d.feature, Feature::SheetConvert(_) | Feature::SheetFace(_))
        {
            let title = d.title();
            if d.flow().ready() {
                self.sm_commit(false);
            }
            if self.part().sheet_models.is_empty() {
                if self.file_status.is_none() {
                    self.file_status = Some(Err(format!(
                        "{}: finish {title} first (OK)",
                        super::command_label(a)
                    )));
                }
                return;
            }
        }
        if needs_sheet && self.part().sheet_models.is_empty() {
            self.file_status = Some(Err(format!(
                "{}: make a Face (or Convert a solid) first",
                super::command_label(a)
            )));
            return;
        }
        let rule = rule_of(self.part()).values();
        match a {
            Action::SmConvert => {
                // A solid that is not a sheet yet: its base face and bends
                // (SolidWorks / Solid Edge); else only the rule.
                let solid = self
                    .part()
                    .exact_bodies
                    .0
                    .iter()
                    .filter_map(|s| s.name.clone())
                    .find(|n| !self.part().sheet_models.contains_key(n));
                if let Some(body) = solid
                    && self.part().exact
                {
                    let def = SheetConvertFeature {
                        id: String::new(),
                        name: String::new(),
                        body,
                        face: crate::part::shell::FaceRef {
                            face: String::new(),
                            hint: [0.0; 3],
                        },
                        bends: Vec::new(),
                        recognize: false,
                    };
                    self.sm_open(SmDraft::new(Feature::SheetConvert(def), "face"));
                    self.tab = super::ribbon::Tab::SheetMetal;
                    return;
                }
                if self.part().sheet_metal.is_none() {
                    self.checkpoint("Convert to Sheet Metal");
                    self.part_mut().make_sheet_metal(None);
                    self.file_status = Some(Ok(
                        "Converted to sheet metal: the Sheet Metal tab has its commands".into(),
                    ));
                }
                self.tab = super::ribbon::Tab::SheetMetal;
            }
            Action::SmDefaults => {
                self.sm.defaults = Some(rule_of(self.part()));
            }
            Action::SmFace => {
                let mut d = SmDraft::new(
                    Feature::SheetFace(SheetFaceFeature {
                        id: String::new(),
                        name: String::new(),
                        sketch: String::new(),
                        profiles: Vec::new(),
                        flip: false,
                    }),
                    "profile",
                );
                // Inventor: a single closed profile is taken by itself.
                if let Some(i) = self.sm_newest_sketch(&|ps| !ps.sketch.regions().is_empty()) {
                    let ps = &self.part().sketches[i];
                    let regions = self.sketch_regions(&ps.sketch);
                    if regions.len() == 1
                        && let Feature::SheetFace(f) = &mut d.feature
                    {
                        f.sketch = ps.id.clone();
                        f.profiles = vec![ProfileRef::of(&regions[0], regions[0].interior_point())];
                        d.sketch = Some(i);
                    }
                }
                self.sm_open(d);
            }
            Action::SmFlange => {
                self.sm_open(SmDraft::new(
                    Feature::SheetFlange(SheetFlangeFeature::new(
                        "",
                        Vec::new(),
                        rule.thickness * 10.0,
                    )),
                    "edges",
                ));
            }
            Action::SmHem => {
                self.sm_open(SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(SheetOp::Hem {
                        body: String::new(),
                        edges: Vec::new(),
                        length: rule.thickness * 4.0,
                        gap: None,
                        flip: false,
                        hem_type: Some(HemType::Single),
                        radius: None,
                        angle: None,
                    })),
                    "edges",
                ));
            }
            Action::SmFold => {
                self.sm_open(SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(SheetOp::Fold {
                        body: String::new(),
                        sketch: String::new(),
                        line: String::new(),
                        angle: std::f64::consts::FRAC_PI_2,
                        radius: None,
                        location: FoldLocation::Centerline,
                        flip: false,
                        flip_side: false,
                    })),
                    "line",
                ));
            }
            Action::SmContour => {
                let mut d = SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(SheetOp::Contour {
                        sketch: String::new(),
                        width: 50.0,
                        flip: false,
                        direction: Default::default(),
                        width2: 0.0,
                        centered: false,
                    })),
                    "profile",
                );
                // Inventor: an open sketch is taken by itself.
                if let Some(i) = self.sm_newest_sketch(&|ps| {
                    ps.sketch.regions().is_empty() && ps.sketch.entities().next().is_some()
                }) && let Feature::SheetOp(o) = &mut d.feature
                    && let SheetOp::Contour { sketch, .. } = &mut o.op
                {
                    *sketch = self.part().sketches[i].id.clone();
                    d.sketch = Some(i);
                }
                self.sm_open(d);
            }
            Action::SmCut => {
                let mut d = SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(SheetOp::Cut {
                        sketch: String::new(),
                        profiles: Vec::new(),
                        extent: Default::default(),
                        depth: 0.0,
                        across: false,
                        direction: Some(Default::default()),
                        to: None,
                    })),
                    "profiles",
                );
                if let Some(i) = self.sm_newest_sketch(&|ps| !ps.own_regions().is_empty()) {
                    let ps = &self.part().sketches[i];
                    let regions = ps.own_regions();
                    if regions.len() == 1
                        && let Feature::SheetOp(o) = &mut d.feature
                        && let SheetOp::Cut {
                            sketch, profiles, ..
                        } = &mut o.op
                    {
                        *sketch = ps.id.clone();
                        *profiles = vec![ProfileRef::of(&regions[0], regions[0].interior_point())];
                        d.sketch = Some(i);
                    }
                }
                self.sm_open(d);
            }
            Action::SmPlanned(kind) => {
                self.sm_open(SmDraft::planned(Planned::new(kind, &rule)));
            }
            Action::SmCornerSeam => {
                self.sm_open(SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(SheetOp::CornerSeam {
                        body: String::new(),
                        a: String::new(),
                        b: String::new(),
                        seam: SeamType::SymmetricGap,
                        gap: None,
                        ratio: 1.0,
                    })),
                    "corner",
                ));
            }
            Action::SmUnfold | Action::SmRefold => {
                let unfold = matches!(a, Action::SmUnfold);
                // Unfold: a sheet not unfolded whole; Refold: one unfolded
                // whole or with bends unfolded on their own.
                let Some(body) = self.sm_sheets().into_iter().find(|b| {
                    let part = self.part();
                    let flat = part.sheet_is_flat(b);
                    if unfold {
                        !flat
                    } else {
                        flat || !part.sheet_bend_states(b).0.is_empty()
                    }
                }) else {
                    self.file_status = Some(Err(if unfold {
                        "Unfold: every sheet is unfolded already".into()
                    } else {
                        "Refold: no sheet is unfolded (Unfold first)".into()
                    }));
                    return;
                };
                let (op, active) = if unfold {
                    (SheetOp::unfold(body), "stationary")
                } else {
                    (SheetOp::refold(body), "")
                };
                self.sm_open(SmDraft::new(
                    Feature::SheetOp(SheetOpFeature::new(op)),
                    active,
                ));
            }
            Action::SmExportFlat => {
                let Some(body) = self.sm_sheets().into_iter().next() else {
                    return;
                };
                match self.part().flat_pattern_dxf(&body) {
                    Ok(text) => {
                        self.sm.dxf = Some(text);
                        self.open_dialog(super::files::DialogPurpose::ExportDxf);
                    }
                    Err(e) => self.file_status = Some(Err(format!("Export Flat Pattern: {e}"))),
                }
            }
            Action::SmFlatPattern => {
                // A closed shape has no flat pattern until a Rip opens it.
                let closed = self.part().flat_patterns().is_empty().then(|| {
                    self.part()
                        .sheet_models
                        .values()
                        .find_map(|st| st.closed_note())
                });
                if let (false, Some(Some(why))) = (self.sm.flat, closed) {
                    self.file_status = Some(Err(format!("Flat Pattern: {why}")));
                    return;
                }
                self.sm.flat = !self.sm.flat;
                self.scene_dirty = true;
            }
            _ => {}
        }
    }

    /// The newest sketch that `usable` accepts (the selected one first).
    fn sm_newest_sketch(&self, usable: &dyn Fn(&crate::part::PartSketch) -> bool) -> Option<usize> {
        let p = self.part();
        let preferred = match self.selection {
            super::Selection::Sketch(i) => Some(i),
            _ => None,
        };
        preferred
            .filter(|&i| p.sketches.get(i).is_some_and(usable))
            .or_else(|| {
                (0..p.sketches.len())
                    .rev()
                    .find(|&i| p.consumers(&p.sketches[i].id).is_empty() && usable(&p.sketches[i]))
            })
    }

    /// Edit Feature of a sheet metal feature: the same panel.
    pub(super) fn sm_edit(&mut self, k: usize) {
        let Some(f) = self.part().features.get(k).cloned() else {
            return;
        };
        let sketch_id = f.sketch().map(str::to_owned);
        self.roll_back_to(k);
        let sketch = sketch_id.and_then(|id| self.part().sketches.iter().position(|s| s.id == id));
        let rule = rule_of(self.part()).values();
        let planned = match &f {
            Feature::SheetOp(o) => {
                Planned::from_op(&o.op, &rule, &|c: &crate::part::sheet_metal::CornerEdge| {
                    self.sm_corner_line(c)
                })
            }
            _ => None,
        };
        let mut d = SmDraft::new(f, "");
        d.planned = planned;
        d.edit = Some(k);
        d.sketch = sketch;
        d.active = d.flow().selectors.first().map(|s| s.key).unwrap_or("");
        self.sm.flat = false;
        self.sm.draft = Some(d);
    }

    /// Properties of a selected sheet metal feature (not being edited): what
    /// it is and Edit Feature (the command's panel, as a double-click does).
    pub(super) fn sm_feature_properties(&mut self, ui: &mut egui::Ui, k: usize) {
        let Some(f) = self.part().features.get(k).cloned() else {
            return;
        };
        self.panel_header(ui, feature_icon(&f), f.name());
        let text = match &f {
            Feature::SheetFlange(fl) => {
                let mut t = format!(
                    "Flange on {} edge(s), {:.2} mm at {:.1}°",
                    fl.edges.len(),
                    fl.height,
                    fl.angle.to_degrees()
                );
                for b in &fl.bends {
                    t += &format!(
                        ", then {:.2} mm at {:.1}°{}",
                        b.height,
                        b.angle.to_degrees(),
                        if b.flip { " (flipped)" } else { "" }
                    );
                }
                t
            }
            Feature::SheetOp(o) => o.describe(),
            Feature::SheetConvert(c) => c.describe(),
            _ => String::new(),
        };
        ui.label(text);
        if let Some(h) = self.part().feature_health.get(f.id()) {
            warning_box(ui, h);
        }
        if ui
            .button("Edit Feature")
            .on_hover_text("Its panel, with the preview (also: double-click it in the browser)")
            .clicked()
        {
            self.sm_edit(k);
        }
    }

    // ---- selector flow (command_ui) ----------------------------------------

    /// The open command's flow.
    pub(super) fn sm_flow(&self) -> Option<Flow> {
        self.sm.draft.as_ref().map(|d| d.flow())
    }

    /// Makes selector `key` active.
    pub(super) fn sm_activate(&mut self, key: &str) {
        if let Some(d) = self.sm.draft.as_mut()
            && let Some(s) = d.flow().selectors.iter().find(|s| s.key == key)
        {
            d.active = s.key;
        }
    }

    /// Cancel (Esc).
    pub(super) fn sm_cancel(&mut self) {
        if self.sm.draft.take().is_some() {
            self.end_feature_edit();
        }
    }

    /// The right-click menu's options (Flip).
    pub(super) fn sm_menu_options(&self) -> Vec<super::command_ui::MenuOption> {
        let flip = match self.sm.draft.as_ref().map(|d| &d.feature) {
            Some(Feature::SheetFace(f)) => Some(f.flip),
            Some(Feature::SheetFlange(f)) => Some(f.flip),
            Some(Feature::SheetOp(o)) => match &o.op {
                SheetOp::Hem { flip, .. }
                | SheetOp::Fold { flip, .. }
                | SheetOp::Contour { flip, .. } => Some(*flip),
                _ => None,
            },
            _ => None,
        };
        flip.map(|f| {
            vec![super::command_ui::MenuOption {
                label: "Flip".into(),
                checked: f,
            }]
        })
        .unwrap_or_default()
    }

    /// Option `k` of [`Self::sm_menu_options`] (Flip).
    pub(super) fn sm_menu_option(&mut self, _k: usize) {
        if let Some(d) = self.sm.draft.as_mut() {
            match &mut d.feature {
                Feature::SheetFace(f) => f.flip = !f.flip,
                Feature::SheetFlange(f) => f.flip = !f.flip,
                Feature::SheetOp(o) => match &mut o.op {
                    SheetOp::Hem { flip, .. }
                    | SheetOp::Fold { flip, .. }
                    | SheetOp::Contour { flip, .. } => *flip = !*flip,
                    _ => {}
                },
                _ => {}
            }
        }
    }

    /// OK (`keep_open` false) or Apply.
    pub(super) fn sm_commit(&mut self, keep_open: bool) {
        let Some(d) = self.sm.draft.clone() else {
            return;
        };
        if d.stub() {
            self.file_status = Some(Err(format!("{}: {}", d.title(), Planned::NOT_YET)));
            return;
        }
        if !d.flow().ready() {
            return;
        }
        let cmd = if d.edit.is_some() {
            "Edit Feature"
        } else {
            d.title()
        };
        // Built on a copy, on a worker when the option is on (spec 0.19 §3.3).
        let (feature, edit, sketch) = (d.feature.clone(), d.edit, d.sketch);
        let name = d.crumb.name.clone();
        self.part_job(
            cmd,
            Some(cmd),
            move |part| {
                let id = build(part, feature, edit, sketch).map_err(|e| e.to_string())?;
                if let Some(name) = name
                    && let Some(f) = part.features.iter_mut().find(|f| f.id() == id)
                {
                    f.set_name(&name);
                }
                if edit.is_some() {
                    part.rollback = None;
                    // a failing later feature is its health, as before
                    let _ = part.regenerate();
                }
                Ok(id)
            },
            move |app, built| app.sm_done(d, keep_open, cmd, built),
        );
    }

    /// A sheet metal command's OK once the part is built (or not).
    fn sm_done(
        &mut self,
        d: SmDraft,
        keep_open: bool,
        cmd: &'static str,
        built: Result<String, String>,
    ) {
        match built {
            Ok(_) => {
                self.file_status = None;
                self.scene_dirty = true;
                if keep_open && d.edit.is_none() {
                    // Apply: the same command again, its inputs cleared.
                    let mut next = d.clone();
                    next.crumb = Default::default();
                    sm_clear_inputs(&mut next.feature);
                    if let Some(p) = next.planned.as_mut() {
                        p.picks.clear();
                    }
                    next.active = next.flow().selectors.first().map(|s| s.key).unwrap_or("");
                    self.sm.draft = Some(next);
                } else {
                    self.sm.draft = None;
                    self.selection = super::Selection::Body;
                }
            }
            Err(e) => self.file_status = Some(Err(super::background::with_cmd(cmd, e))),
        }
    }

    /// The status-bar prompt.
    pub(super) fn sm_prompt(&self) -> Option<String> {
        let d = self.sm.draft.as_ref()?;
        let flow = d.flow();
        if flow.selectors.is_empty() {
            return Some(format!("{}: OK (Enter)", d.title()));
        }
        let ok = if d.stub() {
            "".into()
        } else if flow.ready() {
            super::i18n::tr(super::command_ui::OR_OK)
        } else {
            "".into()
        };
        // Convert of an imported sheet: say what was found.
        if let (Feature::SheetConvert(c), Some((n, t))) = (&d.feature, self.sm_found())
            && c.bends.is_empty()
            && flow.ready()
        {
            return Some(format!(
                "{}: {n} bend(s) found, thickness {t:.3} mm{ok}",
                d.title()
            ));
        }
        Some(format!(
            "{}: {}{ok}",
            d.title(),
            super::i18n::tr(flow.prompt())
        ))
    }

    // ---- the panel ---------------------------------------------------------

    /// The command's property panel.
    pub(super) fn sm_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.sm.draft.clone() else {
            return;
        };
        self.panel_header(ui, d.icon(), d.title());
        let shown = match d.edit {
            Some(k) => self
                .part()
                .features
                .get(k)
                .map_or(d.title().to_owned(), |f| f.name().to_owned()),
            None => self.part().next_feature_id(d.prefix()),
        };
        name_crumb(ui, &mut d.crumb, &shown);
        let flow = d.flow();
        let table = self.part().parameter_table();
        let mut fx = Fields {
            table: &table,
            key: "sm_draft".into(),
            commits: Vec::new(),
            bodies: Vec::new(),
        };
        let snapshot = d.feature.clone();
        let rule = rule_of(self.part()).values();
        let texts = self.sm_selector_texts(&d);
        // Refold: the sheet's bends unfolded on their own.
        let open_bends = match &d.feature {
            Feature::SheetOp(o) => match &o.op {
                SheetOp::Refold { body, .. } => self.part().sheet_bend_states(body).0,
                _ => Vec::new(),
            },
            _ => Vec::new(),
        };
        let first_edge = match &d.feature {
            Feature::SheetFlange(f) => self.sm_first_edge_length(&f.body, &f.edges),
            _ => 20.0,
        };
        let mut ev = super::command_ui::RowEvents::default();
        if !flow.selectors.is_empty() {
            psection(ui, "sm_input", "Input Geometry", |ui| {
                ev = selector_rows(ui, &flow, &texts);
            });
        }
        if let Some(p) = d.planned.as_mut() {
            p.panel(ui, &rule);
        } else {
            match &mut d.feature {
                Feature::SheetFace(f) => {
                    psection(ui, "sm_face_behavior", "Behavior", |ui| {
                        plabel(ui, "Direction");
                        direction_row(
                            ui,
                            &mut f.flip,
                            "The thickness on the other side of the sketch",
                        );
                        ui.end_row();
                    });
                    psection(ui, "sm_face_output", "Output", |ui| {
                        plabel(ui, "Thickness");
                        ui.label(format!("{:.3} mm", rule.thickness))
                            .on_hover_text("From Sheet Metal Defaults");
                        ui.end_row();
                    });
                }
                Feature::SheetFlange(f) => {
                    psection(ui, "sm_flange_width", "Edge Options", |ui| {
                        plabel(ui, "Width Extents");
                        egui::ComboBox::from_id_salt("sm_flange_extents")
                            .selected_text(f.extents.label())
                            .show_ui(ui, |ui| {
                            for (w, tip) in [
                                (FlangeWidth::Edge, "The whole edge"),
                                (FlangeWidth::Width, "A width, centred or from an offset"),
                                (FlangeWidth::Offset, "Offsets from both ends of the edge"),
                                (
                                    FlangeWidth::Between,
                                    "Between two references (a vertex, face or work plane) projected onto the edge",
                                ),
                            ] {
                                if ui
                                    .selectable_label(f.extents == w, w.label())
                                    .on_hover_text(tip)
                                    .clicked()
                                {
                                    f.extents = w;
                                    if w == FlangeWidth::Width && f.width <= 0.0 {
                                        f.width = (first_edge * 0.5).round();
                                        f.centered = true;
                                    }
                                }
                            }
                            });
                        ui.end_row();
                        match f.extents {
                            FlangeWidth::Edge => {}
                            FlangeWidth::Width => {
                                field_row(ui, &mut fx, "Width", &snapshot, "width");
                                plabel(ui, "Centered");
                                ui.checkbox(&mut f.centered, "")
                                    .on_hover_text("Centred on the edge; off: from Offset");
                                ui.end_row();
                                if !f.centered {
                                    field_row(ui, &mut fx, "Offset", &snapshot, "offset1");
                                }
                            }
                            FlangeWidth::Offset => {
                                field_row(ui, &mut fx, "Offset 1", &snapshot, "offset1");
                                field_row(ui, &mut fx, "Offset 2", &snapshot, "offset2");
                            }
                            FlangeWidth::Between => {}
                        }
                        plabel(ui, "Edge Select");
                        ui.horizontal(|ui| {
                            ui.selectable_value(&mut d.loop_mode, false, "Edge")
                                .on_hover_text("Pick edges one by one");
                            ui.selectable_value(&mut d.loop_mode, true, "Loop")
                                .on_hover_text("A face click takes every free edge of its outline");
                        });
                        ui.end_row();
                    });
                    psection(ui, "sm_flange_height", "Height Extents", |ui| {
                        plabel(ui, "Extents");
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(!d.height_to, "Distance")
                                .on_hover_text("A height from the virtual sharp")
                                .clicked()
                            {
                                d.height_to = false;
                                f.height_to = None;
                            }
                            if ui
                                .selectable_label(d.height_to, "To")
                                .on_hover_text("Up to a vertex, face or work plane")
                                .clicked()
                            {
                                d.height_to = true;
                            }
                        });
                        ui.end_row();
                        if !d.height_to {
                            field_row(ui, &mut fx, "Distance", &snapshot, "height");
                        }
                        plabel(ui, "Direction");
                        direction_row(ui, &mut f.flip, "The flange to the other side");
                        ui.end_row();
                        field_row(ui, &mut fx, "Angle", &snapshot, "angle");
                        plabel(ui, "Bend Position");
                        ui.horizontal(|ui| {
                            for (p, short) in [
                                (FlangePosition::Inside, "Inside"),
                                (FlangePosition::Middle, "Middle"),
                                (FlangePosition::Outside, "Outside"),
                            ] {
                                ui.selectable_value(&mut f.position, p, short)
                                    .on_hover_text(p.label());
                            }
                        });
                        ui.end_row();
                    });
                    further_bends(ui, &mut fx, f, &snapshot);
                    psection(ui, "sm_flange_bend", "Bend Properties", |ui| {
                        radius_row(ui, &mut f.radius, rule.bend_radius);
                    });
                    let corners = self.sm.corners.borrow().clone();
                    psection(ui, "sm_flange_corner", "Corner", |ui| {
                        plabel(ui, "Corner Shape");
                        let shown = f
                            .corner_shape
                            .map_or("Default (rule)".to_owned(), |c| c.label().to_owned());
                        egui::ComboBox::from_id_salt("sm_corner_shape")
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut f.corner_shape, None, "Default (rule)");
                                for c in CornerRelief::ALL {
                                    ui.selectable_value(&mut f.corner_shape, Some(c), c.label());
                                }
                            })
                            .response
                            .on_hover_text(
                                "The relief cut where two of these bends meet at a corner",
                            );
                        ui.end_row();
                        plabel(ui, "Placement");
                        egui::ComboBox::from_id_salt("sm_relief_placement")
                            .selected_text(f.relief_placement.label())
                            .show_ui(ui, |ui| {
                                for p in ReliefPlacement::ALL {
                                    // The laser-ready corners come together: the relief through
                                    // the bends and the bend relief on flanges standing on flanges.
                                    if ui.selectable_value(&mut f.relief_placement, p, p.label()).changed() {
                                        f.laser_corners = p == ReliefPlacement::Intersection;
                                    }
                                }
                            })
                            .response
                            .on_hover_text(
                                "Where a Round or Square relief is centred: where the two bends'                                  centre lines cross (cut through both bends) or at the base's vertex",
                            );
                        ui.end_row();
                        override_row(ui, "Relief Size", &mut f.corner_size, rule.corner_relief);
                        override_row(ui, "Miter Gap", &mut f.corner_gap, rule.gap);
                    });
                    if corners.is_empty() {
                        if f.edges.len() > 1 {
                            ui.weak("Corner Overrides: the corners appear with the preview");
                        }
                    } else {
                        psection(ui, "sm_flange_overrides", "Corner Overrides", |ui| {
                            for (k, &(a, b, _)) in corners.iter().enumerate() {
                                plabel(ui, &format!("Corner {}", k + 1));
                                let pos = f
                                    .seams
                                    .iter()
                                    .position(|o| (o.a, o.b) == (a, b) || (o.a, o.b) == (b, a));
                                let current = pos.map(|i| f.seams[i].seam);
                                let shown = current.map_or("Corner Defaults", |s| s.label());
                                let mut choice = current;
                                egui::ComboBox::from_id_salt(("sm_override", k))
                                .selected_text(shown)
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut choice, None, "Corner Defaults");
                                    for s in SeamType::ALL {
                                        ui.selectable_value(&mut choice, Some(s), s.label());
                                    }
                                })
                                .response
                                .on_hover_text(format!(
                                    "Between the flanges on edges {} and {} (numbered in the view)",
                                    a + 1,
                                    b + 1
                                ));
                                if choice != current {
                                    match (choice, pos) {
                                        (None, Some(i)) => {
                                            f.seams.remove(i);
                                        }
                                        (Some(s), Some(i)) => f.seams[i].seam = s,
                                        (Some(s), None) => f.seams.push(CornerOverride {
                                            a,
                                            b,
                                            seam: s,
                                            gap: None,
                                            ratio: 1.0,
                                        }),
                                        (None, None) => {}
                                    }
                                }
                                ui.end_row();
                            }
                        });
                    }
                }
                Feature::SheetConvert(c) => {
                    let found = c.bends.is_empty();
                    let got = self.sm_found();
                    psection(ui, "sm_convert", "Behavior", |ui| {
                        plabel(ui, "Thickness");
                        if let (true, Some((_, t))) = (found, got) {
                            ui.label(format!("{t:.3} mm (found)")).on_hover_text(
                                "The distance from the base face to the sheet's other side",
                            );
                        } else if found {
                            ui.label("found from the body").on_hover_text(
                                "The distance from the base face to the sheet's other side",
                            );
                        } else {
                            ui.label(format!("{:.3} mm", rule.thickness)).on_hover_text(
                                "From Sheet Metal Defaults; a shelled solid keeps its own walls",
                            );
                        }
                        ui.end_row();
                        plabel(ui, "Bends");
                        if found {
                            let text = match got {
                                Some((n, _)) => format!("{n} round bend(s) found"),
                                None => "the body's round bends (an imported sheet)".to_owned(),
                            };
                            ui.weak(text).on_hover_text(concat!(
                                "No edges picked: every round bend reached from the base face is found, ",
                                "with its own radius and angle; the body must be a sheet of one thickness. ",
                                "Pick edges only for a solid with sharp edges."
                            ));
                        } else {
                            ui.weak("the picked edges; other edges cut open (rips)");
                        }
                        ui.end_row();
                    });
                }
                Feature::SheetOp(o) => match &mut o.op {
                    SheetOp::Hem {
                        gap,
                        flip,
                        hem_type,
                        radius,
                        ..
                    } => {
                        psection(ui, "sm_hem", "Shape", |ui| {
                            plabel(ui, "Type");
                            let now = hem_type.unwrap_or_default();
                            egui::ComboBox::from_id_salt("sm_hem_type")
                                .selected_text(now.label())
                                .show_ui(ui, |ui| {
                                    for (t, tip) in [
                                        (HemType::Single, "Folded back flat once: Gap and Length"),
                                        (
                                            HemType::Teardrop,
                                            "A rounded fold past 180° closing in towards the sheet: Radius and Angle",
                                        ),
                                        (HemType::Rolled, "Rolled round: Radius and Angle"),
                                        (
                                            HemType::Double,
                                            "Folded back twice, three layers: Gap and Length",
                                        ),
                                    ] {
                                        if ui
                                            .selectable_label(now == t, t.label())
                                            .on_hover_text(tip)
                                            .clicked()
                                        {
                                            *hem_type = Some(t);
                                        }
                                    }
                                });
                            ui.end_row();
                            if hem_type.unwrap_or_default().by_radius() {
                                plabel(ui, "Radius");
                                ui.horizontal(|ui| {
                                    let mut own = radius.is_some();
                                    if ui
                                        .checkbox(&mut own, "")
                                        .on_hover_text("Off: the thickness")
                                        .changed()
                                    {
                                        *radius = own.then_some(rule.thickness);
                                    }
                                    if radius.is_none() {
                                        ui.weak(format!("{:.3} mm", rule.thickness));
                                    }
                                });
                                ui.end_row();
                                if radius.is_some() {
                                    field_row(ui, &mut fx, "Radius value", &snapshot, "radius");
                                }
                                field_row(ui, &mut fx, "Angle", &snapshot, "angle");
                            } else {
                                plabel(ui, "Gap");
                                ui.horizontal(|ui| {
                                    let mut own = gap.is_some();
                                    if ui
                                        .checkbox(&mut own, "")
                                        .on_hover_text(
                                            "Between the hem's inner faces. Off: Thickness × 0.5",
                                        )
                                        .changed()
                                    {
                                        *gap = own.then_some(rule.thickness * 0.5);
                                    }
                                    if gap.is_none() {
                                        ui.weak(format!("{:.3} mm", rule.thickness * 0.5));
                                    }
                                });
                                ui.end_row();
                                if gap.is_some() {
                                    field_row(ui, &mut fx, "Gap value", &snapshot, "gap");
                                }
                                field_row(ui, &mut fx, "Length", &snapshot, "length");
                            }
                            plabel(ui, "Direction");
                            direction_row(ui, flip, "Fold the hem to the other face");
                            ui.end_row();
                        });
                        psection(ui, "sm_hem_width", "Width Extents", |ui| {
                            plabel(ui, "Type");
                            ui.horizontal(|ui| {
                                let _ = ui
                                    .selectable_label(true, "Edge")
                                    .on_hover_text("The whole edge");
                                for (t, tip) in [
                                    ("Width", "A width, centred or from an offset"),
                                    ("Offset", "Offsets from two vertices, points or planes"),
                                    ("From/To", "Between two points or planes on the edge"),
                                ] {
                                    ui.add_enabled(false, egui::Button::new(t))
                                        .on_disabled_hover_text(format!(
                                            "{tip}: not yet (docs/spec/5.6-sheet-metal.md, Hem)"
                                        ));
                                }
                            });
                            ui.end_row();
                        });
                    }
                    SheetOp::Fold {
                        radius,
                        location,
                        flip,
                        flip_side,
                        ..
                    } => {
                        psection(ui, "sm_fold", "Fold", |ui| {
                            plabel(ui, "Fold Location");
                            ui.vertical(|ui| {
                                for l in FoldLocation::ALL {
                                    ui.radio_value(location, l, l.label());
                                }
                            });
                            ui.end_row();
                            field_row(ui, &mut fx, "Fold Angle", &snapshot, "angle");
                            plabel(ui, "Flip Controls");
                            ui.horizontal(|ui| {
                                ui.toggle_value(flip_side, "Flip Side")
                                    .on_hover_text("The other side of the line moves");
                                ui.toggle_value(flip, "Flip Direction")
                                    .on_hover_text("Fold the other way (up / down)");
                            });
                            ui.end_row();
                        });
                        psection(ui, "sm_fold_bend", "Bend Properties", |ui| {
                            radius_row(ui, radius, rule.bend_radius);
                        });
                    }
                    SheetOp::Contour {
                        flip,
                        direction,
                        width2,
                        centered,
                        width,
                        ..
                    } => {
                        psection(ui, "sm_contour", "Behavior", |ui| {
                            plabel(ui, "Width Extents");
                            egui::ComboBox::from_id_salt("sm_contour_extents")
                                .selected_text("Distance")
                                .show_ui(ui, |ui| {
                                    let _ = ui.selectable_label(true, "Distance").on_hover_text(
                                        "From the sketch plane, so far (Direction below)",
                                    );
                                    for (t, tip) in [
                                        ("Edge", "Along a sheet edge the profile starts on"),
                                        ("Width", "A width along that edge, centred or offset"),
                                        ("Offset", "Offsets from both ends of that edge"),
                                        ("From/To", "Between two faces, planes or points"),
                                    ] {
                                        ui.add_enabled(false, egui::Button::new(t).frame(false))
                                            .on_disabled_hover_text(format!(
                                                "{tip}: needs a contour flange on an existing                                                  sheet's edge, not yet (docs/spec/5.6-sheet-metal.md)"
                                            ));
                                    }
                                });
                            ui.end_row();
                            plabel(ui, "Direction");
                            ui.horizontal(|ui| {
                                for (d, tip) in [
                                    (ContourDirection::Default, "Along the sketch's normal"),
                                    (ContourDirection::Flipped, "Against the sketch's normal"),
                                    (ContourDirection::Symmetric, "Half the distance each way"),
                                    (
                                        ContourDirection::Asymmetric,
                                        "A distance each way (Distance, Distance 2)",
                                    ),
                                ] {
                                    let short = match d {
                                        ContourDirection::Default => "Default",
                                        ContourDirection::Flipped => "Flip",
                                        ContourDirection::Symmetric => "Sym",
                                        ContourDirection::Asymmetric => "Asym",
                                    };
                                    if ui
                                        .selectable_label(*direction == d, short)
                                        .on_hover_text(format!("{}: {tip}", d.label()))
                                        .clicked()
                                    {
                                        *direction = d;
                                        if d == ContourDirection::Asymmetric && *width2 <= 0.0 {
                                            *width2 = (*width / 2.0).round();
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                            field_row(ui, &mut fx, "Distance", &snapshot, "width");
                            if *direction == ContourDirection::Asymmetric {
                                field_row(ui, &mut fx, "Distance 2", &snapshot, "width2");
                            }
                            plabel(ui, "Position");
                            ui.horizontal(|ui| {
                                let mut pos = if *centered { 2 } else { u8::from(*flip) };
                                for (k, name, tip) in [
                                    (0u8, "Default", "The thickness on the profile's right side"),
                                    (1, "Flipped", "The thickness on the other side"),
                                    (
                                        2,
                                        "Center",
                                        "Centered: the thickness centred on the profile (Symmetric)",
                                    ),
                                ] {
                                    ui.selectable_value(&mut pos, k, name).on_hover_text(tip);
                                }
                                *centered = pos == 2;
                                if pos != 2 {
                                    *flip = pos == 1;
                                }
                            });
                            ui.end_row();
                        });
                        psection(ui, "sm_contour_bend", "Bend Properties", |ui| {
                            plabel(ui, "Bend Radius");
                            ui.label(format!("{:.3} mm (rule)", rule.bend_radius));
                            ui.end_row();
                            plabel(ui, "Thickness");
                            ui.label(format!("{:.3} mm (rule)", rule.thickness));
                            ui.end_row();
                        });
                    }
                    SheetOp::Cut {
                        extent,
                        across,
                        direction,
                        ..
                    } => {
                        psection(ui, "sm_cut", "Behavior", |ui| {
                            // The label column is narrow: the option's name
                            // goes with its check box.
                            plabel(ui, "Bends");
                            ui.checkbox(across, "Cut Across Bend").on_hover_text(
                            "The profile wraps across the bends past the face it lies on (through the thickness)",
                        );
                            ui.end_row();
                            if !*across {
                                plabel(ui, "Extents");
                                egui::ComboBox::from_id_salt("sm_cut_extent")
                                    .selected_text(extent.label())
                                    .show_ui(ui, |ui| {
                                        for (x, tip) in [
                                            (
                                                CutExtent::Thickness,
                                                "Through the face the sketch lies on",
                                            ),
                                            (
                                                CutExtent::Distance,
                                                "So deep into the material (a pocket)",
                                            ),
                                            (
                                                CutExtent::ThroughAll,
                                                "Through every wall in the direction",
                                            ),
                                            (
                                                CutExtent::To,
                                                "Up to a face or work plane parallel to the sketch",
                                            ),
                                            (
                                                CutExtent::ToNext,
                                                "Through the next wall in the direction",
                                            ),
                                        ] {
                                            ui.selectable_value(extent, x, x.label())
                                                .on_hover_text(tip);
                                        }
                                    });
                                ui.end_row();
                                if *extent == CutExtent::Distance {
                                    field_row(ui, &mut fx, "Distance", &snapshot, "depth");
                                }
                                if extent.has_direction() {
                                    plabel(ui, "Direction");
                                    let mut now = direction.unwrap_or_default();
                                    ui.horizontal(|ui| {
                                        for (x, tip) in [
                                            (
                                                CutDirection::Default,
                                                "Into the material: towards the nearest wall parallel to the sketch",
                                            ),
                                            (CutDirection::Flipped, "The other way"),
                                            (
                                                CutDirection::Symmetric,
                                                "Both ways (a Distance half on each side)",
                                            ),
                                        ] {
                                            // Short names: the value column is narrow.
                                            let name = match x {
                                                CutDirection::Default => "Default",
                                                CutDirection::Flipped => "Flip",
                                                CutDirection::Symmetric => "Both",
                                            };
                                            ui.selectable_value(&mut now, x, name)
                                                .on_hover_text(format!("{}: {tip}", x.label()));
                                        }
                                    });
                                    if Some(now) != *direction
                                        && (direction.is_some() || now != CutDirection::Default)
                                    {
                                        *direction = Some(now);
                                    }
                                    ui.end_row();
                                }
                            }
                        });
                    }
                    // Their sections are the planned panel's.
                    SheetOp::CornerRound { .. }
                    | SheetOp::CornerChamfer { .. }
                    | SheetOp::Bend { .. }
                    | SheetOp::Rip { .. }
                    | SheetOp::ContourRoll { .. }
                    | SheetOp::LoftedFlange { .. } => {}
                    SheetOp::CornerSeam {
                        body,
                        a,
                        b,
                        seam,
                        gap,
                        ratio,
                    } => {
                        let all = self.part().sheet_corners();
                        psection(ui, "sm_seam_corners", "Corners", |ui| {
                            plabel(ui, "Corner");
                            ui.vertical(|ui| {
                                if all.is_empty() {
                                    ui.weak("No two flanges meet at a corner");
                                }
                                for (k, c) in all.iter().enumerate() {
                                    let on = *a == c.a && *b == c.b;
                                    if ui
                                        .selectable_label(
                                            on,
                                            format!("{}  {} / {}", k + 1, c.a, c.b),
                                        )
                                        .on_hover_text("Also: click the numbered dot in the view")
                                        .clicked()
                                    {
                                        (*body, *a, *b) =
                                            (c.body.clone(), c.a.clone(), c.b.clone());
                                    }
                                }
                            });
                            ui.end_row();
                        });
                        psection(ui, "sm_seam", "Seam", |ui| {
                            plabel(ui, "Type");
                            ui.vertical(|ui| {
                                for (s, tip) in [
                                    (SeamType::SymmetricGap, "Both flanges stop the gap apart"),
                                    (
                                        SeamType::Overlap,
                                        "The first flange runs over the other's edge",
                                    ),
                                    (
                                        SeamType::ReverseOverlap,
                                        "The other flange runs over the first's edge",
                                    ),
                                ] {
                                    ui.radio_value(seam, s, s.label()).on_hover_text(tip);
                                }
                            });
                            ui.end_row();
                            plabel(ui, "Gap");
                            ui.horizontal(|ui| {
                                let mut own = gap.is_some();
                                if ui
                                    .checkbox(&mut own, "")
                                    .on_hover_text("Off: the rule's gap")
                                    .changed()
                                {
                                    *gap = own.then_some(rule.gap);
                                }
                                if gap.is_none() {
                                    ui.weak(format!("{:.3} mm (rule)", rule.gap));
                                }
                            });
                            ui.end_row();
                            if gap.is_some() {
                                field_row(ui, &mut fx, "Gap value", &snapshot, "gap");
                            }
                            if *seam != SeamType::SymmetricGap {
                                plabel(ui, "Percent Overlap");
                                ui.add(ExprValue::new(ratio).range(0.0..=1.0))
                                    .on_hover_text(
                                        "Of the thickness past the other's inner face (1 = flush)",
                                    );
                                ui.end_row();
                            }
                        });
                    }
                    SheetOp::Unfold {
                        body,
                        bends,
                        stationary,
                    } => {
                        psection(ui, "sm_unfold", "Sheet", |ui| {
                            plabel(ui, "Solid");
                            ui.label(body.as_str());
                            ui.end_row();
                            plabel(ui, "Stationary");
                            ui.label(stationary.as_deref().unwrap_or("base (default)"));
                            ui.end_row();
                            plabel(ui, "Bends");
                            ui.horizontal(|ui| {
                                if bends.is_empty() {
                                    ui.label("All bends (the whole sheet)");
                                } else {
                                    ui.label(format!("{} bend(s)", bends.len()))
                                        .on_hover_text(bends.join(", "));
                                }
                                if ui
                                    .add_enabled(
                                        !bends.is_empty(),
                                        egui::Button::new("Add All Bends"),
                                    )
                                    .on_hover_text(
                                        "Unfold the whole sheet (clears the chosen bends)",
                                    )
                                    .clicked()
                                {
                                    bends.clear();
                                    *stationary = None;
                                }
                            });
                            ui.end_row();
                        });
                    }
                    SheetOp::Refold { body, bends } => {
                        psection(ui, "sm_unfold", "Sheet", |ui| {
                            plabel(ui, "Solid");
                            ui.label(body.as_str());
                            ui.end_row();
                            plabel(ui, "Bends");
                            ui.vertical(|ui| {
                                if open_bends.is_empty() {
                                    ui.label("All bends (the whole sheet)");
                                }
                                for t in &open_bends {
                                    let mut on = bends.is_empty() || bends.contains(t);
                                    if ui
                                        .checkbox(&mut on, t.as_str())
                                        .on_hover_text("Fold this bend again")
                                        .changed()
                                    {
                                        if bends.is_empty() {
                                            *bends = open_bends.clone();
                                        }
                                        if on {
                                            if !bends.contains(t) {
                                                bends.push(t.clone());
                                            }
                                        } else {
                                            bends.retain(|b| b != t);
                                        }
                                        // Every one again = all of them.
                                        if bends.len() == open_bends.len() {
                                            bends.clear();
                                        }
                                    }
                                }
                            });
                            ui.end_row();
                        });
                    }
                },
                _ => {}
            }
            // Field commits (expressions, parameters).
            let commits = std::mem::take(&mut fx.commits);
            drop(fx);
            for (field, text) in commits {
                match self.part().apply_draft_field(&mut d.feature, field, &text) {
                    Ok(()) => self.file_status = None,
                    Err(e) => self.file_status = Some(Err(format!("{}: {e}", d.title()))),
                }
            }
            // An option that adds a selector (Height Extents To, Width Extents
            // Between, Cut To) makes it the active one at once: the next click
            // picks its reference (owner, 2026-11-23).
            if let Some(k) = newly_shown(&flow, &d.flow()) {
                d.active = k;
            }
            if let Some(k) = ev.activate {
                d.active = k;
            }
            if let Some(k) = ev.clear {
                sm_clear(&mut d, k);
                d.active = k;
            }
        }
        d.sync();
        self.sm.draft = Some(d.clone());
        // Rule 24: a standard plane from a plane row's quick choice (Cut To,
        // a Flange's Between / Height To reference).
        if let Some((k, p)) = ev.plane.take() {
            let pick = if k == "to" {
                Pick::Plane(p)
            } else {
                Pick::Ref(crate::part::sheet_metal::FlangeRef::Plane(p))
            };
            if let Some(sd) = self.sm.draft.as_mut() {
                sd.active = k;
            }
            self.sm_pick(pick, false);
        }
        if d.stub() {
            ui.add_space(4.0);
            ui.add(egui::Label::new(RichText::new(Planned::NOT_YET).weak()).wrap());
        }
        // The preview's state.
        let preview = self.sm_preview();
        let failed =
            matches!(&preview, Some(Err(e)) if e != super::PREVIEW_PENDING && !e.is_empty());
        match &preview {
            Some(Err(e)) if e == super::PREVIEW_PENDING => {
                ui.weak(e);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            Some(Err(e)) if !e.is_empty() => warning_box(ui, e),
            _ => {}
        }
        let ready = d.flow().ready() && !failed && !d.stub();
        super::theme::panel_footer(ui, |ui| {
            let size = egui::vec2(60.0, 22.0);
            if ui
                .add_enabled(ready, super::theme::ok_button("OK").min_size(size))
                .on_hover_text("Enter")
                .clicked()
            {
                self.sm_commit(false);
            }
            if d.edit.is_none()
                && (ui
                    .add_enabled(ready, egui::Button::new("Apply").min_size(size))
                    .on_hover_text("Create it and start the same command again")
                    .clicked()
                    || super::keys::panel_apply(ui, ready))
            {
                self.sm_commit(true);
            }
            if ui
                .add(egui::Button::new("Cancel").min_size(size))
                .on_hover_text("Esc")
                .clicked()
            {
                self.sm_cancel();
            }
        });
    }

    /// What each selector row shows.
    fn sm_selector_texts(&self, d: &SmDraft) -> Vec<(&'static str, String)> {
        if let Some(p) = &d.planned {
            return p
                .selectors()
                .iter()
                .filter_map(|s| {
                    let items = p.items(s.key);
                    // A count: model names are long and widened the panel.
                    (!items.is_empty()).then(|| (s.key, format!("{} selected", items.len())))
                })
                .collect();
        }
        let sketch_name = |id: &str| {
            self.part()
                .sketches
                .iter()
                .find(|s| s.id == id)
                .map(|s| s.name.clone())
                .unwrap_or_default()
        };
        match &d.feature {
            Feature::SheetFace(f) if !f.profiles.is_empty() => {
                vec![("profile", format!("{} profile", sketch_name(&f.sketch)))]
            }
            Feature::SheetFlange(f) if !f.edges.is_empty() => {
                vec![("edges", format!("{} edge(s)", f.edges.len()))]
            }
            Feature::SheetConvert(c) => vec![
                ("face", c.face.face.clone()),
                (
                    "bends",
                    if c.bends.is_empty() {
                        // Picked only for a solid with sharp edges.
                        "Select (optional)".to_owned()
                    } else {
                        format!("{} edge(s)", c.bends.len())
                    },
                ),
            ],
            Feature::SheetOp(o) => match &o.op {
                SheetOp::Hem { edges, .. } if !edges.is_empty() => {
                    vec![("edges", format!("{} edge(s)", edges.len()))]
                }
                SheetOp::Fold { sketch, line, .. } if !line.is_empty() => {
                    vec![("line", format!("line of {}", sketch_name(sketch)))]
                }
                SheetOp::Contour { sketch, .. } if !sketch.is_empty() => {
                    vec![("profile", sketch_name(sketch))]
                }
                SheetOp::Cut { profiles, .. } if !profiles.is_empty() => {
                    vec![("profiles", format!("{} profile(s)", profiles.len()))]
                }
                SheetOp::CornerSeam { a, b, .. } if !a.is_empty() => {
                    vec![("corner", format!("{a} / {b}"))]
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    fn sm_first_edge_length(&self, body: &str, edges: &[SheetEdge]) -> f64 {
        edges
            .first()
            .and_then(|e| self.part().sheet_edge_ends(body, e))
            .map_or(20.0, |(a, b)| (b - a).norm())
    }

    // ---- preview -----------------------------------------------------------

    /// The draft's result (new / changed faces), computed on a worker thread;
    /// `None` while inputs are missing.
    fn sm_preview(&self) -> Option<SmResult> {
        let d = self.sm.draft.as_ref()?;
        if !d.flow().ready() || d.stub() {
            return None;
        }
        let key = format!("{:?}|{:?}|{:?}", d.edit, d.sketch, d.feature);
        if let Some((k, r)) = &*self.sm.ready.borrow()
            && *k == key
        {
            return Some(r.clone());
        }
        {
            let mut job = self.sm.job.borrow_mut();
            if let Some((k, rx)) = job.as_ref() {
                match rx.try_recv() {
                    Ok(r) => {
                        let k = k.clone();
                        *job = None;
                        let same = k == key;
                        if let Ok(pv) = &r {
                            *self.sm.corners.borrow_mut() = pv.corners.clone();
                        }
                        *self.sm.ready.borrow_mut() = Some((k, r.clone()));
                        if same {
                            return Some(r);
                        }
                    }
                    Err(TryRecvError::Empty) => {
                        return Some(Err(super::PREVIEW_PENDING.into()));
                    }
                    Err(TryRecvError::Disconnected) => *job = None,
                }
            }
        }
        let mut trial = self.part().clone();
        let before = face_sigs(&trial);
        let (feature, edit, sketch) = (d.feature.clone(), d.edit, d.sketch);
        crate::diagnostics::activity(&format!("{} preview", d.title()));
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("sheet metal preview".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    build(&mut trial, feature.clone(), edit, sketch)
                        .map(|id| {
                            let mut pv = new_faces(&trial, &before, &id);
                            pv.found = convert_found(&trial, &feature);
                            std::sync::Arc::new(pv)
                        })
                        .map_err(|e| e.to_string())
                }))
                .unwrap_or_else(|_| Err("internal error while computing the preview".into()));
                let _ = tx.send(r);
            });
        if spawned.is_err() {
            return Some(Err("the preview could not be started".into()));
        }
        *self.sm.job.borrow_mut() = Some((key, rx));
        Some(Err(super::PREVIEW_PENDING.into()))
    }

    /// What the last finished Convert preview found: (bends, thickness).
    fn sm_found(&self) -> Option<(usize, f64)> {
        let d = self.sm.draft.as_ref()?;
        let key = format!("{:?}|{:?}|{:?}", d.edit, d.sketch, d.feature);
        match &*self.sm.ready.borrow() {
            Some((k, Ok(pv))) if *k == key => pv.found,
            _ => None,
        }
    }

    // ---- the view ----------------------------------------------------------

    /// Hover, picks, what the selectors hold and the preview in the view.
    /// Returns `true` when it took the click.
    pub(super) fn sm_view(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
        clicked: bool,
    ) -> bool {
        if self.sm.draft.is_none() {
            return false;
        }
        // The preview first (under the highlights).
        let preview = {
            let _t = super::frame_trace::span("sm preview");
            self.sm_preview()
        };
        match preview {
            Some(Ok(pv)) => {
                let _t = super::frame_trace::span("sm preview draw");
                self.sm_draw_preview(painter, rect, &pv)
            }
            Some(Err(e)) if e == super::PREVIEW_PENDING => {
                painter
                    .ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            _ => {}
        }
        let chosen = {
            let _t = super::frame_trace::span("sm chosen");
            self.sm_chosen()
        };
        for line in chosen {
            self.draw_visible_polyline(painter, rect, &line, Stroke::new(3.0, CHOSEN));
        }
        self.sm_draw_corners(painter, rect);
        let mut took = false;
        let remove = painter
            .ctx()
            .input(|i| i.modifiers.command || i.modifiers.ctrl);
        if let Some(p) = pointer {
            let hover = {
                let _t = super::frame_trace::span("sm hover");
                self.sm_corner_hover(p, rect)
                    .or_else(|| self.sm_hover(p, rect))
            };
            if let Some((_, lines)) = &hover {
                for line in lines {
                    self.draw_visible_polyline(painter, rect, line, Stroke::new(3.0, pick_color()));
                }
            }
            if clicked && let Some((pick, _)) = hover {
                self.sm_pick(pick, remove);
                took = true;
            }
        }
        took
    }

    /// The corners to show as numbered dots: every corner (Corner Seam), or
    /// the open Flange's own (its Corner Overrides rows).
    fn sm_corner_marks(
        &self,
    ) -> Vec<(
        String,
        Point3,
        Option<crate::part::sheet_metal::SheetCorner>,
    )> {
        match self.sm.draft.as_ref().map(|d| &d.feature) {
            Some(Feature::SheetOp(o)) if matches!(o.op, SheetOp::CornerSeam { .. }) => self
                .part()
                .sheet_corners()
                .into_iter()
                .enumerate()
                .map(|(k, c)| ((k + 1).to_string(), c.at + c.up * 2.0, Some(c)))
                .collect(),
            Some(Feature::SheetFlange(_)) => self
                .sm
                .corners
                .borrow()
                .iter()
                .enumerate()
                .map(|(k, &(_, _, at))| ((k + 1).to_string(), at, None))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn sm_draw_corners(&self, painter: &egui::Painter, rect: Rect) {
        let chosen = match self.sm.draft.as_ref().map(|d| &d.feature) {
            Some(Feature::SheetOp(o)) => match &o.op {
                SheetOp::CornerSeam { a, b, .. } => Some((a.clone(), b.clone())),
                _ => None,
            },
            _ => None,
        };
        for (label, at, c) in self.sm_corner_marks() {
            let Some(s) = self.camera.project(&at, rect) else {
                continue;
            };
            let on = c
                .as_ref()
                .zip(chosen.as_ref())
                .is_some_and(|(c, (a, b))| c.a == *a && c.b == *b);
            let fill = if on { CHOSEN } else { PREVIEW };
            painter.circle_filled(s, 9.0, fill);
            painter.circle_stroke(s, 9.0, Stroke::new(1.0, Color32::WHITE));
            painter.text(
                s,
                egui::Align2::CENTER_CENTER,
                label,
                egui::FontId::proportional(11.0),
                Color32::WHITE,
            );
        }
    }

    /// Corner Seam: the numbered dot under the cursor.
    fn sm_corner_hover(&self, p: Pos2, rect: Rect) -> Option<(Pick, Vec<Vec<Point3>>)> {
        self.sm_corner_marks()
            .into_iter()
            .filter_map(|(_, at, c)| {
                let s = self.camera.project(&at, rect)?;
                Some((s.distance(p), at, c?))
            })
            .filter(|(d, _, _)| *d < 12.0)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at, c)| {
                let line = vec![c.at, c.at + c.up * 15.0];
                let _ = at;
                (Pick::Corner(c), vec![line])
            })
    }

    fn sm_draw_preview(&self, painter: &egui::Painter, rect: Rect, pv: &std::sync::Arc<SmPreview>) {
        let view = super::HoverKey::new(Pos2::ZERO, rect, &self.camera, String::new());
        let mut drawn = self.sm.drawn.borrow_mut();
        if !drawn
            .as_ref()
            .is_some_and(|d| std::sync::Arc::ptr_eq(&d.preview, pv) && d.view == view)
        {
            let (mesh, lines) = self.sm_project_preview(rect, pv);
            *drawn = Some(SmDrawn {
                view,
                preview: pv.clone(),
                mesh: std::sync::Arc::new(mesh),
                lines,
            });
        }
        let Some(d) = drawn.as_ref() else {
            return;
        };
        painter.add(egui::Shape::Mesh(d.mesh.clone()));
        let stroke = Stroke::new(1.5, PREVIEW);
        for pts in &d.lines {
            painter.add(egui::Shape::line(pts.clone(), stroke));
        }
    }

    /// The preview's triangles and edges on the screen.
    fn sm_project_preview(&self, rect: Rect, pv: &SmPreview) -> (egui::Mesh, Vec<Vec<Pos2>>) {
        let (back, _) = self.camera.frame();
        // One view-projection matrix for every point (`project` built it per point).
        let map = self.camera.screen(rect);
        let step = (pv.tris.len() / 20000).max(1);
        let mut m = egui::Mesh::default();
        for [a, b, c] in pv.tris.iter().step_by(step) {
            let (Some(pa), Some(pb), Some(pc)) = (map.project(a), map.project(b), map.project(c))
            else {
                continue;
            };
            let n = (b - a).cross(&(c - a)).try_normalize(1e-18).unwrap_or(back);
            let s = (0.45 + 0.55 * n.dot(&back).abs()) as f32;
            let col = Color32::from_rgba_unmultiplied(
                (255.0 * s) as u8,
                (150.0 * s) as u8,
                (50.0 * s) as u8,
                90,
            );
            let i = m.vertices.len() as u32;
            for q in [pa, pb, pc] {
                m.colored_vertex(q, col);
            }
            m.add_triangle(i, i + 1, i + 2);
        }
        let lines = pv
            .edges
            .iter()
            .map(|e| e.iter().filter_map(|q| map.project(q)).collect())
            .collect();
        (m, lines)
    }

    /// What the selectors hold, as polylines.
    fn sm_chosen(&self) -> Vec<Vec<Point3>> {
        let Some(d) = &self.sm.draft else {
            return Vec::new();
        };
        if let Some(p) = &d.planned {
            return p.chosen();
        }
        let part = self.part();
        let mut out = Vec::new();
        let edge_line =
            |body: &str, e: &SheetEdge| part.sheet_edge_ends(body, e).map(|(a, b)| vec![a, b]);
        let region_lines =
            |i: Option<usize>, profiles: &[ProfileRef], own: bool, out: &mut Vec<Vec<Point3>>| {
                if let Some(ps) = i.and_then(|i| part.sketches.get(i)) {
                    let regions = if own {
                        ps.own_regions()
                    } else {
                        self.sketch_regions(&ps.sketch)
                    };
                    let pl = &ps.sketch.plane;
                    for pr in profiles {
                        if let Some(r) = pr.resolve(&regions) {
                            let mut pts: Vec<Point3> = r
                                .outer
                                .polygon(1e-2)
                                .iter()
                                .map(|q| pl.point_at(q.x, q.y))
                                .collect();
                            if let Some(f) = pts.first().copied() {
                                pts.push(f);
                            }
                            out.push(pts);
                        }
                    }
                }
            };
        match &d.feature {
            Feature::SheetFace(f) => region_lines(d.sketch, &f.profiles, false, &mut out),
            Feature::SheetFlange(f) => {
                out.extend(f.edges.iter().filter_map(|e| edge_line(&f.body, e)));
                // The references a Between / Height To holds (rule 23).
                for r in [&f.from, &f.to, &f.height_to].into_iter().flatten() {
                    out.extend(self.sm_ref_lines(r));
                }
            }
            Feature::SheetConvert(c) => {
                let opts = crate::kernel::TessellationOptions::default();
                for (fid, face) in part.body.faces() {
                    if !c.face.face.is_empty() && face.name.as_deref() == Some(c.face.face.as_str())
                    {
                        out.extend(
                            crate::part::select::edges_of_face(&part.body, fid)
                                .into_iter()
                                .filter_map(|e| part.body.sample_edge(e, &opts).ok()),
                        );
                    }
                }
                for b in &c.bends {
                    if let Some(e) = part.body.edges().map(|(e, _)| e).find(|&e| {
                        crate::part::blend::edge_ref(&part.body, e)
                            .is_some_and(|r| r.faces == b.faces)
                    }) && let Ok(p) = part.body.sample_edge(e, &opts)
                    {
                        out.push(p);
                    }
                }
            }
            Feature::SheetOp(o) => {
                match &o.op {
                    SheetOp::Hem { body, edges, .. } => {
                        out.extend(edges.iter().filter_map(|e| edge_line(body, e)));
                    }
                    SheetOp::Cut { profiles, to, .. } => {
                        region_lines(d.sketch, profiles, true, &mut out);
                        if let Some(to) = to {
                            out.extend(self.sm_ref_lines(
                                &crate::part::sheet_metal::FlangeRef::Plane(to.clone()),
                            ));
                        }
                    }
                    SheetOp::Fold { sketch, line, .. } => {
                        if let Some(l) = sketch_line(part, sketch, line) {
                            out.push(l);
                        }
                    }
                    SheetOp::Contour { sketch, .. } => {
                        if let Some(ps) = part.sketches.iter().find(|s| s.id == *sketch) {
                            out.extend(sketch_lines(ps));
                        }
                    }
                    SheetOp::CornerSeam { a, b, .. } if !a.is_empty() => {
                        if let Some(c) = part
                            .sheet_corners()
                            .into_iter()
                            .find(|c| c.a == *a && c.b == *b)
                        {
                            out.push(vec![c.at, c.at + c.up * 15.0]);
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        out
    }

    /// Where reference `r` lies along the line from `a` in direction `dd`
    /// (mm), as the regeneration projects it.
    fn sm_ref_along(
        &self,
        r: &crate::part::sheet_metal::FlangeRef,
        a: Point3,
        dd: Vector3,
    ) -> Option<f64> {
        use crate::part::sheet_metal::FlangeRef;
        let part = self.part();
        match r {
            FlangeRef::Point(p) => crate::part::placement::point_of(p, &part.body, &part.work)
                .ok()
                .map(|q| (q - a).dot(&dd)),
            FlangeRef::Plane(p) => {
                let pl = crate::part::placement::plane_of(p, &part.body, &part.work).ok()?;
                let n = pl.normal.into_inner();
                let den = dd.dot(&n);
                (den.abs() > 1e-9).then(|| (pl.origin - a).dot(&n) / den)
            }
        }
    }

    /// How a Flange reference is drawn (rule 23): a point as a small 3D
    /// cross, a face by its edges, a work / origin plane as a square round
    /// the first edge's middle seen in it.
    fn sm_ref_lines(&self, r: &crate::part::sheet_metal::FlangeRef) -> Vec<Vec<Point3>> {
        use crate::part::sheet_metal::FlangeRef;
        let part = self.part();
        let s = self.camera.distance * 0.012;
        match r {
            FlangeRef::Point(r) => {
                let Ok(at) = crate::part::placement::point_of(r, &part.body, &part.work) else {
                    return Vec::new();
                };
                [Vector3::x(), Vector3::y(), Vector3::z()]
                    .iter()
                    .map(|a| vec![at - a * s, at + a * s])
                    .collect()
            }
            FlangeRef::Plane(crate::part::PlaneRef::Face(name)) => {
                let opts = crate::kernel::TessellationOptions::default();
                part.body
                    .find_face(name)
                    .map(|f| {
                        crate::part::select::edges_of_face(&part.body, f)
                            .into_iter()
                            .filter_map(|e| part.body.sample_edge(e, &opts).ok())
                            .collect()
                    })
                    .unwrap_or_default()
            }
            FlangeRef::Plane(pr) => {
                let Ok(pl) = crate::part::placement::plane_of(pr, &part.body, &part.work) else {
                    return Vec::new();
                };
                let near = match self.sm.draft.as_ref().map(|d| &d.feature) {
                    Some(Feature::SheetFlange(f)) => f
                        .edges
                        .first()
                        .and_then(|e| part.sheet_edge_ends(&f.body, e))
                        .map(|(a, b)| nalgebra::center(&a, &b)),
                    _ => None,
                }
                .unwrap_or(self.camera.target);
                let c = pl.project(&near);
                let h = s * 8.0;
                let corner = |u: f64, v: f64| pl.point_at(c.x + u * h, c.y + v * h);
                vec![vec![
                    corner(-1.0, -1.0),
                    corner(1.0, -1.0),
                    corner(1.0, 1.0),
                    corner(-1.0, 1.0),
                    corner(-1.0, -1.0),
                ]]
            }
        }
    }

    /// What a click at `p` would pick for the active selector, with its outline.
    fn sm_hover(&self, p: Pos2, rect: Rect) -> Option<(Pick, Vec<Vec<Point3>>)> {
        use super::overlay;
        let d = self.sm.draft.as_ref()?;
        let flow = d.flow();
        let sel = flow.current()?;
        if d.planned.is_some() {
            return self.sm_planned_hover(p, rect, sel);
        }
        let part = self.part();
        let (o, dir) = self.camera.ray(p, rect)?;
        if sel.key == "bends"
            && matches!(&d.feature, Feature::SheetOp(o) if matches!(o.op, SheetOp::Unfold { .. }))
        {
            // A bend's round face: the bend it belongs to (a unit ray, so
            // the hit's parameter is in mm).
            let dir = dir.try_normalize(1e-12)?;
            let (f, t) = self.face_hit(&o, &dir)?;
            let hit = o + dir * t;
            let (body, tag) = part.sheet_bend_at(hit)?;
            let opts = crate::kernel::TessellationOptions::default();
            let lines = crate::part::select::edges_of_face(&part.body, f)
                .into_iter()
                .filter_map(|e| part.body.sample_edge(e, &opts).ok())
                .collect();
            return Some((Pick::SheetBend(body, tag), lines));
        }
        if sel.takes(PickKind::Region) {
            let cut =
                matches!(&d.feature, Feature::SheetOp(o) if matches!(o.op, SheetOp::Cut { .. }));
            for (i, ps) in part.sketches.iter().enumerate() {
                if !(ps.visible || d.sketch == Some(i)) {
                    continue;
                }
                let sk = &ps.sketch;
                let Some(world) = self.camera.ray_plane(p, rect, &sk.plane) else {
                    continue;
                };
                let uv = sk.plane.project(&world);
                // A Cut's profiles ignore projected edges (one rectangle
                // across a face's edge is one profile).
                let regions = if cut {
                    ps.own_regions()
                } else {
                    self.sketch_regions(sk)
                };
                if let Some(r) = regions
                    .iter()
                    .filter(|r| r.contains(uv))
                    .min_by(|a, b| a.area().total_cmp(&b.area()))
                {
                    let mut pts: Vec<Point3> = r
                        .outer
                        .polygon(1e-2)
                        .iter()
                        .map(|q| sk.plane.point_at(q.x, q.y))
                        .collect();
                    if let Some(f) = pts.first().copied() {
                        pts.push(f);
                    }
                    return Some((
                        Pick::Region(i, ProfileRef::of(r, r.interior_point())),
                        vec![pts],
                    ));
                }
            }
            return None;
        }
        if sel.takes(PickKind::SketchCurve) {
            for (i, ps) in part.sketches.iter().enumerate() {
                if !(ps.visible || d.sketch == Some(i)) {
                    continue;
                }
                if let Some((e, _)) =
                    overlay::pick_entity(&self.camera, rect, &ps.sketch, p, overlay::CURVE_SNAP_PX)
                    && let Some(crate::sketch::Entity::Line { .. }) = ps.sketch.entity(e)
                {
                    let key = crate::part::extrude::entity_key(e);
                    let lines = if d.active == "line" {
                        sketch_line(part, &ps.id, &key).into_iter().collect()
                    } else {
                        sketch_lines(ps)
                    };
                    return Some((Pick::Line(i, key), lines));
                }
            }
            return None;
        }
        if matches!(
            sel.key,
            "between_from" | "between_to" | "height_to" | "offset_from"
        ) {
            // A Flange's reference: a vertex / edge midpoint / work point, else a
            // planar face or a work / origin plane.
            use crate::part::sheet_metal::FlangeRef;
            let r = match self.vertex_under(p, rect) {
                Some(r) => FlangeRef::Point(r),
                None => FlangeRef::Plane(self.plane_under_pub(p, rect)?),
            };
            let lines = self.sm_ref_lines(&r);
            return Some((Pick::Ref(r), lines));
        }
        if sel.key == "edges" && d.loop_mode && matches!(d.feature, Feature::SheetFlange(_)) {
            // Edge Loop: every free sheet edge of the face's outline.
            // The selector takes edges, so the pick filter leaves faces out:
            // the face under the ray itself.
            let u = dir.try_normalize(1e-12)?;
            let (f, _) = self.picker().pick(&o, &u)?;
            let opts = crate::kernel::TessellationOptions::default();
            let mut picks = Vec::new();
            let mut lines = Vec::new();
            for e in crate::part::select::edges_of_face(&part.body, f) {
                let Ok(pts) = part.body.sample_edge(e, &opts) else {
                    continue;
                };
                let Some(mid) = crate::part::select::polyline_middle(&pts) else {
                    continue;
                };
                let Some((body, edge)) = part.sheet_edge_at(mid) else {
                    continue;
                };
                let Some((a, b)) = part.sheet_edge_ends(&body, &edge) else {
                    continue;
                };
                let ab = b - a;
                let t = rule_of(part).values().thickness;
                let along = |q: &Point3| {
                    let u = ((q - a).dot(&ab) / ab.norm_squared()).clamp(0.0, 1.0);
                    (a + ab * u - q).norm() < 0.05 * t
                };
                if pts.iter().all(along)
                    && self.sm_edge_free(&body, &edge, mid)
                    && !picks
                        .iter()
                        .any(|(_, x): &(String, SheetEdge)| x.name == edge.name)
                {
                    lines.push(vec![a, b]);
                    picks.push((body, edge));
                }
            }
            if picks.is_empty() {
                return None;
            }
            return Some((Pick::SheetEdges(picks), lines));
        }
        if sel.key == "to" {
            // Cut To: a planar face or a work / origin plane.
            let r = self.plane_under_pub(p, rect)?;
            let lines = self.sm_ref_lines(&crate::part::sheet_metal::FlangeRef::Plane(r.clone()));
            return Some((Pick::Plane(r), lines));
        }
        if sel.takes(PickKind::PlanarFace) {
            let dir = dir.try_normalize(1e-12)?;
            let (f, t) = self.face_hit(&o, &dir)?;
            let name = part.body.face(f)?.name.clone()?;
            let hit = o + dir * t;
            let opts = crate::kernel::TessellationOptions::default();
            let lines = crate::part::select::edges_of_face(&part.body, f)
                .into_iter()
                .filter_map(|e| part.body.sample_edge(e, &opts).ok())
                .collect();
            return Some((Pick::Face(name, hit), lines));
        }
        if sel.takes(PickKind::Edge) {
            let e = self.edge_under(p, rect)?;
            let opts = crate::kernel::TessellationOptions::default();
            let pts = part.body.sample_edge(e, &opts).ok()?;
            let at = pts
                .windows(2)
                .map(|w| super::closest_on_segment_pub(&w[0], &w[1], &o, &dir))
                .min_by(|a, b| {
                    let da = (a - o).cross(&dir).norm();
                    let db = (b - o).cross(&dir).norm();
                    da.total_cmp(&db)
                })?;
            return match &d.feature {
                Feature::SheetConvert(_) => {
                    let r = crate::part::blend::edge_ref(&part.body, e)?;
                    Some((Pick::Bend(r), vec![pts]))
                }
                Feature::SheetOp(op) if matches!(op.op, SheetOp::CornerSeam { .. }) => {
                    let c = part.sheet_corner_near(at, 1e3)?;
                    let line = vec![c.at, c.at + c.up * 15.0];
                    Some((Pick::Corner(c), vec![pts, line]))
                }
                _ => {
                    let (body, edge, line) = self.sm_free_sheet_edge(&pts, at)?;
                    Some((Pick::SheetEdge(body, edge), vec![line]))
                }
            };
        }
        None
    }

    /// What a planned command's active selector would take under `p`: model
    /// edges, faces, vertices, sketch curves or sketch points, by the
    /// selector's kinds in order.
    fn sm_planned_hover(
        &self,
        p: Pos2,
        rect: Rect,
        sel: &Selector,
    ) -> Option<(Pick, Vec<Vec<Point3>>)> {
        use super::overlay;
        let part = self.part();
        let (o, dir) = self.camera.ray(p, rect)?;
        let opts = crate::kernel::TessellationOptions::default();
        // A small cross marks a point (a size on screen, not in mm).
        let cross = |c: Point3| -> Vec<Vec<Point3>> {
            let s = self.camera.distance * 0.012;
            [Vector3::x(), Vector3::y(), Vector3::z()]
                .iter()
                .map(|a| vec![c - a * s, c + a * s])
                .collect()
        };
        for kind in sel.accepts {
            match kind {
                PickKind::Edge | PickKind::StraightEdge => {
                    let corners = self
                        .sm
                        .draft
                        .as_ref()
                        .and_then(|d| d.planned.as_ref())
                        .is_some_and(|pl| pl.corners_only(sel.key));
                    let rim = self.sm.draft.as_ref().is_some_and(|d| {
                        d.planned
                            .as_ref()
                            .is_some_and(|pl| pl.kind == PlannedKind::CornerChamfer)
                            && sel.key == "edge"
                    });
                    let sheet_edge = self.sm.draft.as_ref().is_some_and(|d| {
                        d.planned
                            .as_ref()
                            .is_some_and(|pl| pl.kind == PlannedKind::Bend)
                    });
                    if let Some(e) = self.edge_under(p, rect)
                        && (!corners || self.sm_corner_edge(e))
                        && let Ok(pts) = part.body.sample_edge(e, &opts)
                    {
                        let name = if corners {
                            self.sm_corner_id(e)
                        } else if sheet_edge {
                            // Bend: the sheet and its own name of the edge.
                            crate::part::select::polyline_middle(&pts)
                                .and_then(|m| part.sheet_edge_at(m))
                                .map(|(body, se)| format!("{body}|{}", se.name))
                        } else if rim {
                            // The angle is measured from the rim face along the edge.
                            self.sm_edge_faces(e)
                                .into_iter()
                                .find(|n| n.contains(":rim."))
                        } else {
                            Some(
                                part.body
                                    .edge(e)
                                    .and_then(|x| x.name.clone())
                                    .unwrap_or_else(|| "edge".into()),
                            )
                        };
                        if let Some(name) = name {
                            return Some((Pick::Item(name, vec![pts.clone()]), vec![pts]));
                        }
                    }
                }
                PickKind::Face | PickKind::PlanarFace => {
                    if let Some((f, t)) = self.face_hit(&o, &dir)
                        && let Some(name) = part.body.face(f).and_then(|x| x.name.clone())
                    {
                        let rip = self.sm.draft.as_ref().is_some_and(|d| {
                            d.planned
                                .as_ref()
                                .is_some_and(|pl| pl.kind == PlannedKind::Rip)
                        });
                        if rip {
                            // Rip: the sheet, the face and the clicked point on it.
                            let body = crate::part::select::body_of_face(&part.body, f)?;
                            // The hit point needs the ray as a unit vector.
                            let u = dir.try_normalize(1e-12)?;
                            let hit = self
                                .face_hit(&o, &u)
                                .map_or(o + dir * t, |(_, s)| o + u * s);
                            let mut lines: Vec<Vec<Point3>> = vec![vec![hit, hit]];
                            lines.extend(
                                crate::part::select::edges_of_face(&part.body, f)
                                    .into_iter()
                                    .filter_map(|e| part.body.sample_edge(e, &opts).ok()),
                            );
                            return Some((
                                Pick::Item(format!("{body}|{name}"), lines.clone()),
                                lines,
                            ));
                        }
                        if sel.key == "feature" {
                            // Corner Round by Feature: every corner of the feature
                            // the face belongs to.
                            let items = self.sm_feature_corners(&name);
                            let lines: Vec<Vec<Point3>> =
                                items.iter().flat_map(|i| i.1.iter().cloned()).collect();
                            return Some((Pick::Items(items), lines));
                        }
                        let lines: Vec<Vec<Point3>> =
                            crate::part::select::edges_of_face(&part.body, f)
                                .into_iter()
                                .filter_map(|e| part.body.sample_edge(e, &opts).ok())
                                .collect();
                        return Some((Pick::Item(name, lines.clone()), lines));
                    }
                }
                PickKind::Point => {
                    if let Some(r) = self.vertex_under(p, rect)
                        && let Ok(at) = crate::part::placement::point_of(&r, &part.body, &part.work)
                    {
                        let name = match &r {
                            crate::part::PointRef::Vertex(n)
                            | crate::part::PointRef::EdgeMid(n)
                            | crate::part::PointRef::Work(n)
                            | crate::part::PointRef::Context(n) => n.clone(),
                            crate::part::PointRef::PartOrigin => "Center Point".into(),
                        };
                        let lines = cross(at);
                        return Some((Pick::Item(name, lines.clone()), lines));
                    }
                }
                PickKind::SketchPoint => {
                    for ps in part.sketches.iter().filter(|s| s.visible) {
                        let sk = &ps.sketch;
                        if let Some(id) =
                            overlay::pick_point(&self.camera, rect, sk, p, overlay::POINT_SNAP_PX)
                            && let Some(pt) = sk.point(id)
                        {
                            let at = sk.plane.point_at(pt.position.x, pt.position.y);
                            let lines = cross(at);
                            let name = format!("{} point {:?}", ps.name, id);
                            return Some((Pick::Item(name, lines.clone()), lines));
                        }
                    }
                }
                PickKind::SketchCurve => {
                    for ps in part.sketches.iter().filter(|s| s.visible) {
                        let sk = &ps.sketch;
                        if let Some((e, _)) =
                            overlay::pick_entity(&self.camera, rect, sk, p, overlay::CURVE_SNAP_PX)
                        {
                            let line: Vec<Point3> = overlay::polyline(sk, e)
                                .iter()
                                .map(|q| sk.plane.point_at(q.x, q.y))
                                .collect();
                            let name =
                                // `<sketch id>|<entity key>`: what the panel's op needs.
                                format!("{}|{}", ps.id, crate::part::extrude::entity_key(e));
                            return Some((Pick::Item(name, vec![line.clone()]), vec![line]));
                        }
                    }
                }
                _ => {}
            }
        }
        None
    }

    /// Whether a flange can stand on `edge` (cached per edge and model: the
    /// trial runs once, not every frame).
    /// The free sheet edge a model edge (its samples `pts`, a point `at` on
    /// it) runs along, with the sheet edge's line — only an edge a flange can
    /// stand on (owner, 2026-10-26): not a thickness edge or a bend's edge
    /// snapped to one nearby, nor an edge with a bend on it already.
    fn sm_free_sheet_edge(
        &self,
        pts: &[Point3],
        at: Point3,
    ) -> Option<(String, SheetEdge, Vec<Point3>)> {
        let part = self.part();
        let (body, edge) = part.sheet_edge_at(at)?;
        let (a, b) = part.sheet_edge_ends(&body, &edge)?;
        let t = rule_of(part).values().thickness;
        let ab = b - a;
        let along = |q: &Point3| {
            let u = ((q - a).dot(&ab) / ab.norm_squared()).clamp(0.0, 1.0);
            (a + ab * u - q).norm() < 0.05 * t
        };
        if !(pts.iter().all(along) && self.sm_edge_free(&body, &edge, at)) {
            return None;
        }
        Some((body, edge, vec![a, b]))
    }

    /// Model edge `e` as a free sheet edge (the selection menu's Flange / Hem).
    pub(super) fn sm_sheet_edge_of(&self, e: crate::kernel::EdgeId) -> Option<(String, SheetEdge)> {
        if !self.is_sheet_metal() {
            return None;
        }
        let body = &self.part().body;
        let opts = crate::kernel::TessellationOptions::default();
        let pts = body.sample_edge(e, &opts).ok()?;
        let at = crate::part::select::polyline_middle(&pts)?;
        self.sm_free_sheet_edge(&pts, at).map(|(b, x, _)| (b, x))
    }

    /// Model edge `e` as a corner of the sheet (the selection menu's Corner
    /// Seam): a thickness edge where two flanges meet.
    pub(super) fn sm_corner_of(
        &self,
        e: crate::kernel::EdgeId,
    ) -> Option<crate::part::sheet_metal::SheetCorner> {
        if !self.is_sheet_metal() || !self.sm_corner_edge(e) {
            return None;
        }
        let body = &self.part().body;
        let opts = crate::kernel::TessellationOptions::default();
        let pts = body.sample_edge(e, &opts).ok()?;
        let at = crate::part::select::polyline_middle(&pts)?;
        let t = rule_of(self.part()).values().thickness;
        let c = self.part().sheet_corner_near(at, 1e3)?;
        let h = (at - c.at).dot(&c.up).max(0.0);
        ((at - (c.at + c.up * h)).norm() < 3.0 * t + 1.0).then_some(c)
    }

    /// Starts Flange / Hem / Corner Seam with the selected edges as their
    /// first input (rule 17).
    pub(super) fn sm_start_with_edges(
        &mut self,
        a: super::ribbon::Action,
        edges: &[crate::kernel::EdgeId],
    ) {
        use super::ribbon::Action;
        let picks: Vec<Pick> = edges
            .iter()
            .filter_map(|&e| match a {
                Action::SmCornerSeam => self.sm_corner_of(e).map(Pick::Corner),
                _ => self.sm_sheet_edge_of(e).map(|(b, x)| Pick::SheetEdge(b, x)),
            })
            .collect();
        self.sm_apply(a);
        if self.sm.draft.is_none() {
            return;
        }
        for p in picks {
            self.sm_pick(p, false);
        }
    }

    fn sm_edge_free(&self, body: &str, edge: &SheetEdge, at: Point3) -> bool {
        let key = (self.body_key(), format!("{body}/{}", edge.name));
        if let Some(&ok) = self.sm.free.borrow().get(&key) {
            return ok;
        }
        let ok = self.part().sheet_edge_can_flange(body, at);
        let mut cache = self.sm.free.borrow_mut();
        if cache.len() > 512 {
            cache.clear();
        }
        cache.insert(key, ok);
        ok
    }

    /// A corner edge of a sheet: straight, as long as the thickness, between
    /// two planar faces that are not in one plane (the side faces meeting
    /// at a corner). Edges along the sheet, bend lines and hole edges are not.
    fn sm_corner_edge(&self, e: crate::kernel::EdgeId) -> bool {
        let part = self.part();
        let body = &part.body;
        let t = rule_of(part).values().thickness;
        let Some(x) = body.edge(e) else {
            return false;
        };
        let (Some(a), Some(b)) = (body.vertex(x.start), body.vertex(x.end)) else {
            return false;
        };
        if body.edge_direction(e).is_none() || ((b.point - a.point).norm() - t).abs() > 0.02 * t {
            return false;
        }
        let normals: Vec<Vector3> = self
            .picker()
            .faces_of(e)
            .into_iter()
            .filter_map(|f| match body.surface(body.face(f)?.surface)? {
                crate::kernel::Surface::Plane(pl) => Some(pl.normal.into_inner()),
                _ => None,
            })
            .collect();
        // Outside and inside corners (an inside one is filled, spec 5.6).
        matches!(normals.as_slice(), [n1, n2] if n1.dot(n2).abs() < 0.999)
    }

    /// The names of the faces along edge `e`.
    fn sm_edge_faces(&self, e: crate::kernel::EdgeId) -> Vec<String> {
        let body = &self.part().body;
        let mut v: Vec<String> = self
            .picker()
            .faces_of(e)
            .into_iter()
            .filter_map(|f| body.face(f)?.name.clone())
            .collect();
        v.sort();
        v
    }

    /// A corner edge as Corner Round / Corner Chamfer store it: its two rim
    /// faces, `<face a>|<face b>`.
    fn sm_corner_id(&self, e: crate::kernel::EdgeId) -> Option<String> {
        match self.sm_edge_faces(e).as_slice() {
            [a, b] => Some(format!("{a}|{b}")),
            _ => None,
        }
    }

    /// Every corner edge of the sheet metal feature that made face `face`
    /// (its panel `<body>:<feature>.<k>:…`, or the base `<body>:base:…`).
    fn sm_feature_corners(&self, face: &str) -> Vec<(String, Vec<Vec<Point3>>)> {
        let owner = |n: &str| -> Option<String> {
            let mut it = n.split(':');
            let body = it.next()?;
            let panel = it.next()?;
            Some(match panel.split_once('.') {
                Some((feature, _)) => format!("{body}:{feature}"),
                None => format!("{body}:{panel}"),
            })
        };
        let Some(want) = owner(face) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for (e, pts) in self.edge_polylines().iter() {
            if !self.sm_corner_edge(*e) {
                continue;
            }
            let faces = self.sm_edge_faces(*e);
            if faces.len() == 2
                && faces
                    .iter()
                    .all(|f| owner(f).as_deref() == Some(want.as_str()))
            {
                out.push((format!("{}|{}", faces[0], faces[1]), vec![pts.clone()]));
            }
        }
        out
    }

    /// The highlight of a stored corner: the corner edge with its faces
    /// nearest its point (else the point).
    fn sm_corner_line(&self, c: &crate::part::sheet_metal::CornerEdge) -> Vec<Point3> {
        let hint = Point3::from(c.hint);
        let mut best: Option<(f64, Vec<Point3>)> = None;
        for (e, pts) in self.edge_polylines().iter() {
            if self.sm_edge_faces(*e).as_slice() != [c.faces[0].clone(), c.faces[1].clone()] {
                continue;
            }
            let d = pts
                .iter()
                .map(|p| (p - hint).norm())
                .fold(f64::MAX, f64::min);
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, pts.clone()));
            }
        }
        best.map_or_else(|| vec![hint, hint], |b| b.1)
    }

    /// The open command takes a box of edges: its active selector takes
    /// several corner edges (Corner Round, Corner Chamfer).
    pub(super) fn sm_box_wanted(&self) -> bool {
        let Some(d) = &self.sm.draft else {
            return false;
        };
        let Some(pl) = &d.planned else {
            return false;
        };
        let flow = d.flow();
        flow.current()
            .is_some_and(|s| !s.single && pl.corners_only(s.key))
    }

    /// A box from `a` to `b` (window left to right, crossing right to
    /// left, as the idle box): every corner edge it takes goes into the
    /// active selector; `remove` (Ctrl) takes them out.
    pub(super) fn sm_box_pick(&mut self, rect: Rect, a: Pos2, b: Pos2, remove: bool) {
        if !self.sm_box_wanted() {
            return;
        }
        let r = Rect::from_two_pos(a, b);
        let window = self.select.box_mode.is_window(a.x, b.x);
        let mut taken = Vec::new();
        for (e, pts) in self.edge_polylines().iter() {
            let s: Vec<Pos2> = pts
                .iter()
                .filter_map(|q| self.camera.project(q, rect))
                .collect();
            let inside = !s.is_empty()
                && if window {
                    s.iter().all(|p| r.contains(*p))
                } else {
                    s.iter().any(|p| r.contains(*p))
                };
            if inside
                && self.sm_corner_edge(*e)
                && let Some(id) = self.sm_corner_id(*e)
            {
                taken.push((id, vec![pts.clone()]));
            }
        }
        let Some(d) = self.sm.draft.as_mut() else {
            return;
        };
        let key = d.flow().current().map(|s| s.key);
        if let (Some(pl), Some(key)) = (d.planned.as_mut(), key) {
            for item in taken {
                if remove {
                    pl.remove(key, &item.0);
                } else {
                    pl.add(key, item);
                }
            }
        }
        d.sync();
    }

    /// Applies a pick to the active selector (`remove`: Ctrl+click takes
    /// an edge out).
    fn sm_pick(&mut self, pick: Pick, remove: bool) {
        if let (Some(d), Pick::Items(items)) = (self.sm.draft.as_mut(), &pick)
            && let Some(p) = d.planned.as_mut()
        {
            if let Some(s) = Flow::new(p.selectors(), Some(d.active)).current() {
                for item in items {
                    if remove {
                        p.remove(s.key, &item.0);
                    } else {
                        p.add(s.key, item.clone());
                    }
                }
            }
            d.sync();
            return;
        }
        if let (Some(d), Pick::Item(id, lines)) = (self.sm.draft.as_mut(), &pick)
            && let Some(p) = d.planned.as_mut()
        {
            let flow = Flow::new(p.selectors(), Some(d.active));
            if let Some(s) = flow.current() {
                p.toggle(s.key, s.single, (id.clone(), lines.clone()));
            }
            let mut flow = Flow::new(p.selectors(), Some(d.active));
            if flow.picked()
                && let Some(k) = flow.active_key()
            {
                d.active = k;
            }
            d.sync();
            return;
        }
        // The same edge on the sheet's other face (a second click switches
        // between the top and the bottom edge, owner 2026-10-26).
        let other = match &pick {
            Pick::SheetEdge(body, e) => self.sm_other_face_edge(body, e),
            _ => None,
        };
        let fold_body = match &pick {
            Pick::Line(i, key) => self
                .part()
                .sketches
                .get(*i)
                .and_then(|ps| sketch_line(self.part(), &ps.id, key))
                .and_then(|l| {
                    let mid = Point3::from((l[0].coords + l[1].coords) * 0.5);
                    self.part().sheet_body_at(mid)
                }),
            _ => None,
        };
        // Unfold's Stationary Reference: the panel under the face pick.
        let panel = match &pick {
            Pick::Face(_, hit) => self.part().sheet_panel_at(*hit),
            _ => None,
        };
        let sid = match &pick {
            Pick::Region(i, _) | Pick::Line(i, _) => {
                self.part().sketches.get(*i).map(|p| p.id.clone())
            }
            _ => None,
        };
        let Some(d) = self.sm.draft.as_mut() else {
            return;
        };
        let mut status = None;
        let active = d.active;
        match (&mut d.feature, pick) {
            (Feature::SheetFlange(f), Pick::Ref(r)) => match active {
                "between_from" | "offset_from" => f.from = Some(r),
                "between_to" => f.to = Some(r),
                _ => f.height_to = Some(r),
            },
            (Feature::SheetFlange(f), Pick::SheetEdges(list)) => {
                for (body, e) in list {
                    if f.edges.is_empty() {
                        f.body = body.clone();
                    }
                    if f.body == body && !f.edges.iter().any(|x| x.name == e.name) {
                        f.edges.push(e);
                    }
                }
            }
            (Feature::SheetFace(f), Pick::Region(i, pr)) => {
                f.sketch = sid.unwrap_or_default();
                f.profiles = vec![pr];
                d.sketch = Some(i);
            }
            (Feature::SheetFlange(f), Pick::SheetEdge(body, e)) => {
                toggle_edge(
                    &mut f.body,
                    &mut f.edges,
                    body,
                    e,
                    other,
                    remove,
                    &mut status,
                );
            }
            (Feature::SheetConvert(c), Pick::Face(name, hit)) => {
                c.face = crate::part::shell::FaceRef {
                    face: name,
                    hint: [hit.x, hit.y, hit.z],
                };
                c.recognize = c.bends.is_empty();
            }
            (Feature::SheetConvert(c), Pick::Bend(r)) => {
                match c.bends.iter().position(|b| b.faces == r.faces) {
                    Some(k) => {
                        c.bends.remove(k);
                    }
                    None => c.bends.push(r),
                }
                c.recognize = c.bends.is_empty();
            }
            (Feature::SheetOp(o), pick) => match (&mut o.op, pick) {
                (
                    SheetOp::Unfold {
                        body, stationary, ..
                    },
                    Pick::Face(..),
                ) => match panel {
                    Some((b, name)) if *body == b => *stationary = Some(name),
                    _ => {
                        status = Some(
                            "Unfold: the stationary face must be a flat face of the sheet"
                                .to_owned(),
                        );
                    }
                },
                (SheetOp::Unfold { body, bends, .. }, Pick::SheetBend(b, tag)) => {
                    if *body != b {
                        status = Some("Unfold: the bend is on another sheet".to_owned());
                    } else if let Some(k) = bends.iter().position(|t| *t == tag) {
                        bends.remove(k);
                    } else if !remove {
                        bends.push(tag);
                    }
                }
                (SheetOp::Hem { body, edges, .. }, Pick::SheetEdge(b, e)) => {
                    toggle_edge(body, edges, b, e, other, remove, &mut status);
                }
                (
                    SheetOp::Fold {
                        body, sketch, line, ..
                    },
                    Pick::Line(i, key),
                ) => {
                    *sketch = sid.unwrap_or_default();
                    *line = key;
                    d.sketch = Some(i);
                    match fold_body {
                        Some(b) => *body = b,
                        None => {
                            status =
                                Some("Fold: the line must lie on a face of the sheet".to_owned());
                        }
                    }
                }
                (SheetOp::Contour { sketch, .. }, Pick::Line(i, _)) => {
                    *sketch = sid.unwrap_or_default();
                    d.sketch = Some(i);
                }
                (
                    SheetOp::Cut {
                        sketch, profiles, ..
                    },
                    Pick::Region(i, pr),
                ) => {
                    let id = sid.unwrap_or_default();
                    if *sketch != id {
                        *sketch = id;
                        profiles.clear();
                    }
                    match profiles.iter().position(|p| p.sources == pr.sources) {
                        Some(k) => {
                            profiles.remove(k);
                        }
                        None => profiles.push(pr),
                    }
                    d.sketch = Some(i);
                }
                (SheetOp::Cut { to, .. }, Pick::Plane(r)) => *to = Some(r),
                (SheetOp::CornerSeam { body, a, b, .. }, Pick::Corner(c)) => {
                    *body = c.body;
                    *a = c.a;
                    *b = c.b;
                }
                _ => {}
            },
            _ => {}
        }
        // A single pick moves on.
        let mut flow = d.flow();
        if flow.picked()
            && let Some(k) = flow.active_key()
        {
            d.active = k;
        }
        if let Some(s) = status {
            self.file_status = Some(Err(s));
        }
    }

    /// The edge on the sheet's other face along `e` (top ↔ bottom).
    fn sm_other_face_edge(&self, body: &str, e: &SheetEdge) -> Option<SheetEdge> {
        let name = if let Some(s) = e.name.strip_suffix(":top") {
            format!("{s}:bottom")
        } else {
            format!("{}:top", e.name.strip_suffix(":bottom")?)
        };
        let (_, _, n, _) = self.part().sheet_edge_frame(body, e)?;
        let t = rule_of(self.part()).thickness;
        let at = Point3::from(e.hint) - n * t;
        Some(SheetEdge {
            name,
            hint: [at.x, at.y, at.z],
        })
    }

    // ---- manipulators ------------------------------------------------------

    /// Drag handles: Flange height arrows and angle arcs (one pair per
    /// bend) and width offsets, Hem length, Contour Flange distance.
    pub(super) fn sm_handles(&self) -> Vec<super::manip::Handle> {
        use super::manip::{DragGeom, Handle};
        let Some(d) = &self.sm.draft else {
            return Vec::new();
        };
        let _t = super::frame_trace::span("sm handles");
        let part = self.part();
        let arrow = |field: &'static str, origin: Point3, dir: Vector3, len: f64| {
            let tip = origin + dir * len;
            Handle {
                field,
                path: vec![origin, tip],
                grip: tip,
                geom: DragGeom::Linear {
                    origin,
                    dir,
                    scale: 1.0,
                },
                arrow: Some(dir),
                angle: false,
                signed: false,
            }
        };
        let rule = rule_of(part).values();
        match &d.feature {
            Feature::SheetFlange(f) => {
                let Some(e) = f.edges.first() else {
                    return Vec::new();
                };
                let Some((a, b, n, out)) = part.sheet_edge_frame(&f.body, e) else {
                    return Vec::new();
                };
                let len = (b - a).norm();
                if len < 1e-6 {
                    return Vec::new();
                }
                let dd = (b - a) / len;
                // Width from an offset reference: where it lies along the edge.
                let at = f
                    .from
                    .as_ref()
                    .filter(|_| f.width_from_reference())
                    .and_then(|r| self.sm_ref_along(r, a, dd));
                let (o1, o2) = f.spans_at(len, at).unwrap_or((f.offset1, f.offset2));
                let reach = (len * 0.08).clamp(3.0, 20.0);
                let side = |field: &'static str, origin: Point3, dir: Vector3, off: f64| {
                    let grip = origin + dir * off;
                    Handle {
                        field,
                        path: vec![grip - dir * reach, grip],
                        grip,
                        geom: DragGeom::Linear {
                            origin,
                            dir,
                            scale: 1.0,
                        },
                        arrow: Some(-dir),
                        angle: false,
                        signed: false,
                    }
                };
                // The flange rises along out·cos θ + up·sin θ from the
                // middle of what it covers.
                let up = if f.flip { -n } else { n };
                let rise = (out * f.angle.cos() + up * f.angle.sin()).normalize();
                let mid = a + dd * (o1 + (len - o1 - o2) * 0.5);
                // The width's own arrow: from `origin` along `dir`, the value
                // `scale` times the distance (2: centred, both sides move).
                let width = |origin: Point3, dir: Vector3, scale: f64| {
                    let grip = origin + dir * (f.width / scale);
                    Handle {
                        field: "width",
                        path: vec![grip - dir * reach, grip],
                        grip,
                        geom: DragGeom::Linear { origin, dir, scale },
                        arrow: Some(dir),
                        angle: false,
                        signed: false,
                    }
                };
                let mut hs = vec![
                    arrow("height", mid, rise, f.height),
                    flange_angle_handle("angle", mid, out, up, f.angle, f.height),
                ];
                // Width Extents: arrows at the flange's ends edit the values
                // the panel shows (rule 12); Between: the references decide.
                match f.extents {
                    FlangeWidth::Edge | FlangeWidth::Offset => {
                        hs.push(side("offset1", a, dd, o1));
                        hs.push(side("offset2", b, -dd, o2));
                    }
                    FlangeWidth::Width if f.centered => {
                        let centre = a + dd * (len * 0.5);
                        hs.push(width(centre, dd, 2.0));
                        hs.push(width(centre, -dd, 2.0));
                    }
                    FlangeWidth::Width => {
                        // From the reference's foot (or the edge's start)
                        // towards the edge's farther end.
                        let s0 = at.unwrap_or(0.0);
                        let sense =
                            crate::part::sheet_metal::SheetFlangeFeature::width_sense(s0, len);
                        let foot = a + dd * s0;
                        let dir = dd * sense;
                        hs.push(side("offset1", foot, dir, f.offset1));
                        hs.push(width(foot + dir * f.offset1, dir, 1.0));
                    }
                    FlangeWidth::Between => {}
                }
                // Height To: the reference decides, no arrow drags it.
                if f.height_to.is_some() {
                    hs.retain(|h| h.field != "height");
                }
                // Further bends: each starts where the one before ends (its
                // virtual sharp; thickness and radius are left out — the
                // handles only need to sit on the bend they drag) and turns
                // on about the same axis unless flipped.
                let (mut o, mut out, mut up, mut rise, mut h) = (mid, out, up, rise, f.height);
                for (k, bend) in f.bends.iter().enumerate() {
                    let Some((hf, af)) = crate::part::sheet_metal::bend_fields(k) else {
                        break;
                    };
                    let turn = out.cross(&up).cross(&rise);
                    o += rise * h;
                    (out, up) = (rise, if bend.flip { -turn } else { turn });
                    rise = (out * bend.angle.cos() + up * bend.angle.sin()).normalize();
                    h = bend.height;
                    hs.push(arrow(hf, o, rise, h));
                    hs.push(flange_angle_handle(af, o, out, up, bend.angle, h));
                }
                hs
            }
            Feature::SheetOp(o) => match &o.op {
                SheetOp::Hem {
                    body,
                    edges,
                    length,
                    gap,
                    flip,
                    hem_type,
                    radius,
                    angle,
                } => {
                    let Some(e) = edges.first() else {
                        return Vec::new();
                    };
                    let Some((a, b, n, out)) = part.sheet_edge_frame(body, e) else {
                        return Vec::new();
                    };
                    let t = rule.thickness;
                    let g = gap.unwrap_or(t * 0.5);
                    let mid = Point3::from((a.coords + b.coords) * 0.5);
                    match hem_type {
                        // Saved before the hem types: it rolls round the edge and
                        // back over the other face.
                        None => {
                            let back = if *flip { n } else { -n };
                            let mid = mid + out * (g + t) + back * (g + t);
                            vec![arrow("length", mid, -out, *length)]
                        }
                        Some(ty) => {
                            // Over the picked face; the outer face stays at the edge.
                            let side = if *flip { -n } else { n };
                            if ty.by_radius() {
                                let r = radius.unwrap_or(t);
                                // The bend's centre: in from the edge, over the face.
                                let o = mid - out * (r + t) + side * r;
                                let a = angle.unwrap_or(crate::part::sheet_metal::HEM_ANGLE);
                                vec![flange_angle_handle(
                                    "angle",
                                    o,
                                    -side,
                                    out,
                                    a,
                                    4.0 * (r + t),
                                )]
                            } else {
                                let mid = mid + side * (g + t);
                                vec![arrow("length", mid, -out, *length)]
                            }
                        }
                    }
                }
                SheetOp::Contour {
                    sketch,
                    width,
                    width2,
                    direction,
                    ..
                } => {
                    let Some(ps) = part.sketches.iter().find(|s| s.id == *sketch) else {
                        return Vec::new();
                    };
                    let Some(first) = sketch_lines(ps).into_iter().next() else {
                        return Vec::new();
                    };
                    let n = ps.sketch.plane.normal.into_inner();
                    let o = first[0];
                    // Each arrow's length is the field it drags.
                    match direction {
                        ContourDirection::Default => vec![arrow("width", o, n, *width)],
                        ContourDirection::Flipped => vec![arrow("width", o, -n, *width)],
                        ContourDirection::Symmetric => {
                            vec![arrow("width", o - n * (*width / 2.0), n, *width)]
                        }
                        ContourDirection::Asymmetric => vec![
                            arrow("width", o, n, *width),
                            arrow("width2", o, -n, *width2),
                        ],
                    }
                }
                _ => Vec::new(),
            },
            _ => Vec::new(),
        }
    }

    /// An arrow was dragged to `v`.
    pub(super) fn sm_manip(&mut self, field: &str, v: f64) {
        if matches!(field, "offset1" | "offset2") {
            let ends = match self.sm.draft.as_ref().map(|d| &d.feature) {
                Some(Feature::SheetFlange(f)) => f
                    .edges
                    .first()
                    .and_then(|e| self.part().sheet_edge_ends(&f.body, e)),
                _ => None,
            };
            let Some((a, b)) = ends else {
                return;
            };
            let len = (b - a).norm();
            if let Some(d) = self.sm.draft.as_mut()
                && let Feature::SheetFlange(f) = &mut d.feature
            {
                let room = |other: f64| (len - other - 1.0).max(0.0);
                if f.extents == FlangeWidth::Width {
                    // Width from an offset: the start moves, the width stays.
                    f.offset1 = v.clamp(0.0, room(f.width - 1.0));
                } else {
                    let (o1, o2) = f.spans(len).unwrap_or((0.0, 0.0));
                    // Dragged ends of a whole-edge flange: Offset from now on.
                    f.extents = FlangeWidth::Offset;
                    (f.offset1, f.offset2) = (o1, o2);
                    if field == "offset1" {
                        f.offset1 = v.clamp(0.0, room(f.offset2));
                    } else {
                        f.offset2 = v.clamp(0.0, room(f.offset1));
                    }
                }
                for k in ["offset1", "offset2"] {
                    if let Some(p) = f.params.0.get_mut(k) {
                        p.expr = None;
                    }
                }
            }
            return;
        }
        if field == "width" {
            let ends = match self.sm.draft.as_ref().map(|d| &d.feature) {
                Some(Feature::SheetFlange(f)) => f
                    .edges
                    .first()
                    .and_then(|e| self.part().sheet_edge_ends(&f.body, e)),
                _ => None,
            };
            let Some((a, b)) = ends else {
                return;
            };
            let len = (b - a).norm();
            if let Some(d) = self.sm.draft.as_mut()
                && let Feature::SheetFlange(f) = &mut d.feature
            {
                let most = if f.centered { len } else { len - f.offset1 };
                f.width = v.clamp(1.0_f64.min(most), most.max(1.0));
                if let Some(p) = f.params.0.get_mut("width") {
                    p.expr = None;
                }
            }
            return;
        }
        if v <= 1e-6 {
            return;
        }
        // A flange bends 1°..180° (past 180° the arc's grip is on the far
        // side: it stops at the nearer end).
        let angle = field.starts_with("angle");
        let v = match () {
            _ if angle && v > PI => {
                if v > 1.5 * PI {
                    MIN_ANGLE
                } else {
                    PI
                }
            }
            _ if angle => v.max(MIN_ANGLE),
            _ => v,
        };
        if let Some(d) = self.sm.draft.as_mut() {
            crate::part::params::set_feature_field_value(&mut d.feature, field, v);
        }
    }

    /// The open sheet metal command's value of a handle's field.
    pub(super) fn sm_handle_value(&self, field: &str) -> Option<f64> {
        let d = self.sm.draft.as_ref()?;
        crate::part::params::feature_value(&d.feature, field)
    }

    // ---- Sheet Metal Defaults, Flat Pattern --------------------------------

    /// The Flat Pattern view's bend lines: centre lines dashed, up in green
    /// and down in red (as the DXF layers), the bend zones' edges thin grey,
    /// and a note "UP 90° R2" at each centre line (Inventor: up = towards
    /// the viewer of the flat's top face).
    pub(super) fn sm_flat_lines(&self, painter: &egui::Painter, rect: Rect) {
        if !self.sm.flat || !self.is_sheet_metal() {
            return;
        }
        const UP: Color32 = Color32::from_rgb(30, 150, 60);
        const DOWN: Color32 = Color32::from_rgb(200, 50, 40);
        let zone = Stroke::new(1.0, Color32::from_gray(110));
        let part = self.part();
        for body in self.sm_sheets() {
            for (k, l) in part.flat_bend_lines(&body).iter().enumerate() {
                let colour = if l.bend.up { UP } else { DOWN };
                for z in &l.zone {
                    if let (Some(a), Some(b)) = (
                        self.camera.project(&z[0], rect),
                        self.camera.project(&z[1], rect),
                    ) {
                        painter.line_segment([a, b], zone);
                    }
                }
                let (Some(a), Some(b)) = (
                    self.camera.project(&l.centre[0], rect),
                    self.camera.project(&l.centre[1], rect),
                ) else {
                    continue;
                };
                painter.extend(egui::Shape::dashed_line(
                    &[a, b],
                    Stroke::new(1.5, colour),
                    8.0,
                    4.0,
                ));
                let note = format!(
                    "{} {} {:.0}° R{}",
                    k + 1,
                    if l.bend.up { "UP" } else { "DOWN" },
                    l.bend.angle_deg,
                    trim_number(l.bend.radius)
                );
                let mid = a + (b - a) * 0.5;
                painter.text(
                    mid + egui::vec2(4.0, -4.0),
                    egui::Align2::LEFT_BOTTOM,
                    note,
                    egui::FontId::proportional(11.0),
                    colour,
                );
            }
        }
    }

    /// Sheet Metal Defaults window (Inventor's dialog: the rule's values).
    pub(super) fn sm_defaults_window(&mut self, ctx: &egui::Context) {
        let Some(mut r) = self.sm.defaults.clone() else {
            return;
        };
        if self.sm.rules.is_none() {
            let dir = crate::sheet_rules::user_dir();
            self.sm.rules = Some(crate::sheet_rules::RuleLibrary::with_user(dir.as_deref()));
        }
        let (lib, problems) = self.sm.rules.clone().unwrap_or_default();
        let mut open = true;
        let mut apply = false;
        let mut reload = false;
        let mut edit_file = false;
        let win = egui::Window::new("Sheet Metal Defaults")
            .open(&mut open)
            .resizable(false)
            .collapsible(false);
        self.layout
            .place("sm_defaults", ctx.content_rect(), false, win)
            .show(ctx, |ui| {
                egui::Grid::new("sm_rule")
                    .num_columns(2)
                    .min_col_width(super::panels::label_width(ui.ctx()))
                    .show(ui, |ui| {
                        // The rule table: a material filter, then its rules.
                        plabel(ui, "Material");
                        let shown = self
                            .sm
                            .rule_material
                            .clone()
                            .unwrap_or_else(|| "All".into());
                        egui::ComboBox::from_id_salt("sm_rule_material")
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.sm.rule_material, None, "All");
                                for m in lib.materials() {
                                    ui.selectable_value(
                                        &mut self.sm.rule_material,
                                        Some(m.to_owned()),
                                        m,
                                    );
                                }
                            })
                            .response
                            .on_hover_text("Show the rules of one material");
                        ui.end_row();
                        plabel(ui, "Rule");
                        let current = r.rule.as_deref().and_then(|n| lib.rule(n));
                        let label = match (&r.rule, current) {
                            (Some(n), Some(rule)) if rule.matches(&r) => n.clone(),
                            (Some(n), Some(_)) => format!("{n} (edited)"),
                            (Some(n), None) => format!("{n} (not in the table)"),
                            (None, _) => "Own values".into(),
                        };
                        let mut picked: Option<crate::sheet_rules::SheetRule> = None;
                        egui::ComboBox::from_id_salt("sm_rule_name")
                            .selected_text(label)
                            .width(220.0)
                            .show_ui(ui, |ui| {
                                for rule in lib.rules.iter().filter(|x| {
                                    self.sm
                                        .rule_material
                                        .as_deref()
                                        .is_none_or(|m| x.material == m)
                                }) {
                                    let on = r.rule.as_deref() == Some(rule.name.as_str());
                                    let tip = format!(
                                        "{}: {} mm, K {:.2}{}",
                                        rule.material,
                                        rule.thickness,
                                        rule.k_factor,
                                        if rule.note.is_empty() {
                                            String::new()
                                        } else {
                                            format!(" — {}", rule.note)
                                        }
                                    );
                                    if ui.selectable_label(on, &rule.name).on_hover_text(tip).clicked() {
                                        picked = Some(rule.clone());
                                    }
                                }
                            })
                            .response
                            .on_hover_text(
                                "A rule of the table fills every value below (Edit Rules File changes the table)",
                            );
                        if let Some(rule) = picked {
                            r = rule.defaults();
                        }
                        ui.end_row();
                        plabel(ui, "Thickness");
                        ui.add(ExprValue::new(&mut r.thickness).suffix(" mm"));
                        ui.end_row();
                        plabel(ui, "Unfold Rule");
                        ui.label("Linear (K-factor)")
                            .on_hover_text("BA = angle × (R + K × T); bend tables are planned");
                        ui.end_row();
                        plabel(ui, "K-factor");
                        ui.add(ExprValue::new(&mut r.k_factor).range(0.0..=1.0));
                        ui.end_row();
                        let t = r.thickness;
                        for (label, slot, def) in [
                            ("Bend Radius", &mut r.bend_radius, t),
                            ("Relief Width", &mut r.relief_width, t),
                            ("Relief Depth", &mut r.relief_depth, t * 0.5),
                            ("Corner Relief Size", &mut r.corner_relief, t * 4.0),
                            ("Gap", &mut r.gap, t),
                        ] {
                            plabel(ui, label);
                            ui.horizontal(|ui| {
                                let mut own = slot.is_some();
                                if ui
                                    .checkbox(&mut own, "")
                                    .on_hover_text("Off: follows the thickness")
                                    .changed()
                                {
                                    *slot = own.then_some(def);
                                }
                                match slot.as_mut() {
                                    Some(v) => {
                                        ui.add(ExprValue::new(v).suffix(" mm"));
                                    }
                                    None => {
                                        ui.weak(format!("{def:.3} mm (from Thickness)"));
                                    }
                                }
                            });
                            ui.end_row();
                        }
                        plabel(ui, "Corner Relief Shape");
                        egui::ComboBox::from_id_salt("sm_corner")
                            .selected_text(r.corner_shape.label())
                            .show_ui(ui, |ui| {
                                for c in CornerRelief::ALL {
                                    ui.selectable_value(&mut r.corner_shape, c, c.label());
                                }
                            });
                        ui.end_row();
                    });
                if let Err(e) = r.validate() {
                    ui.colored_label(super::theme::tokens().error, e);
                }
                ui.horizontal(|ui| {
                    edit_file = ui
                        .button("Edit Rules File...")
                        .on_hover_text(
                            "Opens the rule table in your spreadsheet program (Excel): one rule per row; save, then Reload",
                        )
                        .clicked();
                    reload = ui
                        .button("Reload")
                        .on_hover_text("Reads the rule table again")
                        .clicked();
                });
                for p in &problems {
                    ui.colored_label(super::theme::tokens().warning, p);
                }
                if let Some(n) = &self.sm.rules_note {
                    ui.weak(n);
                }
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(r.validate().is_ok(), super::theme::ok_button("OK"))
                        .clicked()
                    {
                        apply = true;
                    }
                    if ui.button("Cancel").clicked() {
                        self.sm.defaults = None;
                    }
                });
            });
        if edit_file {
            self.sm.rules_note = Some(
                match crate::sheet_rules::ensure_user_file()
                    .and_then(|p| crate::sheet_rules::open_in_default_app(&p).map(|()| p))
                {
                    Ok(p) => format!("{} (save it, then Reload)", p.display()),
                    Err(e) => format!("Edit Rules File: {e}"),
                },
            );
        }
        if reload {
            let dir = crate::sheet_rules::user_dir();
            let fresh = crate::sheet_rules::RuleLibrary::with_user(dir.as_deref());
            self.sm.rules_note = Some(format!("{} rules", fresh.0.rules.len()));
            self.sm.rules = Some(fresh);
        }
        if apply {
            self.checkpoint("Sheet Metal Defaults");
            // The rule's material becomes the part's (Inventor: Material By
            // Sheet Metal Rule), when the material library has it.
            if let Some(m) = r
                .rule
                .as_deref()
                .and_then(|n| lib.rule(n))
                .map(|x| x.material.clone())
                .filter(|m| self.mat.lib.material(m).is_some())
                && self.part().material.as_deref().unwrap_or("Generic") != m
            {
                let mat_lib = self.mat.lib.clone();
                if let Err(e) = self.part_mut().set_material(Some(&m), &mat_lib) {
                    self.file_status = Some(Err(format!("Sheet Metal Defaults: {e}")));
                }
            }
            self.part_mut().sheet_metal = Some(r.clone());
            if let Err(e) = self.part_mut().regenerate() {
                self.file_status = Some(Err(e.to_string()));
            }
            self.scene_dirty = true;
            self.sm.defaults = None;
            return;
        }
        if !open {
            self.sm.defaults = None;
        } else if self.sm.defaults.is_some() {
            self.sm.defaults = Some(r);
        }
    }

    /// The flat patterns for the view (when Flat Pattern is on): a part of
    /// their solids.
    pub(super) fn sm_flat_part(&self) -> Option<PartDocument> {
        if !self.sm.flat || !self.is_sheet_metal() {
            return None;
        }
        // One sheet body (the usual case): its cached B-rep; several are
        // converted together.
        let part = self.part();
        let body = if part.sheet_models.len() == 1 {
            let (name, st) = part.sheet_models.iter().next()?;
            st.flat_brep(name)?.clone()
        } else {
            let flats = part.flat_patterns();
            if flats.is_empty() {
                return None;
            }
            let solids: Vec<_> = flats.into_iter().map(|f| f.solid).collect();
            crate::kernel::exact::to_brep(&solids).ok()?
        };
        Some(PartDocument {
            body,
            material: self.part().material.clone(),
            ..Default::default()
        })
    }

    /// Flat Pattern facts in Properties.
    pub(super) fn sm_flat_info(&self, ui: &mut egui::Ui) {
        // Per frame: extents and bend lines only (the flat solids are built
        // for the view once, not here).
        let part = self.part();
        for body in self.sm_sheets() {
            let Some(x) = part.flat_extents_of(&body) else {
                continue;
            };
            let bends: Vec<_> = part
                .flat_bend_lines(&body)
                .into_iter()
                .map(|l| l.bend)
                .collect();
            ui.label(RichText::new(format!("Flat Pattern of {body}")).strong());
            ui.label("Flat Pattern Extents")
                .on_hover_text("FLAT PATTERN EXTENTS LENGTH / WIDTH / AREA (also BOM columns)");
            ui.label(format!("Length {:.2} mm", x.length));
            ui.label(format!("Width {:.2} mm", x.width));
            ui.label(format!("Area {:.2} mm²", x.area));
            ui.label(format!("{} bend(s)", bends.len()));
            ui.weak("Lines: up green, down red").on_hover_text(
                "In the view: bend centre lines dashed (up green, down red), bend zones grey",
            );
            for (k, b) in bends.iter().enumerate() {
                ui.weak(format!(
                    "Bend {}: {:.1}° {} R {:.2}, allowance {:.3} mm",
                    k + 1,
                    b.angle_deg,
                    if b.up { "up" } else { "down" },
                    b.radius,
                    b.allowance
                ));
            }
        }
    }
}

/// The command name of sheet metal feature `f` (panel title).
pub(super) fn feature_title(f: &Feature) -> &'static str {
    match f {
        Feature::SheetFace(_) => "Face",
        Feature::SheetFlange(_) => "Flange",
        Feature::SheetConvert(_) => "Convert to Sheet Metal",
        Feature::SheetOp(o) => match o.op {
            SheetOp::Hem { .. } => "Hem",
            SheetOp::Fold { .. } => "Fold",
            SheetOp::Contour { .. } => "Contour Flange",
            SheetOp::Cut { .. } => "Cut",
            SheetOp::CornerSeam { .. } => "Corner Seam",
            SheetOp::CornerRound { .. } => "Corner Round",
            SheetOp::CornerChamfer { .. } => "Corner Chamfer",
            SheetOp::Bend { .. } => "Bend",
            SheetOp::Rip { .. } => "Rip",
            SheetOp::ContourRoll { .. } => "Contour Roll",
            SheetOp::LoftedFlange { .. } => "Lofted Flange",
            SheetOp::Unfold { .. } => "Unfold",
            SheetOp::Refold { .. } => "Refold",
        },
        _ => "Sheet Metal",
    }
}

/// The icon of the sheet metal command named `title` (browser, panels).
pub(super) fn command_icon(title: &str) -> super::icons::Icon {
    super::commands::COMMANDS
        .iter()
        .find(|c| c.id.starts_with("sm.") && c.name == title)
        .map_or(super::icons::Icon::SheetMetal, |c| c.icon)
}

/// The icon of sheet metal feature `f`.
pub(super) fn feature_icon(f: &Feature) -> super::icons::Icon {
    command_icon(feature_title(f))
}

/// Default / Flipped as two toggles (Inventor's direction buttons).
/// Flange › Further Bends: each bend after the first on the far edge of the
/// one before (Distance, Angle, Direction), removed with `x`, added with Add
/// Bend (a copy of the last).
fn further_bends(ui: &mut egui::Ui, fx: &mut Fields, f: &mut SheetFlangeFeature, snap: &Feature) {
    use crate::part::sheet_metal::{MAX_FLANGE_BENDS, bend_fields};
    let mut remove = None;
    psection(ui, "sm_flange_bends", "Further Bends", |ui| {
        for (k, b) in f.bends.iter_mut().enumerate() {
            let Some((h, a)) = bend_fields(k) else {
                break;
            };
            plabel(ui, &format!("Bend {}", k + 2));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut b.flip, false, "Default")
                    .on_hover_text("Turns the same way as the bend before it");
                ui.selectable_value(&mut b.flip, true, "Flipped")
                    .on_hover_text("Turns the other way than the bend before it");
                if super::theme::glyph(ui, super::theme::Glyph::Close)
                    .on_hover_text("Remove this bend")
                    .clicked()
                {
                    remove = Some(k);
                }
            });
            ui.end_row();
            field_row(ui, fx, "Distance", snap, h);
            field_row(ui, fx, "Angle", snap, a);
        }
        plabel(ui, "");
        let more = f.bends.len() < MAX_FLANGE_BENDS;
        if ui
            .add_enabled(more, egui::Button::new("Add Bend"))
            .on_hover_text(
                "Another bend on the far edge of the last one, in this Flange \
                 (a copy of the last bend; at most 16)",
            )
            .clicked()
        {
            f.add_bend();
        }
        ui.end_row();
    });
    if let Some(k) = remove {
        f.remove_bend(k);
    }
}

fn direction_row(ui: &mut egui::Ui, flip: &mut bool, tip: &str) {
    ui.horizontal(|ui| {
        ui.selectable_value(flip, false, "Default");
        ui.selectable_value(flip, true, "Flipped")
            .on_hover_text(tip);
    });
}

/// Bend Radius: the rule's, or an own value.
fn radius_row(ui: &mut egui::Ui, radius: &mut Option<f64>, rule: f64) {
    plabel(ui, "Bend Radius");
    ui.horizontal(|ui| {
        let mut own = radius.is_some();
        if ui
            .checkbox(&mut own, "")
            .on_hover_text("Off: the rule's radius")
            .changed()
        {
            *radius = own.then_some(rule);
        }
        match radius.as_mut() {
            Some(r) => {
                ui.add(ExprValue::new(r).suffix(" mm"));
            }
            None => {
                ui.weak(format!("{rule:.3} mm (rule)"));
            }
        }
    });
    ui.end_row();
}

/// A click on a sheet edge (all on one sheet): a new edge is added; a
/// second click on a chosen edge switches it to the same edge on the other
/// face of the sheet (`other`: top ↔ bottom, which also turns the flange
/// to the other side); a click on the other face's edge of a chosen one
/// takes that one instead; with `remove` (Ctrl+click) the edge is taken out.
#[allow(clippy::too_many_arguments)]
fn toggle_edge(
    sheet: &mut String,
    edges: &mut Vec<SheetEdge>,
    body: String,
    e: SheetEdge,
    other: Option<SheetEdge>,
    remove: bool,
    status: &mut Option<String>,
) {
    if sheet.is_empty() || edges.is_empty() {
        *sheet = body;
    } else if *sheet != body {
        *status = Some("Sheet metal: the edges must be on one sheet".into());
        return;
    }
    let same = edges.iter().position(|x| x.name == e.name);
    let twin = other
        .as_ref()
        .and_then(|o| edges.iter().position(|x| x.name == o.name));
    if remove {
        edges.retain(|x| x.name != e.name && other.as_ref().is_none_or(|o| x.name != o.name));
        return;
    }
    match (same, twin, other) {
        (Some(k), _, Some(o)) => edges[k] = o,
        (Some(k), _, None) => {
            edges.remove(k);
        }
        (None, Some(k), _) => edges[k] = e,
        (None, None, _) => edges.push(e),
    }
}

/// A rule value or the feature's own (a check box and a field).
fn override_row(ui: &mut egui::Ui, label: &str, slot: &mut Option<f64>, rule: f64) {
    plabel(ui, label);
    ui.horizontal(|ui| {
        let mut own = slot.is_some();
        if ui
            .checkbox(&mut own, "")
            .on_hover_text("Off: the rule's value")
            .changed()
        {
            *slot = own.then_some(rule);
        }
        match slot.as_mut() {
            Some(v) => {
                ui.add(ExprValue::new(v).suffix(" mm"));
            }
            None => {
                ui.weak(format!("{rule:.3} mm (rule)"));
            }
        }
    });
    ui.end_row();
}

/// The world line of sketch line `key` of sketch `sketch`.
fn sketch_line(part: &PartDocument, sketch: &str, key: &str) -> Option<Vec<Point3>> {
    let ps = part.sketches.iter().find(|s| s.id == sketch)?;
    let sk = &ps.sketch;
    sk.entities().find_map(|(id, e)| match e {
        crate::sketch::Entity::Line { start, end }
            if crate::part::extrude::entity_key(id) == key =>
        {
            let (a, b) = (sk.point(*start)?.position, sk.point(*end)?.position);
            Some(vec![
                sk.plane.point_at(a.x, a.y),
                sk.plane.point_at(b.x, b.y),
            ])
        }
        _ => None,
    })
}

/// Every line of a sketch in world coordinates (a Contour Flange's profile).
fn sketch_lines(ps: &crate::part::PartSketch) -> Vec<Vec<Point3>> {
    let sk = &ps.sketch;
    sk.entities()
        .filter_map(|(id, e)| match e {
            crate::sketch::Entity::Line { start, end }
                if sk.style(id) == crate::sketch::Style::Normal && !ps.is_reference(id) =>
            {
                let (a, b) = (sk.point(*start)?.position, sk.point(*end)?.position);
                Some(vec![
                    sk.plane.point_at(a.x, a.y),
                    sk.plane.point_at(b.x, b.y),
                ])
            }
            _ => None,
        })
        .collect()
}

/// Clears the selector `key` of a draft.
/// The first selector of `after` that `before` did not have and that holds
/// nothing yet: the input an option just asked for.
fn newly_shown(before: &Flow, after: &Flow) -> Option<&'static str> {
    after
        .selectors
        .iter()
        .find(|s| s.count == 0 && !before.selectors.iter().any(|b| b.key == s.key))
        .map(|s| s.key)
}

fn sm_clear(d: &mut SmDraft, key: &str) {
    if let Some(p) = d.planned.as_mut() {
        p.clear(key);
        return;
    }
    match (&mut d.feature, key) {
        (Feature::SheetFace(f), "profile") => f.profiles.clear(),
        (Feature::SheetFlange(f), "edges") => f.edges.clear(),
        (Feature::SheetFlange(f), "between_from" | "offset_from") => f.from = None,
        (Feature::SheetFlange(f), "between_to") => f.to = None,
        (Feature::SheetFlange(f), "height_to") => f.height_to = None,
        (Feature::SheetConvert(c), "face") => c.face.face.clear(),
        (Feature::SheetConvert(c), "bends") => c.bends.clear(),
        (Feature::SheetOp(_), _) => sm_clear_inputs(&mut d.feature),
        _ => {}
    }
}

/// The inputs of a feature cleared (Apply starts the next one).
fn sm_clear_inputs(f: &mut Feature) {
    match f {
        Feature::SheetFace(f) => f.profiles.clear(),
        Feature::SheetFlange(f) => f.edges.clear(),
        Feature::SheetConvert(c) => {
            c.face.face.clear();
            c.bends.clear();
        }
        Feature::SheetOp(o) => match &mut o.op {
            SheetOp::Hem { edges, .. } => edges.clear(),
            SheetOp::Fold { line, .. } => line.clear(),
            SheetOp::Contour { sketch, .. } => sketch.clear(),
            SheetOp::Cut { profiles, .. } => profiles.clear(),
            SheetOp::CornerSeam { a, b, .. } => {
                a.clear();
                b.clear();
            }
            _ => {}
        },
        _ => {}
    }
}

/// A length without trailing zeros (`2`, `2.5`, `0.75`).
fn trim_number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{OriginPlane, SketchOptions, SketchPlacement};
    use crate::sketch::Point2;

    /// A 100 × 60 Face on XY, 2 mm.
    fn plate() -> PartDocument {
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
        let prof = vec![ProfileRef::of(&r[0], r[0].interior_point())];
        // Through the panel's own path: draft, flow, build.
        let d = SmDraft {
            feature: Feature::SheetFace(SheetFaceFeature {
                id: String::new(),
                name: String::new(),
                sketch: p.sketches[i].id.clone(),
                profiles: prof,
                flip: false,
            }),
            sketch: Some(i),
            active: "profile",
            edit: None,
            crumb: Default::default(),
            planned: None,
            height_to: false,
            loop_mode: false,
        };
        assert!(d.flow().ready());
        let before = Default::default();
        let id = build(&mut p, d.feature, None, d.sketch).unwrap();
        let pv = new_faces(&p, &before, &id);
        assert!(
            !pv.tris.is_empty() && !pv.edges.is_empty(),
            "a Face previews"
        );
        p
    }

    /// Convert of an imported sheet through the panel's path: the base face
    /// alone is enough, and the preview reports the bends and the thickness
    /// it found (the owner saw no sign of them before OK).
    #[test]
    fn convert_of_an_imported_sheet_reports_what_it_found() {
        use crate::part::import::ImportOp;
        use crate::part::{BodyOp, BodyOpFeature};
        let mut src = plate();
        let (body, edge) = src.sheet_edge_at(Point3::new(50.0, 0.0, 2.0)).unwrap();
        src.add_sheet_flange(SheetFlangeFeature::new(&body, vec![edge], 20.0))
            .unwrap();
        let text = crate::kernel::exact::step_text(&src.exact_bodies.0, "Sheet").unwrap();
        let mut p = PartDocument::default();
        p.make_sheet_metal(None);
        p.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
            "sheet.step",
            text.as_str(),
        ))))
        .unwrap();
        let body = p.exact_bodies.0[0].name.clone().unwrap();
        // The bottom face (z = 0) under the plate's middle.
        let hit = Point3::new(50.0, 30.0, 0.0);
        let face = p
            .body
            .faces()
            .find_map(|(_, f)| {
                let Some(crate::kernel::Surface::Plane(pl)) = p.body.surface(f.surface) else {
                    return None;
                };
                ((hit - pl.origin).dot(&pl.normal).abs() < 1e-6 && pl.normal.z < -0.5)
                    .then(|| f.name.clone())
                    .flatten()
            })
            .unwrap();
        let mut d = SmDraft::new(
            Feature::SheetConvert(SheetConvertFeature {
                id: String::new(),
                name: String::new(),
                body,
                face: crate::part::shell::FaceRef {
                    face: String::new(),
                    hint: [0.0; 3],
                },
                bends: Vec::new(),
                recognize: false,
            }),
            "face",
        );
        if let Feature::SheetConvert(c) = &mut d.feature {
            c.face = crate::part::shell::FaceRef {
                face,
                hint: [hit.x, hit.y, hit.z],
            };
            c.recognize = c.bends.is_empty();
        }
        assert!(d.flow().ready(), "the base face alone is enough");
        let id = build(&mut p, d.feature.clone(), None, None).unwrap();
        assert!(!id.is_empty());
        let (n, t) = convert_found(&p, &d.feature).expect("found");
        assert_eq!(n, 1, "one bend");
        assert!((t - 2.0).abs() < 1e-6, "thickness {t}");
    }

    fn names(p: &PartDocument) -> std::collections::HashMap<String, Option<FaceSig>> {
        face_sigs(p)
    }

    /// Every command through its draft: the flow asks for its inputs, then
    /// `build` makes the feature and the preview shows new faces only.
    #[test]
    fn every_command_builds_and_previews() {
        let base = plate();
        let body = base.sheet_models.keys().next().unwrap().clone();
        let (_, edge) = base.sheet_edge_at(Point3::new(50.0, 0.0, 2.0)).unwrap();
        // Flange: needs edges; previews only its own faces.
        let mut f = SheetFlangeFeature::new("", Vec::new(), 20.0);
        let mut d = SmDraft::new(Feature::SheetFlange(f.clone()), "edges");
        assert!(!d.flow().ready());
        let mut status = None;
        // The same edge on the bottom face (what a second click switches to).
        let bottom = SheetEdge {
            name: edge.name.replace(":top", ":bottom"),
            hint: [edge.hint[0], edge.hint[1], 0.0],
        };
        toggle_edge(
            &mut f.body,
            &mut f.edges,
            body.clone(),
            edge.clone(),
            Some(bottom.clone()),
            false,
            &mut status,
        );
        assert_eq!(f.edges.len(), 1);
        d.feature = Feature::SheetFlange(f.clone());
        assert!(d.flow().ready());
        let mut p = base.clone();
        let before = names(&p);
        let id = build(&mut p, d.feature.clone(), None, None).unwrap();
        let pv = new_faces(&p, &before, &id);
        let all: usize = p
            .body
            .faces()
            .filter_map(|(_, f)| f.mesh.as_ref())
            .map(|m| m.triangles.len())
            .sum();
        // The new faces and the changed ones (the plate is set back at the
        // bend), not the whole part twice.
        assert!(
            !pv.tris.is_empty() && pv.tris.len() <= all,
            "the new and changed faces"
        );
        // Edit Feature: the same draft with a new height replaces it.
        let k = p.features.iter().position(|x| x.id() == id).unwrap();
        let mut f2 = f.clone();
        f2.height = 35.0;
        let mut q = p.clone();
        q.rollback = Some(k);
        q.regenerate().unwrap();
        build(&mut q, Feature::SheetFlange(f2), Some(k), None).unwrap();
        q.rollback = None;
        q.regenerate().unwrap();
        let (lo, hi) = q.body.bounding_box().unwrap();
        assert!((hi.z - lo.z - 35.0).abs() < 0.5, "edited height: {lo} {hi}");
        assert_eq!(q.features.len(), p.features.len());
        // A second click on the same edge switches it to the bottom face's
        // edge (the flange then turns to the other side); the bottom edge
        // builds a flange too.
        toggle_edge(
            &mut f.body,
            &mut f.edges,
            body.clone(),
            edge.clone(),
            Some(bottom.clone()),
            false,
            &mut status,
        );
        assert_eq!(f.edges.len(), 1);
        assert!(f.edges[0].name.ends_with(":bottom"), "{:?}", f.edges);
        let mut down = base.clone();
        build(&mut down, Feature::SheetFlange(f.clone()), None, None).unwrap();
        let (lo, _) = down.body.bounding_box().unwrap();
        assert!(
            lo.z < -10.0,
            "from the bottom edge the flange goes down: {lo}"
        );
        // Clicking the top edge again switches back; Ctrl+click removes it.
        toggle_edge(
            &mut f.body,
            &mut f.edges,
            body.clone(),
            edge.clone(),
            Some(bottom.clone()),
            false,
            &mut status,
        );
        assert!(f.edges[0].name.ends_with(":top"));
        toggle_edge(
            &mut f.body,
            &mut f.edges,
            body.clone(),
            edge.clone(),
            Some(bottom),
            true,
            &mut status,
        );
        assert!(f.edges.is_empty());
        // Hem, Corner Seam (on a tray), Unfold / Refold.
        let hem = SheetOp::Hem {
            body: body.clone(),
            edges: vec![edge.clone()],
            length: 8.0,
            gap: None,
            flip: false,
            hem_type: Some(HemType::Single),
            radius: None,
            angle: None,
        };
        let mut p = base.clone();
        let before = names(&p);
        let id = build(
            &mut p,
            Feature::SheetOp(SheetOpFeature::new(hem)),
            None,
            None,
        )
        .unwrap();
        assert!(!new_faces(&p, &before, &id).tris.is_empty());
        let mut p = base.clone();
        let id = build(
            &mut p,
            Feature::SheetOp(SheetOpFeature::new(SheetOp::unfold(body.clone()))),
            None,
            None,
        )
        .unwrap();
        assert!(p.sheet_is_flat(&body), "{id}");
        build(
            &mut p,
            Feature::SheetOp(SheetOpFeature::new(SheetOp::refold(body.clone()))),
            None,
            None,
        )
        .unwrap();
        assert!(!p.sheet_is_flat(&body));
    }

    /// Convert: the base face is a single pick that moves on to Bends, which
    /// may stay empty (an imported sheet: its round bends are found).
    #[test]
    fn convert_flow_moves_on_after_the_face() {
        let c = SheetConvertFeature {
            id: String::new(),
            name: String::new(),
            body: "Box1".into(),
            face: crate::part::shell::FaceRef {
                face: String::new(),
                hint: [0.0; 3],
            },
            bends: Vec::new(),
            recognize: false,
        };
        let mut d = SmDraft::new(Feature::SheetConvert(c), "face");
        assert_eq!(d.flow().active_key(), Some("face"));
        if let Feature::SheetConvert(c) = &mut d.feature {
            c.face.face = "Box1:Top".into();
        }
        let mut flow = d.flow();
        assert!(flow.picked());
        assert_eq!(flow.active_key(), Some("bends"));
        assert!(
            flow.ready(),
            "no bends picked: an imported sheet's round bends are found"
        );
        sm_clear(&mut d, "face");
        assert!(matches!(&d.feature, Feature::SheetConvert(c) if c.face.face.is_empty()));
    }

    /// Choosing Height Extents To, Width Extents Between or Width from an
    /// offset adds a selector that becomes the active one (owner, 2026-11-23);
    /// its `x` clears what it holds.
    #[test]
    fn a_new_reference_selector_becomes_active() {
        use crate::part::sheet_metal::FlangeRef;
        let edge = SheetEdge {
            name: "base:0:top".into(),
            hint: [0.0; 3],
        };
        let f = SheetFlangeFeature::new("Face1", vec![edge], 20.0);
        let mut d = SmDraft::new(Feature::SheetFlange(f), "edges");
        let before = d.flow();
        d.height_to = true;
        assert_eq!(newly_shown(&before, &d.flow()), Some("height_to"));
        let before = d.flow();
        if let Feature::SheetFlange(f) = &mut d.feature {
            f.extents = FlangeWidth::Between;
        }
        assert_eq!(newly_shown(&before, &d.flow()), Some("between_from"));
        let before = d.flow();
        if let Feature::SheetFlange(f) = &mut d.feature {
            f.extents = FlangeWidth::Width;
            f.centered = false;
        }
        assert_eq!(newly_shown(&before, &d.flow()), Some("offset_from"));
        // Nothing new: the active selector stays.
        assert_eq!(newly_shown(&d.flow(), &d.flow()), None);
        let r = FlangeRef::Plane(crate::part::PlaneRef::Origin(crate::part::OriginPlane::YZ));
        if let Feature::SheetFlange(f) = &mut d.feature {
            f.from = Some(r.clone());
            f.height_to = Some(r);
        }
        sm_clear(&mut d, "offset_from");
        sm_clear(&mut d, "height_to");
        assert!(
            matches!(&d.feature, Feature::SheetFlange(f) if f.from.is_none() && f.height_to.is_none())
        );
    }

    /// A command whose inputs are all optional (Unfold: Stationary Reference,
    /// Bends) is ready at once; Apply clears the inputs of the next one.
    #[test]
    fn unfold_is_ready_and_apply_clears_inputs() {
        let d = SmDraft::new(
            Feature::SheetOp(SheetOpFeature::new(SheetOp::unfold("Face1"))),
            "stationary",
        );
        let flow = d.flow();
        assert!(flow.ready() && flow.selectors.iter().all(|s| !s.required));
        let mut f = Feature::SheetOp(SheetOpFeature::new(SheetOp::Cut {
            sketch: "Sketch2".into(),
            extent: Default::default(),
            depth: 0.0,
            across: false,
            direction: None,
            to: None,
            profiles: vec![ProfileRef {
                sources: Vec::new(),
                seed: Point2::new(0.0, 0.0),
            }],
        }));
        sm_clear_inputs(&mut f);
        assert!(
            matches!(&f, Feature::SheetOp(o) if matches!(&o.op, SheetOp::Cut { profiles, .. } if profiles.is_empty()))
        );
    }
}

#[cfg(test)]
mod journal_tests {
    use super::*;

    /// The owner's session of 2026-10-26 (`tests/data/sheet_cut_crash_journal.jsonl`): a sketch
    /// on a flange's face with three regions; Cut was started there before the app aborted
    /// (no crash report: an abort, see `diagnostics::activity`). Every region's Cut, as the
    /// panel's preview builds it, either cuts or says why; none takes the process down.
    #[test]
    fn cut_on_a_flange_face_from_the_owners_session() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/data/sheet_cut_crash_journal.jsonl");
        let mut p = crate::diagnostics::replay::part_at(&path, 7).unwrap();
        p.regenerate().unwrap();
        let i = p.sketches.iter().position(|s| s.id == "Sketch2").unwrap();
        let regions = p.sketches[i].sketch.regions();
        assert_eq!(regions.len(), 3);
        let before = face_sigs(&p);
        let mut cut = 0;
        for r in &regions {
            let mut trial = p.clone();
            let f = Feature::SheetOp(SheetOpFeature::new(SheetOp::Cut {
                sketch: "Sketch2".into(),
                profiles: vec![ProfileRef::of(r, r.interior_point())],
                extent: Default::default(),
                depth: 0.0,
                across: false,
                direction: None,
                to: None,
            }));
            if let Ok(id) = build(&mut trial, f, None, Some(i)) {
                assert!(!new_faces(&trial, &before, &id).tris.is_empty());
                cut += 1;
            }
        }
        assert_eq!(cut, 2, "two regions lie on the flange, one beside it");
    }
}
