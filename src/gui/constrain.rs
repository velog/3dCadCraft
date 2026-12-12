//! Assemble › Constrain (`docs/spec/3.1-assemblies.md` §3.2), step A2: the
//! Place Constraint panel (type Mate / Angle / Insert, Mate's Mate / Flush
//! solution, Insert's Opposed / Aligned, two selections, the offset or
//! angle as an expression field, Predict Offset and Orientation, Show
//! Preview, Apply / OK / Cancel), picking faces and edges of components,
//! solving after every change (a constraint that conflicts is refused and
//! changes nothing, rule 5), the Relationships folder of the browser and a
//! constraint's Properties.

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};

use super::CadCraftApp;
use super::valuefield::ExprValue;
use crate::assembly::motion::LinkKind;
use crate::assembly::relation::{self, Constraint, ConstraintKind, Geom, GeomRef};
use crate::assembly::{self as asm, Solved};
use crate::document::{AssemblyDocument, DocRef, DocumentData};
use crate::kernel::{Point3, Real, Transform3};
use crate::part::EdgeRef;

mod tabs;
use tabs::cons_tabs;

/// The straight and circular edges of a part (part coordinates), for
/// picking them in an assembly.
pub(super) type EdgeList = Vec<(EdgeRef, Vec<Point3>)>;

/// The tabs of Place Constraint (Inventor's Assembly, Motion, Transitional, Constraint Set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum ConsTab {
    /// Mate, Angle, Tangent, Insert, Symmetry.
    #[default]
    Assembly,
    /// Rotation, Rotation–Translation (a motion link from picks).
    Motion,
    /// A follower keeps touching a cam.
    Transitional,
    /// Two UCS made one.
    Set,
}

impl ConsTab {
    const ALL: [ConsTab; 4] = [
        ConsTab::Assembly,
        ConsTab::Motion,
        ConsTab::Transitional,
        ConsTab::Set,
    ];

    fn label(self) -> &'static str {
        match self {
            ConsTab::Assembly => "Assembly",
            ConsTab::Motion => "Motion",
            ConsTab::Transitional => "Transitional",
            ConsTab::Set => "Constraint Set",
        }
    }
}

/// The open Constrain command.
#[derive(Clone, Debug)]
pub(super) struct ConstrainDraft {
    /// Mate (or its Flush solution), Angle, Insert.
    kind: ConstraintKind,
    a: Option<GeomRef>,
    b: Option<GeomRef>,
    /// Which selection the next click fills (0 or 1).
    active: usize,
    value: Real,
    expr: Option<String>,
    /// The user typed a value (Predict leaves it alone).
    typed: bool,
    aligned: bool,
    predict: bool,
    preview: bool,
    /// Edit of an existing constraint.
    edit: Option<u32>,
    /// Joints: the value is held.
    locked: bool,
    /// Limits of the motion (joints and constraints).
    min: Option<Real>,
    max: Option<Real>,
    /// Constraints with limits: Use Offset As Resting Position.
    resting: bool,
    /// Symmetry: the plane (third selection).
    plane: Option<GeomRef>,
    /// Assemble: the first selection's component moves to the second selection,
    /// and the kind follows from what was picked.
    assemble: bool,
    /// The dialog's tab.
    tab: ConsTab,
    /// Motion: Rotation or Rotation–Translation.
    motion: LinkKind,
    /// Motion: the Ratio (Rotation) or the Distance per turn, mm (Rotation–Translation).
    ratio: Real,
    /// The user typed the ratio (the picks no longer set it).
    ratio_typed: bool,
    /// Motion: Reverse.
    reverse: bool,
    /// Edit of a motion link (Motion / Transitional tab).
    link_edit: Option<u32>,
    /// Joint type Automatic: the type follows the picks (`joint::automatic`).
    auto: bool,
}

impl ConstrainDraft {
    fn new() -> Self {
        Self {
            kind: ConstraintKind::Mate,
            a: None,
            b: None,
            active: 0,
            value: 0.0,
            expr: None,
            typed: false,
            aligned: false,
            predict: true,
            preview: true,
            edit: None,
            locked: false,
            min: None,
            max: None,
            resting: false,
            plane: None,
            assemble: false,
            tab: ConsTab::Assembly,
            motion: LinkKind::Rotation,
            ratio: 1.0,
            ratio_typed: false,
            reverse: false,
            link_edit: None,
            auto: false,
        }
    }

    fn assemble() -> Self {
        Self {
            assemble: true,
            ..Self::new()
        }
    }

    /// What selection `slot` (0, 1, the Symmetry plane 2) takes: a plane input (rule 24)
    /// takes work / origin planes (`PickKind::Plane`) — Mate, Flush, Angle, Tangent,
    /// Symmetry, the joints' origins and Assemble's target; Insert takes circular edges, the
    /// Motion and Transitional tabs round faces, edges and faces of components, Assemble's
    /// first selection the component that moves. Constraint Set picks UCS (work planes of
    /// components in the browser), so its kinds keep `Plane` though it offers no plane.
    fn slot_kinds(&self, slot: usize) -> &'static [crate::command::flow::PickKind] {
        use crate::command::flow::PickKind as K;
        const ALL: &[K] = &[K::Face, K::Edge, K::Point, K::Axis, K::Plane];
        const GEOM: &[K] = &[K::Face, K::Edge, K::Point, K::Axis];
        const ROUND: &[K] = &[K::Face, K::Edge, K::Axis];
        const FACE: &[K] = &[K::Face];
        const PLANE: &[K] = &[K::Face, K::Plane];
        if self.assemble {
            return if slot == 0 { GEOM } else { ALL };
        }
        if self.kind.is_joint() {
            return ALL;
        }
        match self.tab {
            ConsTab::Motion => ROUND,
            ConsTab::Transitional => FACE,
            ConsTab::Set => ALL,
            ConsTab::Assembly if slot == 2 => PLANE,
            ConsTab::Assembly if self.kind == ConstraintKind::Insert => GEOM,
            ConsTab::Assembly => ALL,
        }
    }

    /// Whether selection `slot` offers XY / XZ / YZ (and the assembly's UCS planes) at once
    /// (rule 24): every plane input but Constraint Set's UCS.
    fn offers_planes(&self, slot: usize) -> bool {
        (self.tab != ConsTab::Set || self.assemble || self.kind.is_joint())
            && self
                .slot_kinds(slot)
                .contains(&crate::command::flow::PickKind::Plane)
    }

    /// A plane from selection `slot`'s quick choice (rule 24): an origin plane is the
    /// assembly's own (`GeomRef::Origin` of occurrence `ASSEMBLY`), a UCS plane a work plane
    /// of the assembly's tools part (occurrence `tools`). It fills the slot and the next
    /// selection becomes active. Refused (false) when the other selection is the assembly's
    /// origin too (nothing would move).
    fn quick_plane(
        &mut self,
        slot: usize,
        plane: &crate::part::PlaneRef,
        tools: Option<u32>,
    ) -> Result<(), String> {
        use crate::assembly::relation::{ASSEMBLY, OriginItem};
        use crate::part::{OriginPlane, PlaneRef};
        let g = match plane {
            PlaneRef::Origin(p) => GeomRef::Origin {
                occurrence: ASSEMBLY,
                sub: Vec::new(),
                item: match p {
                    OriginPlane::XY => OriginItem::XyPlane,
                    OriginPlane::XZ => OriginItem::XzPlane,
                    OriginPlane::YZ => OriginItem::YzPlane,
                },
            },
            PlaneRef::Work(id) => GeomRef::Work {
                occurrence: tools.ok_or("the assembly has no UCS")?,
                sub: Vec::new(),
                id: id.clone(),
            },
            _ => return Err("not a standard plane".into()),
        };
        if !self.offers_planes(slot) {
            return Err("this selection takes no plane".into());
        }
        let other = match slot {
            0 => self.b.as_ref(),
            1 => self.a.as_ref(),
            _ => None,
        };
        if other.is_some_and(|o| o.occurrence() == g.occurrence()) {
            return Err("pick the other selection on a component".into());
        }
        match slot {
            0 => self.a = Some(g),
            1 => self.b = Some(g),
            _ => self.plane = Some(g),
        }
        let last = if self.kind == ConstraintKind::Symmetry && !self.assemble {
            2
        } else {
            1
        };
        self.active = (slot + 1).min(last);
        Ok(())
    }

    fn joint() -> Self {
        Self {
            kind: ConstraintKind::Rotational,
            // Inventor's default joint type.
            auto: true,
            ..Self::new()
        }
    }

    fn constraint(&self) -> Option<Constraint> {
        // The other tabs make links and sets, never a relationship of the picks.
        if self.tab != ConsTab::Assembly {
            return None;
        }
        if self.kind == ConstraintKind::Symmetry && self.plane.is_none() {
            return None;
        }
        Some(Constraint {
            id: 0,
            name: String::new(),
            kind: self.kind,
            a: self.a.clone()?,
            b: self.b.clone()?,
            value: self.value,
            expr: self.expr.clone(),
            aligned: self.aligned,
            suppressed: false,
            locked: self.locked,
            min: self.min,
            max: self.max,
            resting: self.resting,
            plane: self.plane.clone(),
        })
    }

    /// Whether `g` is one of its selections.
    pub(super) fn has(&self, g: &GeomRef) -> bool {
        self.a.as_ref() == Some(g) || self.b.as_ref() == Some(g) || self.plane.as_ref() == Some(g)
    }

    fn command(&self) -> &'static str {
        if self.assemble {
            return "Assemble";
        }
        match self.tab {
            ConsTab::Motion => return "Motion",
            ConsTab::Transitional => return "Transitional",
            ConsTab::Set => return "Constraint Set",
            ConsTab::Assembly => {}
        }
        match self.kind {
            ConstraintKind::Mate | ConstraintKind::Flush => "Mate",
            ConstraintKind::Angle => "Angle",
            ConstraintKind::Insert => "Insert",
            ConstraintKind::Tangent => "Tangent",
            ConstraintKind::Symmetry => "Symmetry",
            _ => "Joint",
        }
    }
}

/// The constraint state shown with the assembly: the last solve.
#[derive(Default)]
pub(super) struct ConstrainUi {
    pub draft: Option<ConstrainDraft>,
    /// The constraint selected in the browser.
    pub selected: Option<u32>,
    /// Further constraints selected with Ctrl / Shift (Suppress and Delete take them all).
    pub more: Vec<u32>,
    /// The last solve (sick constraints, degrees of freedom).
    pub last: Solved,
    /// Placements shown instead of the real ones (the draft's preview).
    pub preview: Option<HashMap<u32, Transform3>>,
    preview_key: String,
    /// Edges per component (by body signature).
    edges: std::cell::RefCell<HashMap<DocRef, (String, Arc<EdgeList>)>>,
    /// The geometry under the cursor while picking.
    hover: Option<GeomRef>,
    /// Origin / work geometry under the cursor in the browser.
    pub browser_hover: Option<GeomRef>,
    /// Joint: the face held by Shift (its part, face) — only its snaps are
    /// offered while Shift is down.
    locked: Option<(PickPart, crate::kernel::FaceId)>,
    /// Joint: the snap points of the face under the cursor (screen).
    snap_dots: Vec<Pos2>,
    /// Relationship glyphs and free motions in the view.
    pub glyphs: super::asm_relations::RelGlyphs,
    /// The relationship in focus: its highlight, the browser's reveal and filter.
    pub focus: super::rel_focus::RelFocus,
    /// Select Other while Constrain is open: what lies behind the nearest
    /// item under the resting cursor.
    other: Option<AsmOther>,
    /// Where and since when the cursor rests.
    rest: Option<(Pos2, f64)>,
    /// A pick was made where the cursor rests (Select Other waits until it moves).
    rest_clicked: bool,
    /// The faces the scene's overlay lights for the open Constrain (picks and
    /// hover, with their colours), to see when it must be built again.
    scene_faces: Vec<(GeomRef, [u8; 3], bool)>,
}

/// Select Other of an assembly pick: where the cursor rested, the candidates
/// (the default pick, then the faces along the ray nearest first, then the
/// edges near the cursor, hidden ones too), the current one.
#[derive(Clone, Debug)]
struct AsmOther {
    at: Pos2,
    items: Vec<GeomRef>,
    index: usize,
}

/// `a` as Assemble solves it: the target stays and the moving component is free to go,
/// grounded or not (Inventor: the first selection always moves to the second).
fn hold_target(a: &mut AssemblyDocument, c: &Constraint) {
    if let Some(o) = a.find_mut(c.b.occurrence()) {
        o.grounded = true;
    }
    if let Some(o) = a.find_mut(c.a.occurrence()) {
        o.grounded = false;
    }
}

const PICK_PX: f32 = 7.0;
/// A vertex wins over its edges this near (pixels).
const VERTEX_PX: f32 = 6.0;

/// A part the eye can pick faces and edges on: a top-level occurrence and
/// the path to a part inside it (spec 3.1a; empty for a part placed
/// directly), with the part's placement in the assembly.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct PickPart {
    pub top: u32,
    pub sub: Vec<u32>,
    pub component: DocRef,
    pub place: Transform3,
}

/// The nearest face under the cursor, for the edge tests (`command::depth`).
#[derive(Clone, Debug)]
struct Front {
    top: u32,
    sub: Vec<u32>,
    name: Option<String>,
    t: Real,
}

/// Whether two picks name the same item (a face by its name, whatever point it was hit at).
fn same_item(a: &GeomRef, b: &GeomRef) -> bool {
    match (a, b) {
        (
            GeomRef::Face {
                occurrence: o1,
                sub: s1,
                name: n1,
                ..
            },
            GeomRef::Face {
                occurrence: o2,
                sub: s2,
                name: n2,
                ..
            },
        ) => o1 == o2 && s1 == s2 && n1 == n2,
        _ => a == b,
    }
}

/// The colours of Constrain's first and second selections.
pub(super) const CONS_FIRST: Color32 = Color32::from_rgb(80, 160, 255);
pub(super) const CONS_SECOND: Color32 = Color32::from_rgb(200, 110, 255);

/// Pixels of depth an edge may lie behind another component's face and still show.
const FRONT_SLACK_PX: Real = 2.0;

/// Whether an edge (or its vertex) of `part` with faces `faces`, at distance `t` along the
/// eye ray, shows past the face under the cursor.
fn front_shows(
    front: &Option<Front>,
    part: &PickPart,
    faces: &[String; 2],
    t: Real,
    world_per_px: Real,
    size: Real,
) -> bool {
    use crate::command::depth;
    let hit = front.as_ref().map(|f| depth::FrontHit {
        t: f.t,
        bounds: f.top == part.top
            && f.sub == part.sub
            && f.name.as_ref().is_some_and(|n| faces.contains(n)),
    });
    depth::shows_past(t, hit, depth::slack(world_per_px, FRONT_SLACK_PX, size))
}

impl CadCraftApp {
    /// A reference's geometry in its occurrence's coordinates (parts of
    /// this file or linked part files, parts inside subassemblies).
    pub(super) fn asm_local_geom(&self, r: &GeomRef) -> Result<Geom, String> {
        let a = self.assembly().ok_or("no assembly")?;
        self.asm_local_in(a, r)
    }

    /// Solves `a` as the active assembly would be (its references resolved
    /// in this document's components).
    pub(super) fn solve_copy(&self, a: &AssemblyDocument, drag: Option<&asm::Drag>) -> Solved {
        let local = |r: &GeomRef| self.asm_local_in(a, r);
        // Flexible subassemblies' free components move here too (3.1a S5).
        let linked = self.linked();
        let sub_of = |o: &crate::document::Occurrence| {
            crate::assembly::tree::assembly_of(&self.project, &linked, o.component)
                .map(|s| crate::assembly::tree::rebased(s, o.component.library))
        };
        crate::assembly::flexible::solve(a, &local, drag, &sub_of)
    }

    /// Solves the active assembly and moves its components (no Undo step:
    /// call it after the change's checkpoint). `heavy` is being dragged.
    /// Outside a drag, what other parts build on the moved components
    /// follows them (cross-part references, [`Self::context_follow`]).
    pub(super) fn asm_solve(&mut self, drag: Option<&asm::Drag>) {
        self.asm_solve_once(drag);
        self.motion_links_follow(drag.map(|d| d.occurrence));
        if drag.is_none() {
            self.adapt_follow();
            self.context_follow();
            self.follow_frames();
            self.belt_drives_follow();
        }
    }

    /// When the rigid solve does not hold, an adaptive part takes the size
    /// the relationships need (spec 3.10 §3.4); no Undo step (after the
    /// change's checkpoint). A size that cannot be found leaves everything
    /// as the rigid solve did and says why.
    pub(super) fn adapt_follow(&mut self) {
        if self.cons.last.converged {
            return;
        }
        let Some(mut a) = self.assembly().cloned() else {
            return;
        };
        if !a.occurrences.iter().any(|o| o.adaptive) && self.nested_adaptive(&a).is_empty() {
            return;
        }
        match self.adapt_copy(&a) {
            Ok(Some(r)) => {
                self.adapt_write(&mut a, r);
                if let Err(e) = self.place_patterns(&mut a) {
                    log::warn!("{e}");
                }
                if let Some(cur) = self.assembly_mut() {
                    *cur = a;
                }
            }
            Ok(None) => {}
            Err(e) => self.file_status = Some(Err(format!("Adaptive: {e}"))),
        }
    }

    /// During a drag of a component joined to an adaptive part: when the
    /// rigid solve left the grabbed point short of the cursor, the part
    /// stretches with the drag (spec 3.10 §3.4, `adapt::adapt_dragged`);
    /// no Undo step (the drag's own). A drag no size can follow stays as
    /// the rigid solve left it.
    pub(super) fn adapt_drag(&mut self, drag: &asm::Drag) {
        // Inside a flexible subassembly the parts keep their sizes.
        if drag.inside.is_some() {
            return;
        }
        let Some(mut a) = self.assembly().cloned() else {
            return;
        };
        let reached = a
            .find(drag.occurrence)
            .is_some_and(|o| (o.transform * drag.local - drag.target).norm() < 1e-3);
        let nested = self.nested_adaptive(&a);
        if reached || (!a.occurrences.iter().any(|o| o.adaptive) && nested.is_empty()) {
            return;
        }
        let mut found = None;
        for o in a.occurrences.iter().filter(|o| o.adaptive && !o.suppressed) {
            if o.id == drag.occurrence
                || o.component
                    .library
                    .is_some_and(|l| self.project.library(l).is_none())
            {
                continue;
            }
            let Some(base) = self.with_part(o.component, Clone::clone) else {
                continue;
            };
            let local = |r: &GeomRef| self.asm_local_in(&a, r);
            if let Ok(Some(r)) =
                crate::assembly::adapt::adapt_dragged(&a, o.id, &base, &local, drag)
            {
                found = Some((o.component, r));
                break;
            }
        }
        if found.is_none() {
            for (target, doc, _) in nested {
                if target.top == drag.occurrence {
                    continue;
                }
                let Some(DocumentData::Part(base)) = self.project.document(doc).map(|d| &d.data)
                else {
                    continue;
                };
                let local = |r: &GeomRef| self.asm_local_in(&a, r);
                if let Ok(Some(r)) =
                    crate::assembly::adapt::adapt_nested(&a, &target, base, &local, Some(drag))
                {
                    found = Some((DocRef::local(doc), r));
                    break;
                }
            }
        }
        if let Some(r) = found {
            self.adapt_write(&mut a, r);
            if let Err(e) = self.place_patterns(&mut a) {
                log::warn!("{e}");
            }
            if let Some(cur) = self.assembly_mut() {
                *cur = a;
            }
        }
    }

    /// One solve of the active assembly's constraints and patterns.
    pub(super) fn asm_solve_once(&mut self, drag: Option<&asm::Drag>) {
        let Some(a) = self.assembly() else {
            return;
        };
        // Flexible subassemblies bring their own relationships.
        let none = a.constraints.is_empty() && !crate::assembly::flexible::has_flexible(a);
        if none && a.patterns.is_empty() {
            self.cons.last = Solved::default();
            return;
        }
        let s = if none {
            Solved::default()
        } else {
            self.solve_copy(a, drag)
        };
        let mut a = a.clone();
        crate::assembly::flexible::apply(&s, &mut a);
        // Pattern copies follow their sources (a reference that no longer
        // resolves leaves them where they are).
        if let Err(e) = self.place_patterns(&mut a) {
            log::warn!("{e}");
        }
        if let Some(cur) = self.assembly_mut() {
            *cur = a;
        }
        self.cons.last = s;
        self.scene_dirty = true;
    }

    /// The constraints' state (sick ones, degrees of freedom) of the
    /// assembly as opened, without moving anything (the file stays
    /// unchanged).
    pub(super) fn asm_refresh_status(&mut self) {
        self.cons.last = match self.assembly() {
            Some(a) if !a.constraints.is_empty() || crate::assembly::flexible::has_flexible(a) => {
                self.solve_copy(a, None)
            }
            _ => Solved::default(),
        };
    }

    /// Changes the constraints through `f` on a copy; only when the result
    /// solves does it become the assembly (with an Undo step `label`).
    pub(super) fn asm_try(
        &mut self,
        label: &str,
        f: impl FnOnce(&mut AssemblyDocument),
    ) -> Result<(), String> {
        let mut a = self.assembly().ok_or("no assembly")?.clone();
        f(&mut a);
        let s = self.solve_copy(&a, None);
        // An adaptive part may take the size the new relationship needs.
        let mut adapted = None;
        if !s.converged
            && (a.occurrences.iter().any(|o| o.adaptive) || !self.nested_adaptive(&a).is_empty())
            && let Ok(Some(r)) = self.adapt_copy(&a)
        {
            adapted = Some(r);
        }
        if !s.converged && adapted.is_none() && !a.constraints.iter().all(|c| c.suppressed) {
            return Err(
                "it conflicts with the existing relationships (nothing was changed)".into(),
            );
        }
        if let Some(r) = adapted {
            self.checkpoint(label);
            self.adapt_write(&mut a, r);
            if let Err(e) = self.place_patterns(&mut a) {
                log::warn!("{e}");
            }
            if let Some(cur) = self.assembly_mut() {
                *cur = a;
            }
            self.context_follow();
            return Ok(());
        }
        crate::assembly::flexible::apply(&s, &mut a);
        if let Err(e) = self.place_patterns(&mut a) {
            log::warn!("{e}");
        }
        self.checkpoint(label);
        if let Some(cur) = self.assembly_mut() {
            *cur = a;
        }
        self.cons.last = s;
        self.scene_dirty = true;
        self.context_follow();
        Ok(())
    }

    // ---- the command -----------------------------------------------------------

    /// Assemble › Constrain.
    pub(super) fn start_constrain(&mut self) {
        self.asm.tool = None;
        self.cons.draft = Some(ConstrainDraft::new());
        self.cons.preview = None;
        self.constrain_takes_selection();
    }

    /// The faces and edges selected before the command are its first inputs, in the order they
    /// were picked (rule 17); what remains selected is left alone.
    fn constrain_takes_selection(&mut self) {
        let picks: Vec<GeomRef> = self
            .asm
            .sub
            .iter()
            .filter_map(|s| match s {
                super::asm_select::AsmSub::Geom(g) => Some(g.clone()),
                _ => None,
            })
            .take(2)
            .collect();
        if picks.is_empty() {
            return;
        }
        for g in picks {
            self.constrain_pick(g);
        }
        self.asm.sub.clear();
        self.scene_dirty = true;
    }

    /// Assemble › Assemble.
    pub(super) fn start_assemble(&mut self) {
        self.asm.tool = None;
        self.cons.draft = Some(ConstrainDraft::assemble());
        self.cons.preview = None;
        self.constrain_takes_selection();
    }

    /// Assemble's relationship: placed first with the target held, so that it is the
    /// first selection's component that moves; then an ordinary relationship, which
    /// finds nothing left to do. When the target cannot be held the solve decides.
    fn assemble_commit(&mut self, c: Constraint) -> Result<(), String> {
        let mut held = self.assembly().ok_or("no assembly")?.clone();
        hold_target(&mut held, &c);
        held.add_constraint(c.clone());
        let s = self.solve_copy(&held, None);
        let moved = if s.converged {
            s.transforms
        } else {
            Vec::new()
        };
        self.asm_try("Assemble", |a| {
            for (id, t) in moved {
                if let Some(o) = a.find_mut(id) {
                    o.transform = t;
                }
            }
            a.add_constraint(c);
        })
    }

    /// Assemble › Joint.
    pub(super) fn start_joint(&mut self) {
        self.asm.tool = None;
        self.cons.draft = Some(ConstrainDraft::joint());
        self.cons.preview = None;
        self.constrain_takes_selection();
    }

    /// Edit of constraint `id` in the panel.
    pub(super) fn edit_constraint(&mut self, id: u32) {
        let Some(c) = self.assembly().and_then(|a| a.constraint(id)).cloned() else {
            return;
        };
        let mut d = ConstrainDraft::new();
        d.kind = c.kind;
        d.a = Some(c.a);
        d.b = Some(c.b);
        d.value = c.value;
        d.expr = c.expr;
        d.typed = true;
        d.aligned = c.aligned;
        d.locked = c.locked;
        d.min = c.min;
        d.max = c.max;
        d.resting = c.resting;
        d.plane = c.plane;
        d.edit = Some(id);
        self.asm.tool = None;
        self.cons.draft = Some(d);
    }

    pub(super) fn cancel_constrain(&mut self) {
        self.cons.draft = None;
        self.cons.preview = None;
        self.cons.hover = None;
        self.scene_dirty = true;
    }

    /// Apply (keep the panel open for the next one) or OK.
    fn commit_constrain(&mut self, close: bool) {
        let Some(d) = self.cons.draft.clone() else {
            return;
        };
        if d.tab != ConsTab::Assembly && !d.assemble && !d.kind.is_joint() {
            self.commit_link(&d, close);
            return;
        }
        let Some(c) = d.constraint() else {
            self.file_status = Some(Err(format!("{}: pick both selections first", d.command())));
            return;
        };
        let r = match d.edit {
            Some(id) => self.asm_try("Edit Constraint", |a| {
                if let Some(x) = a.constraint_mut(id) {
                    let (keep_id, keep_name) = (x.id, x.name.clone());
                    *x = Constraint {
                        id: keep_id,
                        name: keep_name,
                        ..c
                    };
                }
            }),
            None if d.assemble => self.assemble_commit(c),
            None => self.asm_try("Constrain", |a| {
                a.add_constraint(c);
            }),
        };
        match r {
            Ok(()) => {
                self.cons.preview = None;
                if close || d.edit.is_some() {
                    self.cons.draft = None;
                } else if let Some(x) = self.cons.draft.as_mut() {
                    // Apply: the next constraint of the same type.
                    *x = if x.assemble {
                        ConstrainDraft::assemble()
                    } else {
                        ConstrainDraft {
                            kind: x.kind,
                            ..ConstrainDraft::new()
                        }
                    };
                    self.history.break_coalescing();
                }
            }
            Err(e) => self.file_status = Some(Err(format!("{}: {e}", d.command()))),
        }
    }

    /// [`Self::commit_constrain`] for the view's menu.
    pub(super) fn commit_constrain_pub(&mut self, close: bool) {
        self.commit_constrain(close);
    }

    /// The edges of a component (cached).
    pub(super) fn asm_edges_pub(&self, r: DocRef) -> Option<Arc<EdgeList>> {
        self.asm_edges(r)
    }

    fn asm_edges(&self, r: DocRef) -> Option<Arc<EdgeList>> {
        let sig = self.with_part(r, |p| p.body_signature())?;
        if let Some((k, v)) = self.cons.edges.borrow().get(&r)
            && *k == sig
        {
            return Some(v.clone());
        }
        // One pass over the faces for every edge's faces, and only the
        // visible edges: a faceted body (a member the kernel could not cut)
        // has ~30 000 edges, and `edge_ref` per edge walked every face
        // (4.4 s on the owner's frame, each time a part changed).
        let list = self.with_part(r, |p| {
            let body = &p.body;
            let opts = crate::kernel::TessellationOptions::default();
            let mut faces_of: std::collections::HashMap<crate::kernel::EdgeId, Vec<&str>> =
                std::collections::HashMap::new();
            for (_, f) in body.faces() {
                let Some(name) = f.name.as_deref() else {
                    continue;
                };
                for lp in std::iter::once(&f.outer).chain(&f.inner) {
                    for ce in &lp.coedges {
                        faces_of.entry(ce.edge).or_default().push(name);
                    }
                }
            }
            body.visible_edges()
                .into_iter()
                .filter(|&e| {
                    body.edge(e).is_some_and(|x| {
                        matches!(
                            body.curve(x.curve),
                            Some(crate::kernel::Curve::Line(_) | crate::kernel::Curve::Circle(_))
                        )
                    })
                })
                .filter_map(|e| {
                    let names = faces_of.get(&e)?;
                    let [n0, n1] = names[..] else {
                        return None;
                    };
                    if n0 == n1 {
                        return None;
                    }
                    let pts = body.sample_edge(e, &opts).ok()?;
                    // The point half way along the edge (a straight one: its
                    // middle; a half circle's chord middle is its centre).
                    let total: f64 = pts.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
                    let mut left = total / 2.0;
                    let mut m = *pts.first()?;
                    for w in pts.windows(2) {
                        let l = (w[1] - w[0]).norm();
                        if l >= left && l > 0.0 {
                            m = w[0] + (w[1] - w[0]) * (left / l);
                            break;
                        }
                        left -= l;
                        m = w[1];
                    }
                    let r = crate::part::EdgeRef {
                        faces: [n0.to_owned(), n1.to_owned()],
                        hint: [m.x, m.y, m.z],
                    };
                    Some((r, pts))
                })
                .collect::<EdgeList>()
        })?;
        let list = Arc::new(list);
        self.cons.edges.borrow_mut().insert(r, (sig, list.clone()));
        Some(list)
    }

    /// [`Self::geom_under`] for Measure.
    pub(super) fn geom_under_pub(&self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        self.geom_under(pos, rect)
    }

    /// The face of a component under the cursor, edges ignored: what an input that takes only
    /// faces picks (a slot's floor seen through its neck lies between two edges a few pixels apart).
    pub(super) fn face_under_pub(&self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        let parts = self.pick_parts();
        let (part, f, t) = self.part_hit_in(&parts, pos, rect)?;
        let (o, dir) = self.camera.ray(pos, rect)?;
        let dir = dir.try_normalize(1e-12)?;
        let name = self.face_name(&part, f)?;
        let local = part.place.inverse() * (o + dir * t);
        Some(GeomRef::Face {
            sub: part.sub,
            occurrence: part.top,
            name,
            hint: [local.x, local.y, local.z],
        })
    }

    /// The face or edge of a component under the cursor (an edge within a
    /// few pixels wins over the face behind it).
    fn geom_under(&self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        self.geom_under_with(pos, rect, &|_| true, true)
    }

    /// The vertex under the cursor (as a point of one of its planar faces).
    pub(super) fn asm_vertex_under_pub(&self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        self.asm_vertex_under(pos, rect)
    }

    /// [`Self::geom_under`] for an input that takes only some edges (`edge_ok`
    /// sees each edge's sampled points: a straight one has two) and maybe no
    /// faces (rule 19: what it does not take is never in the way).
    pub(super) fn geom_under_with(
        &self,
        pos: Pos2,
        rect: Rect,
        edge_ok: &dyn Fn(&[Point3]) -> bool,
        faces: bool,
    ) -> Option<GeomRef> {
        let parts = self.pick_parts();
        let face = self.part_hit_in(&parts, pos, rect);
        let (o, dir) = self.camera.ray(pos, rect)?;
        let dir = dir.try_normalize(1e-12)?;
        let front = self.front_of(&face);
        let px = self.world_per_px(pos, rect);
        let mut best: Option<(f32, GeomRef)> = None;
        for part in &parts {
            let Some(edges) = self.asm_edges(part.component) else {
                continue;
            };
            for (r, pts) in edges.iter() {
                if !edge_ok(pts) {
                    continue;
                }
                for w in pts.windows(2) {
                    let (p, q) = (part.place * w[0], part.place * w[1]);
                    let (Some(sp), Some(sq)) =
                        (self.camera.project(&p, rect), self.camera.project(&q, rect))
                    else {
                        continue;
                    };
                    let (d, _) = seg_dist(pos, sp, sq);
                    if d > PICK_PX || best.as_ref().is_some_and(|b| b.0 <= d) {
                        continue;
                    }
                    // Hidden behind a face nearer the eye? The edge's point
                    // nearest the eye ray (the screen parameter mapped onto
                    // the segment is millimetres off under perspective). The
                    // face the edge bounds never hides it (a few pixels off
                    // the edge it is hit in front of it); any other face does
                    // past a pixel or two (`command::depth`).
                    let at = super::closest_on_segment_pub(&p, &q, &o, &dir);
                    let t_edge = (at - o).dot(&dir);
                    if !front_shows(&front, part, &r.faces, t_edge, px(t_edge), (q - p).norm()) {
                        continue;
                    }
                    best = Some((
                        d,
                        GeomRef::Edge {
                            sub: part.sub.clone(),
                            occurrence: part.top,
                            edge: r.clone(),
                        },
                    ));
                }
            }
        }
        if let Some((_, g)) = best {
            return Some(g);
        }
        if !faces {
            return None;
        }
        let (part, f, t) = face?;
        let name = self.face_name(&part, f)?;
        let local = part.place.inverse() * (o + dir * t);
        Some(GeomRef::Face {
            sub: part.sub,
            occurrence: part.top,
            name,
            hint: [local.x, local.y, local.z],
        })
    }

    /// The vertex under the cursor, for a Mate: an end of a straight edge within a few
    /// pixels, on the side the eye can see. It is held as a point of one of the edge's
    /// planar faces (a corner of round faces only has none).
    fn asm_vertex_under(&self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        let parts = self.pick_parts();
        let face = self.part_hit_in(&parts, pos, rect);
        let (o, dir) = self.camera.ray(pos, rect)?;
        let dir = dir.try_normalize(1e-12)?;
        let front = self.front_of(&face);
        let px = self.world_per_px(pos, rect);
        let mut best: Option<(f32, &PickPart, EdgeRef, bool, Point3)> = None;
        let lists: Vec<_> = parts
            .iter()
            .filter_map(|p| Some((p, self.asm_edges(p.component)?)))
            .collect();
        for (part, edges) in &lists {
            for (r, pts) in edges.iter() {
                // A straight edge samples as its two ends (a circle's pieces do not count).
                let [p0, p1] = pts[..] else {
                    continue;
                };
                for (end, q) in [(false, p0), (true, p1)] {
                    let w = part.place * q;
                    let Some(s) = self.camera.project(&w, rect) else {
                        continue;
                    };
                    let d = (s - pos).length();
                    if d > VERTEX_PX || best.as_ref().is_some_and(|b| b.0 <= d) {
                        continue;
                    }
                    let t = (w - o).dot(&dir);
                    let size = (p1 - p0).norm();
                    if !front_shows(&front, part, &r.faces, t, px(t), size) {
                        continue;
                    }
                    best = Some((d, *part, r.clone(), end, q));
                }
            }
        }
        let (_, part, edge, end, q) = best?;
        edge.faces.iter().find_map(|name| {
            let g = GeomRef::FacePoint {
                sub: part.sub.clone(),
                occurrence: part.top,
                face: name.clone(),
                hint: [q.x, q.y, q.z],
                at: relation::FaceSnap::EdgeEnd {
                    edge: edge.clone(),
                    end,
                },
            };
            self.asm_local_geom(&g).is_ok().then_some(g)
        })
    }

    /// The nearest face under the cursor as the edge tests see it: its
    /// component (top occurrence, path), its name and its distance.
    fn front_of(&self, face: &Option<(PickPart, crate::kernel::FaceId, Real)>) -> Option<Front> {
        let (part, f, t) = face.as_ref()?;
        Some(Front {
            top: part.top,
            sub: part.sub.clone(),
            name: self.face_name(part, *f),
            t: *t,
        })
    }

    /// Millimetres a pixel at distance `t` along the eye ray through `pos`.
    pub(super) fn world_per_px(&self, pos: Pos2, rect: Rect) -> impl Fn(Real) -> Real {
        let a = self.camera.ray(pos, rect);
        let b = self.camera.ray(pos + egui::vec2(1.0, 0.0), rect);
        move |t: Real| match (a, b) {
            (Some((o1, d1)), Some((o2, d2))) => {
                let (Some(d1), Some(d2)) = (d1.try_normalize(1e-12), d2.try_normalize(1e-12))
                else {
                    return 0.0;
                };
                ((o2 + d2 * t) - (o1 + d1 * t)).norm()
            }
            _ => 0.0,
        }
    }

    /// Every part faces and edges can be picked on: the shown, pickable
    /// first-level parts and the parts inside subassemblies.
    pub(super) fn pick_parts(&self) -> Vec<PickPart> {
        let Some(a) = self.assembly() else {
            return Vec::new();
        };
        let linked = self.linked();
        let mut out = Vec::new();
        // Pattern at Placements: the sources do not stand in the way.
        let through = self.pattern_see_through();
        for occ in a
            .occurrences
            .iter()
            .filter(|o| o.pickable() && self.asm_isolated(o.id) && !through.contains(&o.id))
        {
            match crate::assembly::tree::assembly_of(&self.project, &linked, occ.component) {
                Some(sub) => {
                    // A flexible occurrence's components at their places in it.
                    for l in crate::assembly::tree::leaves_in(
                        &self.project,
                        &linked,
                        occ,
                        occ.component,
                        sub,
                    ) {
                        if l.occurrence.pickable() {
                            out.push(PickPart {
                                top: occ.id,
                                sub: l.path.clone(),
                                component: l.component,
                                place: occ.transform * l.world,
                            });
                        }
                    }
                }
                None => out.push(PickPart {
                    top: occ.id,
                    sub: Vec::new(),
                    component: occ.component,
                    place: occ.transform,
                }),
            }
        }
        out
    }

    /// The nearest part face under the screen point: the part, the face and
    /// the distance along the (unit) eye ray.
    pub(super) fn part_hit(
        &self,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(PickPart, crate::kernel::FaceId, Real)> {
        self.part_hit_in(&self.pick_parts(), pos, rect)
    }

    fn part_hit_in(
        &self,
        parts: &[PickPart],
        pos: Pos2,
        rect: Rect,
    ) -> Option<(PickPart, crate::kernel::FaceId, Real)> {
        let (o, d) = self.camera.ray(pos, rect)?;
        let d = d.try_normalize(1e-12)?;
        let mut best: Option<(&PickPart, crate::kernel::FaceId, Real)> = None;
        for part in parts {
            let Some(mesh) = self.asm_mesh(part.component) else {
                continue;
            };
            let inv = part.place.inverse();
            // Rigid placements: the ray parameter stays a distance.
            if let Some((f, t)) = mesh.hit(&(inv * o), &(inv * d))
                && best.as_ref().is_none_or(|b| t < b.2)
            {
                best = Some((part, f, t));
            }
        }
        best.map(|(p, f, t)| (p.clone(), f, t))
    }

    /// A click on `g` fills the active selection (both on different
    /// components), then predicts the offset and the solution.
    pub(super) fn constrain_pick(&mut self, g: GeomRef) {
        let geom = self.asm_local_geom(&g);
        let Some(d) = self.cons.draft.as_mut() else {
            return;
        };
        if d.tab != ConsTab::Assembly && !d.assemble && !d.kind.is_joint() {
            self.link_pick(g, geom);
            return;
        }
        // Assemble: the first selection says which types there are.
        if d.assemble
            && d.active == 0
            && let Ok(x) = &geom
        {
            let kind = relation::assemble_kind(x);
            if (kind == ConstraintKind::Insert) != (d.kind == ConstraintKind::Insert) {
                d.b = None;
            }
            d.kind = kind;
            d.predict = true;
            d.typed = false;
            d.aligned = false;
        }
        if let Ok(x) = &geom
            && !relation::accepts(d.kind, x)
        {
            self.file_status = Some(Err(match d.kind {
                ConstraintKind::Insert => "Insert: pick circular edges".into(),
                _ => format!("{}: that geometry does not fit", d.command()),
            }));
            return;
        }
        if d.active == 2 {
            // Symmetry's plane: any plane, of any component or the origin.
            if !matches!(geom, Ok(Geom::Plane { .. })) {
                self.file_status = Some(Err("Symmetry: the third selection is a plane".into()));
                return;
            }
            d.plane = Some(g);
            self.constrain_predict();
            return;
        }
        let other = if d.active == 0 { &d.b } else { &d.a };
        if other
            .as_ref()
            .is_some_and(|o| o.occurrence() == g.occurrence())
        {
            self.file_status = Some(Err(format!(
                "{}: pick the second selection on another component",
                d.command()
            )));
            return;
        }
        if d.active == 0 {
            d.a = Some(g);
            d.active = 1;
        } else {
            d.b = Some(g);
            if d.kind == ConstraintKind::Symmetry && d.plane.is_none() {
                d.active = 2;
            }
        }
        self.constrain_predict();
    }

    /// Predict Orientation: Mate or Flush from the normals. The offset is
    /// the distance as it is now when *Use the current distance* is on
    /// (remembered between sessions), else 0 (the parts snap together); an
    /// angle is always measured. A typed value is left alone.
    fn constrain_predict(&mut self) {
        let Some(d) = self.cons.draft.clone() else {
            return;
        };
        if d.typed {
            return;
        }
        // Assemble brings the component to the target: no distance is kept.
        let keep = self.constrain_current_offset && !d.assemble;
        let (Some(a), Some(b)) = (&d.a, &d.b) else {
            return;
        };
        let Some(asm_doc) = self.assembly() else {
            return;
        };
        let world = |r: &GeomRef| -> Option<Geom> {
            let t = asm_doc.find(r.occurrence())?.transform;
            let g = self.asm_local_geom(r).ok()?.moved(&t);
            Some(relation::for_kind(d.kind, r, g))
        };
        let (Some(ga), Some(gb)) = (world(a), world(b)) else {
            return;
        };
        let (kind, value) = relation::predict(d.kind, &ga, &gb);
        if let Some(x) = self.cons.draft.as_mut() {
            if x.predict && matches!(x.kind, ConstraintKind::Mate | ConstraintKind::Flush) {
                x.kind = kind;
            }
            x.value = if keep || x.kind == ConstraintKind::Angle {
                value
            } else {
                0.0
            };
            x.expr = None;
        }
    }

    /// The draft's preview: the assembly solved with it (recomputed when
    /// the draft changes).
    fn constrain_preview(&mut self) {
        let Some(d) = self.cons.draft.clone() else {
            return;
        };
        let key = format!("{d:?}");
        if key == self.cons.preview_key {
            return;
        }
        self.cons.preview_key = key;
        self.cons.preview = None;
        self.scene_dirty = true;
        let (true, Some(c)) = (d.preview, d.constraint()) else {
            return;
        };
        let Some(mut a) = self.assembly().cloned() else {
            return;
        };
        match d.edit {
            Some(id) => {
                if let Some(x) = a.constraint_mut(id) {
                    *x = Constraint {
                        id,
                        name: x.name.clone(),
                        ..c
                    };
                }
            }
            None => {
                if d.assemble {
                    let mut held = a.clone();
                    hold_target(&mut held, &c);
                    held.add_constraint(c.clone());
                    let s = self.solve_copy(&held, None);
                    if s.converged {
                        self.cons.preview = Some(s.transforms.into_iter().collect());
                        return;
                    }
                }
                a.add_constraint(c);
            }
        }
        let mut s = self.solve_copy(&a, None);
        // An adaptive part will take the size the relationship needs: the
        // preview places the components as that does (the part's new size
        // shows after OK), not as the rigid solve's compromise.
        if !s.converged
            && let Ok(Some((_, ad))) = self.adapt_copy(&a)
        {
            s = ad.solved;
        }
        self.cons.preview = Some(s.transforms.into_iter().collect());
    }

    /// The view while Constrain is open: hover and pick geometry, draw the
    /// selections. Returns `true` when it took the click.
    pub(super) fn constrain_view(
        &mut self,
        painter: &egui::Painter,
        rect: Rect,
        pointer: Option<Pos2>,
        clicked: bool,
    ) -> bool {
        if self.cons.draft.is_none() {
            return false;
        }
        self.constrain_preview();
        let joint = self.cons.draft.as_ref().is_some_and(|d| d.kind.is_joint());
        self.cons.snap_dots.clear();
        // A Mate also takes vertices (Inventor: points).
        let vertices = self
            .cons
            .draft
            .as_ref()
            .is_some_and(|d| matches!(d.kind, ConstraintKind::Mate | ConstraintKind::Flush));
        self.cons.hover = match pointer {
            Some(p) if joint => self.joint_snap_under(p, rect, shift_down(painter)),
            Some(p) if vertices => self
                .asm_vertex_under(p, rect)
                .or_else(|| self.asm_work_under(p, rect, false))
                .or_else(|| self.geom_under(p, rect))
                .or_else(|| self.asm_work_under(p, rect, true)),
            // The assembly's work points and axes beat faces (they lie on
            // them); its work planes are taken where no face is.
            Some(p) => self
                .asm_work_under(p, rect, false)
                .or_else(|| self.geom_under(p, rect))
                .or_else(|| self.asm_work_under(p, rect, true)),
            None => None,
        };
        // Rule 19: what the selection does not take is never lit (Insert: a
        // circular edge near the cursor, not the face under it).
        if let (Some(p), Some(h)) = (pointer, self.cons.hover.clone())
            && !joint
            && !self.cons_takes(&h)
        {
            self.cons.hover = self
                .geom_under_with(p, rect, &|pts| pts.len() > 2, false)
                .filter(|g| self.cons_takes(g));
        }
        // Select Other: a still rest (or an arrow key) offers what lies behind.
        let picked = self.cons_select_other(painter.ctx(), rect, pointer, joint);
        let clicked = clicked || picked;
        // The face held by Shift, and the snaps offered on it.
        if let Some((part, f)) = self.cons.locked.clone()
            && let Some(name) = self.face_name(&part, f)
        {
            let g = GeomRef::Face {
                sub: part.sub,
                occurrence: part.top,
                name,
                hint: [0.0; 3],
            };
            self.draw_geom(painter, rect, &g, Color32::from_rgb(255, 200, 60));
        }
        for d in &self.cons.snap_dots {
            painter.circle_filled(*d, 3.0, Color32::from_rgb(230, 230, 230));
        }
        if clicked && let Some(g) = self.cons.hover.clone() {
            self.constrain_pick(g);
            self.cons.other = None;
            self.cons.rest_clicked = true;
        }
        let (a, b) = match &self.cons.draft {
            Some(d) => (d.a.clone(), d.b.clone()),
            None => (None, None),
        };
        let joint = self.cons.draft.as_ref().is_some_and(|d| d.kind.is_joint());
        // Faces are lit in the scene's overlay, depth-tested: drawn flat over the
        // view, a face of a plate below showed through the plates above it.
        let faces = self.cons_scene_faces();
        if faces != self.cons.scene_faces {
            self.cons.scene_faces = faces;
            self.overlay_dirty = true;
            painter.ctx().request_repaint();
        }
        for (g, col) in [
            (a, CONS_FIRST),
            (b, CONS_SECOND),
            (self.cons.hover.clone(), crate::gui::theme::hover_edge()),
        ] {
            if let Some(g) = g {
                if !matches!(g, GeomRef::Face { .. }) {
                    self.draw_geom(painter, rect, &g, col);
                }
                if joint {
                    self.draw_joint_origin(painter, rect, &g);
                }
            }
        }
        clicked
    }

    /// The faces the open Constrain lights: its two selections (seen through
    /// what lies in front of them) and the hover (seen through too when Select
    /// Other stepped behind the nearest item).
    fn cons_scene_faces(&self) -> Vec<(GeomRef, [u8; 3], bool)> {
        let Some(d) = &self.cons.draft else {
            return Vec::new();
        };
        let rgb = |c: Color32| [c.r(), c.g(), c.b()];
        let behind = self.cons.other.as_ref().is_some_and(|o| o.index > 0);
        [
            // The selections show where they are hidden too.
            (d.a.clone(), rgb(CONS_FIRST), true),
            (d.b.clone(), rgb(CONS_SECOND), true),
            // The prehighlight in the face colour the part's view uses.
            (
                self.cons.hover.clone(),
                rgb(crate::gui::theme::canvas().hover_face),
                behind,
            ),
        ]
        .into_iter()
        .filter_map(|(g, c, t)| Some((g.filter(|g| matches!(g, GeomRef::Face { .. }))?, c, t)))
        .collect()
    }

    /// Adds the faces [`Self::cons_scene_faces`] lists to the view's overlay,
    /// just outside the model, so the depth test hides what lies behind
    /// another face.
    pub(super) fn add_cons_faces(&self, g: &mut super::renderer::SceneGeometry) {
        for (geom, [r, gr, b], through) in &self.cons.scene_faces {
            self.add_face_tint(g, geom, Color32::from_rgb(*r, *gr, *b), *through);
        }
    }

    /// Adds face `geom` (a [`GeomRef::Face`], else nothing) to the overlay in `col`, just
    /// outside the model; `through`: seen through what stands in front of it too.
    pub(super) fn add_face_tint(
        &self,
        g: &mut super::renderer::SceneGeometry,
        geom: &GeomRef,
        col: Color32,
        through: bool,
    ) {
        let opts = crate::kernel::TessellationOptions::default();
        let GeomRef::Face { name, .. } = geom else {
            return;
        };
        let Some((component, t)) = self.geom_part(geom) else {
            return;
        };
        let eps = self
            .asm_mesh(component)
            .and_then(|m| m.bbox)
            .map_or(1e-3, |(lo, hi)| ((hi - lo).norm() * 2e-4).max(1e-4));
        let color = super::theme::scene_rgb(col);
        self.with_part(component, |p| {
            for (f, face) in p.body.faces() {
                if face.name.as_deref() != Some(name.as_str()) {
                    continue;
                }
                let Ok(m) = p.body.face_mesh(f, &opts) else {
                    continue;
                };
                let normals: Vec<_> = m.normals.iter().map(|n| t * n).collect();
                let pos: Vec<Point3> = m
                    .positions
                    .iter()
                    .zip(&normals)
                    .map(|(q, n)| t * q + n * eps)
                    .collect();
                g.add_mesh(&pos, &normals, &m.triangles, color);
                // A selection, or a face behind the nearest one: seen through
                // what is in front of it, from either side (its back is not the
                // red of a fault).
                if through {
                    let [x, y, z] = color;
                    g.add_mesh_through(&pos, &normals, &m.triangles, [x, y, z, 0.45]);
                    let back: Vec<Point3> = m
                        .positions
                        .iter()
                        .zip(&normals)
                        .map(|(q, n)| t * q - n * eps)
                        .collect();
                    let flipped: Vec<_> = normals.iter().map(|n| -n).collect();
                    let tris: Vec<[u32; 3]> =
                        m.triangles.iter().map(|k| [k[0], k[2], k[1]]).collect();
                    g.add_mesh(&back, &flipped, &tris, color);
                }
            }
        });
    }

    /// Whether the open Constrain's active selection takes `g` (rule 19).
    fn cons_takes(&self, g: &GeomRef) -> bool {
        let Some(d) = &self.cons.draft else {
            return false;
        };
        // Assemble's first pick decides the type; joints take origins.
        if d.kind.is_joint() || (d.assemble && d.active == 0) {
            return true;
        }
        let Ok(x) = self.asm_local_geom(g) else {
            return false;
        };
        if d.active == 2 {
            return matches!(x, Geom::Plane { .. });
        }
        relation::accepts(d.kind, &x)
    }

    /// Select Other while Constrain is open (as in a part, `command::depth`):
    /// after a still rest of the cursor, or at once on an arrow key, the
    /// control steps through the default pick, the faces behind it along the
    /// ray and the edges near the cursor; the current one is the hover. Never
    /// over an open menu, never again under the cursor that just picked.
    /// Returns whether the control's name was clicked (pick the candidate).
    fn cons_select_other(
        &mut self,
        ctx: &egui::Context,
        rect: Rect,
        pointer: Option<Pos2>,
        joint: bool,
    ) -> bool {
        use crate::command::depth;
        let now = ctx.input(|i| i.time);
        let popup = egui::Popup::is_any_open(ctx) || super::window_under_pointer(ctx);
        if popup || joint || self.view_moving {
            self.cons.other = None;
            return false;
        }
        if let Some(p) = pointer {
            match self.cons.rest {
                Some((at, _)) if p.distance(at) <= depth::REST_PX => {}
                _ => {
                    self.cons.rest = Some((p, now));
                    self.cons.rest_clicked = false;
                    if self
                        .cons
                        .other
                        .as_ref()
                        .is_some_and(|o| o.at.distance(p) > 60.0)
                    {
                        self.cons.other = None;
                    }
                }
            }
        }
        if self.cons.other.is_none()
            && let (Some(p), Some((at, since))) = (pointer, self.cons.rest)
            && p.distance(at) <= depth::REST_PX
        {
            let key = super::select_other_keys(ctx);
            if key != 0 || depth::may_open(now - since, self.cons.rest_clicked, popup) {
                let items = self.cons_candidates(p, rect);
                if items.len() > 1 {
                    self.cons.other = Some(AsmOther {
                        at: p,
                        items,
                        index: 0,
                    });
                } else {
                    // Nothing behind: not asked again until the cursor moves.
                    self.cons.rest_clicked = true;
                }
            } else if !self.cons.rest_clicked && now - since < depth::REST_SECONDS + 0.1 {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(
                    depth::REST_SECONDS + 0.05,
                ));
            }
        }
        let Some(o) = self.cons.other.clone() else {
            return false;
        };
        let n = o.items.len();
        let label = self.geom_label(&o.items[o.index]);
        let (step, accept) = super::select_other_chip(ctx, rect, o.at, o.index, n, &label);
        let index = depth::stepped(o.index, n, step);
        if let Some(x) = self.cons.other.as_mut() {
            x.index = index;
        }
        self.cons.hover = o.items.get(index).cloned();
        accept
    }

    /// What Select Other offers at `pos` while Constrain is open, the
    /// default pick first: the faces along the eye ray nearest first, then
    /// the edges within the pick radius (nearest on the screen first, hidden
    /// ones too); only what the active selection takes, each once.
    fn cons_candidates(&self, pos: Pos2, rect: Rect) -> Vec<GeomRef> {
        let mut all: Vec<GeomRef> = self.cons.hover.iter().cloned().collect();
        let Some((o, dir)) = self.camera.ray(pos, rect) else {
            return all;
        };
        let Some(dir) = dir.try_normalize(1e-12) else {
            return all;
        };
        let parts = self.pick_parts();
        let mut hits: Vec<((usize, String), Real)> = Vec::new();
        for (k, part) in parts.iter().enumerate() {
            let Some(mesh) = self.asm_mesh(part.component) else {
                continue;
            };
            let inv = part.place.inverse();
            for (f, t) in mesh.hits(&(inv * o), &(inv * dir)) {
                if let Some(name) = self.face_name(part, f) {
                    hits.push(((k, name), t));
                }
            }
        }
        for ((k, name), t) in crate::command::depth::along_ray(hits) {
            let part = &parts[k];
            let local = part.place.inverse() * (o + dir * t);
            all.push(GeomRef::Face {
                sub: part.sub.clone(),
                occurrence: part.top,
                name,
                hint: [local.x, local.y, local.z],
            });
        }
        let mut edges: Vec<(f32, GeomRef)> = Vec::new();
        for part in &parts {
            let Some(list) = self.asm_edges(part.component) else {
                continue;
            };
            for (r, pts) in list.iter() {
                let d = pts
                    .windows(2)
                    .filter_map(|w| {
                        let sp = self.camera.project(&(part.place * w[0]), rect)?;
                        let sq = self.camera.project(&(part.place * w[1]), rect)?;
                        Some(seg_dist(pos, sp, sq).0)
                    })
                    .fold(f32::INFINITY, f32::min);
                if d <= PICK_PX {
                    edges.push((
                        d,
                        GeomRef::Edge {
                            sub: part.sub.clone(),
                            occurrence: part.top,
                            edge: r.clone(),
                        },
                    ));
                }
            }
        }
        edges.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.extend(edges.into_iter().map(|(_, g)| g));
        let mut out: Vec<GeomRef> = Vec::new();
        for g in all {
            if !out.iter().any(|x| same_item(x, &g)) && self.cons_takes(&g) {
                out.push(g);
            }
        }
        out
    }

    /// The persistent name of face `f` of a part.
    /// [`Self::face_name`] for the panels.
    pub(super) fn face_name_pub(
        &self,
        part: &PickPart,
        f: crate::kernel::FaceId,
    ) -> Option<String> {
        self.face_name(part, f)
    }

    fn face_name(&self, part: &PickPart, f: crate::kernel::FaceId) -> Option<String> {
        self.with_part(part.component, |p| {
            p.body.face(f).and_then(|x| x.name.clone())
        })?
    }

    /// The snap points of planar face `f` of a part (part coordinates): its
    /// centre, the middles and ends of its straight edges, the centres of
    /// its round edges.
    fn face_snaps(
        &self,
        part: &PickPart,
        f: crate::kernel::FaceId,
    ) -> Option<(String, Vec<(relation::FaceSnap, Point3)>)> {
        use relation::FaceSnap;
        let occ = part.top;
        self.with_part(part.component, |p| {
            let body = &p.body;
            let name = body.face(f)?.name.clone()?;
            let centre = relation::resolve_local(
                body,
                &GeomRef::Face {
                    sub: Vec::new(),
                    occurrence: occ,
                    name: name.clone(),
                    hint: [0.0; 3],
                },
            )
            .ok()?;
            let Geom::Plane { p: c, .. } = centre else {
                return None;
            };
            let mut v = vec![(FaceSnap::Center, c)];
            let opts = crate::kernel::TessellationOptions::default();
            for e in crate::part::select::edges_of_face(body, f) {
                let Some(r) = crate::part::blend::edge_ref(body, e) else {
                    continue;
                };
                let Some(x) = body.edge(e) else {
                    continue;
                };
                match body.curve(x.curve) {
                    Some(crate::kernel::Curve::Circle(ci)) => {
                        if !v.iter().any(|(_, q)| (q - ci.center).norm() < 1e-6) {
                            v.push((FaceSnap::CircleCenter { edge: r }, ci.center));
                        }
                    }
                    Some(crate::kernel::Curve::Line(_)) => {
                        let Ok(pts) = body.sample_edge(e, &opts) else {
                            continue;
                        };
                        if let Some(m) = crate::part::select::polyline_middle(&pts) {
                            v.push((FaceSnap::EdgeMiddle { edge: r.clone() }, m));
                        }
                        for (end, q) in [(false, pts.first()), (true, pts.last())] {
                            if let Some(q) = q
                                && !v.iter().any(|(_, w)| (w - q).norm() < 1e-6)
                            {
                                v.push((
                                    FaceSnap::EdgeEnd {
                                        edge: r.clone(),
                                        end,
                                    },
                                    *q,
                                ));
                            }
                        }
                    }
                    _ => {}
                }
            }
            Some((name, v))
        })?
    }

    /// Joint origins under the cursor: on the planar face under it (or the
    /// one Shift holds) the nearest snap within 20 px — centre, edge middle,
    /// vertex, circle centre — else its centre; elsewhere an edge or axis.
    pub(super) fn joint_snap_under_pub(&mut self, pos: Pos2, rect: Rect) -> Option<GeomRef> {
        self.joint_snap_under(pos, rect, false)
    }

    fn joint_snap_under(&mut self, pos: Pos2, rect: Rect, shift: bool) -> Option<GeomRef> {
        let hit = self.part_hit(pos, rect);
        if !shift {
            self.cons.locked = None;
        }
        let face = match (self.cons.locked.clone(), hit) {
            (Some(l), _) => Some(l),
            (None, Some((part, f, _))) => Some((part, f)),
            (None, None) => None,
        };
        let Some((part, f)) = face else {
            return self.geom_under(pos, rect);
        };
        let Some((name, snaps)) = self.face_snaps(&part, f) else {
            // Not planar (a cylinder): its axis, or the edge under the cursor.
            return self.geom_under(pos, rect);
        };
        if shift && self.cons.locked.is_none() {
            self.cons.locked = Some((part.clone(), f));
        }
        let t = part.place;
        let mut best: Option<(f32, relation::FaceSnap, Point3)> = None;
        for (s, q) in &snaps {
            let Some(sp) = self.camera.project(&(t * q), rect) else {
                continue;
            };
            self.cons.snap_dots.push(sp);
            let d = (sp - pos).length();
            if d < 20.0 && best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, s.clone(), *q));
            }
        }
        let (at, q) = match best {
            Some((_, s, q)) => (s, q),
            None => (relation::FaceSnap::Center, snaps[0].1),
        };
        Some(GeomRef::FacePoint {
            sub: part.sub,
            occurrence: part.top,
            face: name,
            hint: [q.x, q.y, q.z],
            at,
        })
    }

    /// The part `g` lies on (inside a subassembly too) and its placement in
    /// the assembly — where a preview shows its top-level component while
    /// Constrain is open.
    pub(super) fn geom_part(&self, g: &GeomRef) -> Option<(DocRef, Transform3)> {
        let linked = self.linked();
        let a = self.assembly()?;
        let n = crate::assembly::tree::nested(&self.project, &linked, a, g.occurrence(), g.sub())
            .ok()?;
        let top = a.find(g.occurrence())?;
        let t = self
            .cons
            .preview
            .as_ref()
            .and_then(|p| p.get(&top.id).copied())
            .unwrap_or(top.transform);
        Some((n.component, t * n.at))
    }

    /// Outlines a picked face (its triangles), edge (its polyline), or an
    /// origin / work plane (a square), axis (a line) or point (a ring).
    pub(super) fn draw_geom(&self, painter: &egui::Painter, rect: Rect, g: &GeomRef, col: Color32) {
        if matches!(
            g,
            GeomRef::Origin { .. } | GeomRef::Work { .. } | GeomRef::FacePoint { .. }
        ) {
            self.draw_reference(painter, rect, g, col);
            return;
        }
        let Some((component, t)) = self.geom_part(g) else {
            return;
        };
        match g {
            GeomRef::Edge { edge, .. } => {
                let Some(edges) = self.asm_edges(component) else {
                    return;
                };
                if let Some((_, pts)) = edges.iter().find(|(r, _)| r == edge) {
                    let line: Vec<Pos2> = pts
                        .iter()
                        .filter_map(|p| self.camera.project(&(t * p), rect))
                        .collect();
                    painter.add(egui::Shape::line(line, Stroke::new(3.0, col)));
                }
            }
            GeomRef::Face { name, .. } => {
                let Some(mesh) = self.asm_mesh(component) else {
                    return;
                };
                let ids: Vec<crate::kernel::FaceId> = self
                    .with_part(component, |p| {
                        p.body
                            .faces()
                            .filter(|(_, f)| f.name.as_deref() == Some(name.as_str()))
                            .map(|(id, _)| id)
                            .collect()
                    })
                    .unwrap_or_default();
                let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 90);
                let mut m = egui::Mesh::default();
                for (f, [p, q, r]) in mesh.triangles() {
                    if !ids.contains(f) {
                        continue;
                    }
                    let (Some(sp), Some(sq), Some(sr)) = (
                        self.camera.project(&(t * p), rect),
                        self.camera.project(&(t * q), rect),
                        self.camera.project(&(t * r), rect),
                    ) else {
                        continue;
                    };
                    let i = m.vertices.len() as u32;
                    for s in [sp, sq, sr] {
                        m.colored_vertex(s, fill);
                    }
                    m.add_triangle(i, i + 1, i + 2);
                }
                painter.add(egui::Shape::mesh(m));
            }
            GeomRef::Origin { .. } | GeomRef::Work { .. } | GeomRef::FacePoint { .. } => {}
        }
    }

    /// The status-bar prompt while Constrain is open.
    /// The selections of the open Constrain / Joint as inputs (`steps`).
    pub(super) fn constrain_flow(&self) -> Option<crate::command::flow::Flow> {
        use crate::command::flow::{Flow, Selector};
        let d = self.cons.draft.as_ref()?;
        let one = |key, label, count: bool, color| Selector {
            key,
            label,
            prompt: label,
            accepts: d.slot_kinds(match key {
                "a" => 0,
                "b" => 1,
                _ => 2,
            }),
            single: true,
            required: true,
            count: usize::from(count),
            color,
        };
        let (first, second) = if d.assemble {
            ("Component", "Target")
        } else {
            ("Selection 1", "Selection 2")
        };
        let mut v = vec![
            one("a", first, d.a.is_some(), [64, 128, 242]),
            one("b", second, d.b.is_some(), [230, 120, 20]),
        ];
        if d.kind == ConstraintKind::Symmetry {
            v.push(one("plane", "Plane", d.plane.is_some(), [30, 160, 160]));
        }
        let active = ["a", "b", "plane"].get(d.active).copied();
        Some(Flow::new(v, active))
    }

    /// Makes selection `key` active; whether a Constrain is open.
    pub(super) fn constrain_activate(&mut self, key: &str) -> bool {
        let Some(d) = self.cons.draft.as_mut() else {
            return false;
        };
        d.active = match key {
            "b" => 1,
            "plane" => 2,
            _ => 0,
        };
        true
    }

    pub(super) fn constrain_prompt(&self) -> Option<String> {
        let d = self.cons.draft.as_ref()?;
        if d.assemble {
            return Some(if d.a.is_none() || d.active == 0 {
                "Assemble: pick a face, an edge or a vertex of the component to move".into()
            } else if d.b.is_none() {
                if d.kind == ConstraintKind::Insert {
                    "Assemble: pick the circular edge it goes to, on another component".into()
                } else {
                    "Assemble: pick where it goes, on another component".into()
                }
            } else {
                "Assemble: choose the type and the offset, then OK or Apply (Esc cancels)".into()
            });
        }
        if d.kind.is_joint() {
            return Some(if d.a.is_none() || d.active == 0 {
                "Joint: pick the first origin on a component: on a face its centre, an edge's midpoint or end, a circle's centre (white dots; hold Shift to keep that face), or an axis, or Origin / work geometry in the browser".into()
            } else if d.b.is_none() {
                "Joint: pick the second origin, on the component that moves".into()
            } else {
                format!(
                    "Joint ({}): Flip, lock or limit the motion, then OK or Apply (Esc cancels)",
                    d.kind.label()
                )
            });
        }
        let what = match d.kind {
            ConstraintKind::Insert => "a circular edge",
            ConstraintKind::Angle => "a planar face or a straight edge",
            _ => "a face or an edge",
        };
        Some(if d.a.is_none() || d.active == 0 {
            format!(
                "{}: pick the first selection, {what} of a component",
                d.command()
            )
        } else if d.b.is_none() || d.active == 1 {
            format!(
                "{}: pick the second selection, {what} of another component",
                d.command()
            )
        } else if d.kind == ConstraintKind::Symmetry && (d.plane.is_none() || d.active == 2) {
            "Symmetry: pick the plane the two mirror about (a face, a work plane, or an Origin plane in the browser)".into()
        } else {
            format!(
                "{}: set the offset, then OK or Apply (Esc cancels)",
                d.command()
            )
        })
    }

    // ---- panel -----------------------------------------------------------------

    /// The Place Constraint panel in Properties.
    pub(super) fn constrain_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.cons.draft.clone() else {
            return;
        };
        let title = if d.edit.is_some() {
            "Edit Constraint"
        } else {
            "Place Constraint"
        };
        let title = if d.assemble {
            "Assemble"
        } else if d.kind.is_joint() {
            if d.edit.is_some() {
                "Edit Joint"
            } else {
                "Place Joint"
            }
        } else {
            title
        };
        ui.label(RichText::new(title).strong());
        ui.separator();
        if d.assemble {
            self.assemble_fields(ui, &mut d);
        } else if d.kind.is_joint() {
            self.joint_fields(ui, &mut d);
        } else {
            cons_tabs(ui, &mut d);
            match d.tab {
                ConsTab::Assembly => self.constraint_fields(ui, &mut d),
                ConsTab::Motion => self.motion_fields(ui, &mut d),
                ConsTab::Transitional => self.transitional_fields(ui, &mut d),
                ConsTab::Set => self.set_fields(ui, &mut d),
            }
        }
        ui.add_space(4.0);
        ui.checkbox(&mut d.preview, "Show Preview");
        ui.separator();
        let mut action = None;
        ui.horizontal(|ui| {
            let ready = d.a.is_some() && d.b.is_some();
            let ok = ui.add_enabled(ready, super::theme::ok_button("OK"));
            if ok.clicked() || super::keys::panel_ok_key(ui, ready) {
                action = Some(true);
            }
            if d.edit.is_none()
                && (ui.add_enabled(ready, egui::Button::new("Apply")).clicked()
                    || super::keys::panel_apply(ui, ready))
            {
                action = Some(false);
            }
            if ui.button("Cancel").clicked() {
                self.cancel_constrain();
            }
        });
        if self.cons.draft.is_some() {
            let repredict = !d.typed && !d.kind.is_joint() && d.tab == ConsTab::Assembly;
            self.cons.draft = Some(d);
            if repredict {
                self.constrain_predict();
            }
        }
        if let Some(close) = action {
            self.commit_constrain(close);
        }
    }

    /// The joint's part of the panel: type, the two origins, Flip, the
    /// value (held or free) and the limits.
    fn joint_fields(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft) {
        if d.auto {
            let geom = |g: &Option<GeomRef>| g.as_ref().and_then(|r| self.asm_local_geom(r).ok());
            let (ga, gb) = (geom(&d.a), geom(&d.b));
            if let (Some(a), Some(b)) = (&d.a, &d.b) {
                let k = crate::assembly::joint::automatic([(a, ga.as_ref()), (b, gb.as_ref())]);
                if k != d.kind {
                    d.kind = k;
                    d.value = 0.0;
                    d.locked = false;
                }
            }
        }
        ui.label("Type");
        let shown = if d.auto {
            if d.a.is_some() && d.b.is_some() {
                format!("Automatic ({})", d.kind.label())
            } else {
                "Automatic".to_owned()
            }
        } else {
            d.kind.label().to_owned()
        };
        egui::ComboBox::from_id_salt("joint_type")
            .selected_text(shown)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(d.auto, "Automatic")
                    .on_hover_text(
                        "From the origins: a round edge's centre Rotational, a cylinder Cylindrical, a sphere Ball, else Rigid",
                    )
                    .clicked()
                {
                    d.auto = true;
                }
                for k in [
                    ConstraintKind::Rigid,
                    ConstraintKind::Rotational,
                    ConstraintKind::Slider,
                    ConstraintKind::Cylindrical,
                    ConstraintKind::Planar,
                    ConstraintKind::Ball,
                ] {
                    if ui.selectable_label(!d.auto && d.kind == k, k.label()).clicked() {
                        d.auto = false;
                        d.kind = k;
                        d.value = 0.0;
                        d.locked = false;
                        d.min = None;
                        d.max = None;
                    }
                }
            });
        ui.add_space(4.0);
        ui.label("Connect");
        self.selection_rows(ui, d, "origin");
        ui.checkbox(&mut d.aligned, "Flip").on_hover_text(
            "The second origin's z the same way as the first (they face each other otherwise)",
        );
        let Some(what) = d.kind.joint_value() else {
            return;
        };
        let angle = what == "Angle";
        let unit = |v: Real| if angle { v.to_degrees() } else { v };
        let back = |v: Real| if angle { v.to_radians() } else { v };
        let suffix = if angle { "°" } else { " mm" };
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.checkbox(&mut d.locked, format!("Lock {}", what.to_lowercase()))
                .on_hover_text("Hold the value; unticked, the motion is free between the limits");
            let mut v = unit(d.value);
            let before = v;
            ui.add_enabled(d.locked, ExprValue::new(&mut v).suffix(suffix));
            if v != before {
                d.value = back(v);
            }
        });
        ui.label("Limits");
        for (label, slot) in [("Minimum", &mut d.min), ("Maximum", &mut d.max)] {
            ui.horizontal(|ui| {
                let mut on = slot.is_some();
                if ui.checkbox(&mut on, label).changed() {
                    *slot = on.then_some(0.0);
                }
                if let Some(x) = slot.as_mut() {
                    let mut v = unit(*x);
                    let before = v;
                    ui.add(ExprValue::new(&mut v).suffix(suffix));
                    if v != before {
                        *x = back(v);
                    }
                }
            });
        }
    }

    /// Selection rows 1 and 2 of the panel.
    fn selection_rows(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft, what: &str) {
        for (k, (label, g)) in [("1", d.a.clone()), ("2", d.b.clone())]
            .into_iter()
            .enumerate()
        {
            let text = match &g {
                Some(g) => format!("{label}  {}", self.geom_label(g)),
                None => format!("{label}  (pick the {what})"),
            };
            self.cons_row(
                ui,
                d,
                k,
                text,
                "Click, then pick in the view or the browser",
            );
        }
    }

    /// One selection row: click to make it active; a plane input (rule 24) has the quick
    /// choice of the assembly's XY / XZ / YZ (and UCS) planes beside it.
    pub(super) fn cons_row(
        &mut self,
        ui: &mut egui::Ui,
        d: &mut ConstrainDraft,
        k: usize,
        text: String,
        hover: &str,
    ) {
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(d.active == k, text)
                .on_hover_text(hover)
                .clicked()
            {
                d.active = k;
            }
            if d.offers_planes(k)
                && let Some(p) = super::command_ui::quick_planes(ui)
            {
                chosen = Some(p);
            }
        });
        if let Some(p) = chosen {
            let tools = self
                .assembly()
                .and_then(|a| a.features.as_ref().map(|f| f.occurrence));
            match d.quick_plane(k, &p, tools) {
                Ok(()) => self.scene_dirty = true,
                Err(e) => self.file_status = Some(Err(format!("{}: {e}", d.command()))),
            }
        }
    }

    /// Are both selections of a Mate points (nothing for an offset to measure)?
    fn both_points(&self, d: &ConstrainDraft) -> bool {
        let point = |g: &Option<GeomRef>| {
            g.as_ref().is_some_and(|r| {
                self.asm_local_geom(r)
                    .is_ok_and(|x| matches!(relation::for_kind(d.kind, r, x), Geom::Point { .. }))
            })
        };
        point(&d.a) && point(&d.b)
    }

    /// Assemble's part of the panel: only the types what was picked allows.
    fn assemble_fields(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft) {
        ui.label("Selections");
        for (k, label, g) in [(0, "Component", d.a.clone()), (1, "Target", d.b.clone())] {
            let text = match &g {
                Some(g) => format!("{label}  {}", self.geom_label(g)),
                None => format!("{label}  (pick)"),
            };
            self.cons_row(ui, d, k, text, "Click, then pick in the view");
        }
        ui.add_space(4.0);
        ui.label("Type");
        let geom = |g: &Option<GeomRef>| g.as_ref().and_then(|r| self.asm_local_geom(r).ok());
        let planes = matches!(
            (geom(&d.a), geom(&d.b)),
            (Some(Geom::Plane { .. }), Some(Geom::Plane { .. }))
        );
        ui.horizontal_wrapped(|ui| {
            if d.kind == ConstraintKind::Insert {
                if ui.selectable_label(!d.aligned, "Insert Opposed").clicked() {
                    d.aligned = false;
                }
                if ui.selectable_label(d.aligned, "Insert Aligned").clicked() {
                    d.aligned = true;
                }
                return;
            }
            for (label, kind) in [
                ("Mate", ConstraintKind::Mate),
                ("Flush", ConstraintKind::Flush),
            ] {
                if ui.selectable_label(d.kind == kind, label).clicked() {
                    if d.kind == ConstraintKind::Angle {
                        d.value = 0.0;
                    }
                    d.kind = kind;
                    d.predict = false;
                }
            }
            if planes
                && ui
                    .selectable_label(d.kind == ConstraintKind::Angle, "Angle")
                    .clicked()
            {
                d.kind = ConstraintKind::Angle;
                d.predict = false;
                d.typed = false;
            }
        });
        ui.add_space(4.0);
        let angle = d.kind == ConstraintKind::Angle;
        let open =
            !self.both_points(d) && !self.is_axis_mate_refs(d.kind, d.a.as_ref(), d.b.as_ref());
        ui.add_enabled_ui(open, |ui| {
            ui.horizontal(|ui| {
                ui.label(if angle { "Angle" } else { "Offset" });
                let mut v = if angle { d.value.to_degrees() } else { d.value };
                let before = v;
                ui.add(
                    ExprValue::new(&mut v)
                        .suffix(if angle { "°" } else { " mm" })
                        .equation(&mut d.expr)
                        .cursor(if angle { "Angle" } else { "Offset" }),
                );
                if v != before {
                    d.value = if angle { v.to_radians() } else { v };
                    d.typed = true;
                }
            });
        });
    }

    /// The constraint's part of the panel (Mate / Angle / Insert).
    fn constraint_fields(&mut self, ui: &mut egui::Ui, d: &mut ConstrainDraft) {
        ui.label("Type");
        ui.horizontal_wrapped(|ui| {
            for (label, kind) in [
                ("Mate", ConstraintKind::Mate),
                ("Angle", ConstraintKind::Angle),
                ("Tangent", ConstraintKind::Tangent),
                ("Insert", ConstraintKind::Insert),
                ("Symmetry", ConstraintKind::Symmetry),
            ] {
                let on = d.kind == kind
                    || (kind == ConstraintKind::Mate && d.kind == ConstraintKind::Flush);
                if ui.selectable_label(on, label).clicked() && !on {
                    d.kind = kind;
                    d.a = None;
                    d.b = None;
                    d.plane = None;
                    d.active = 0;
                    d.typed = false;
                    d.value = 0.0;
                }
            }
        });
        ui.add_space(4.0);
        ui.label("Selections");
        let mut rows = vec![("1", d.a.clone()), ("2", d.b.clone())];
        if d.kind == ConstraintKind::Symmetry {
            rows.push(("Plane", d.plane.clone()));
        }
        for (k, (label, g)) in rows.into_iter().enumerate() {
            let text = match &g {
                Some(g) => format!("{label}  {}", self.geom_label(g)),
                None => format!("{label}  (pick)"),
            };
            self.cons_row(
                ui,
                d,
                k,
                text,
                "Click, then pick in the view (planes also in the browser, or XY / XZ / YZ here)",
            );
        }
        ui.add_space(4.0);
        // A Mate of axes (holes, shafts): what is left is a turn, so its value
        // is an angle, held only with Lock Rotation.
        let axes = self.is_axis_mate_refs(d.kind, d.a.as_ref(), d.b.as_ref());
        if axes {
            let mut lock = d.locked;
            if ui
                .checkbox(&mut lock, "Lock Rotation")
                .on_hover_text("Hold the turn about the axes at the angle below")
                .changed()
            {
                d.locked = lock;
                if lock {
                    d.value = self.axis_turn(d).unwrap_or(0.0);
                    d.typed = true;
                }
            }
        }
        let angle = d.kind == ConstraintKind::Angle || axes;
        ui.add_enabled_ui((!axes || d.locked) && !self.both_points(d), |ui| {
            ui.horizontal(|ui| {
                ui.label(if angle { "Angle" } else { "Offset" });
                let mut v = if angle { d.value.to_degrees() } else { d.value };
                let before = v;
                ui.add(
                    ExprValue::new(&mut v)
                        .suffix(if angle { "°" } else { " mm" })
                        .equation(&mut d.expr)
                        .cursor(if angle { "Angle" } else { "Offset" }),
                );
                if v != before {
                    d.value = if angle { v.to_radians() } else { v };
                    d.typed = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.label("Solution");
        ui.horizontal(|ui| match d.kind {
            ConstraintKind::Mate | ConstraintKind::Flush => {
                for (label, k) in [
                    ("Mate", ConstraintKind::Mate),
                    ("Flush", ConstraintKind::Flush),
                ] {
                    if ui.selectable_label(d.kind == k, label).clicked() {
                        // The user's choice: prediction no longer decides it.
                        d.kind = k;
                        d.predict = false;
                    }
                }
            }
            ConstraintKind::Insert => {
                if ui.selectable_label(!d.aligned, "Opposed").clicked() {
                    d.aligned = false;
                }
                if ui.selectable_label(d.aligned, "Aligned").clicked() {
                    d.aligned = true;
                }
            }
            ConstraintKind::Angle => {
                ui.label("Undirected");
            }
            ConstraintKind::Tangent => {
                if ui.selectable_label(d.aligned, "Inside").clicked() {
                    d.aligned = true;
                }
                if ui.selectable_label(!d.aligned, "Outside").clicked() {
                    d.aligned = false;
                }
            }
            _ => {}
        });
        ui.add_space(4.0);
        if ui
            .checkbox(&mut d.predict, "Predict Orientation")
            .on_hover_text("Mate or Flush from the faces' normals as they are now")
            .changed()
        {
            d.typed = false;
        }
        let mut keep = self.constrain_current_offset;
        if ui
            .checkbox(&mut keep, "Use the current distance")
            .on_hover_text(
                "On: the offset is the distance the components have now. Off: they snap together at 0. Remembered for every constraint.",
            )
            .changed()
        {
            self.constrain_current_offset = keep;
            d.typed = false;
        }
        // Limits: the offset (angle) moves freely between them when dragged.
        let unit = |v: Real| if angle { v.to_degrees() } else { v };
        let back = |v: Real| if angle { v.to_radians() } else { v };
        let suffix = if angle { "°" } else { " mm" };
        ui.add_space(4.0);
        ui.label("Limits");
        for (label, slot) in [("Minimum", &mut d.min), ("Maximum", &mut d.max)] {
            ui.horizontal(|ui| {
                let mut on = slot.is_some();
                if ui.checkbox(&mut on, label).changed() {
                    *slot = on.then_some(d.value);
                }
                if let Some(x) = slot.as_mut() {
                    let mut v = unit(*x);
                    let before = v;
                    ui.add(ExprValue::new(&mut v).suffix(suffix));
                    if v != before {
                        *x = back(v);
                    }
                }
            });
        }
        if d.min.is_some() || d.max.is_some() {
            ui.checkbox(&mut d.resting, "Use Offset As Resting Position").on_hover_text(
                "On: the component springs back to the offset after a drag. Off: it stays where it is dropped between the limits",
            );
        }
    }

    pub(super) fn geom_label(&self, g: &GeomRef) -> String {
        let occ = if g.occurrence() == relation::ASSEMBLY {
            "Assembly".to_owned()
        } else {
            let linked = self.linked();
            self.assembly()
                .and_then(|a| {
                    crate::assembly::tree::nested(
                        &self.project,
                        &linked,
                        a,
                        g.occurrence(),
                        g.sub(),
                    )
                    .ok()
                    .map(|n| n.name)
                })
                .unwrap_or_else(|| "?".to_owned())
        };
        match g {
            GeomRef::Face { .. } => format!("{occ} face"),
            GeomRef::Edge { .. } => format!("{occ} edge"),
            GeomRef::Origin { item, .. } => format!("{occ} {}", item.label()),
            GeomRef::Work { id, .. } => format!("{occ} {id}"),
            GeomRef::FacePoint { at, .. } => format!("{occ} face {}", at.label()),
        }
    }

    /// An origin or work plane / axis / point drawn where it is in the
    /// assembly, sized by its component.
    fn draw_reference(&self, painter: &egui::Painter, rect: Rect, g: &GeomRef, col: Color32) {
        let Ok(local) = self.asm_local_geom(g) else {
            return;
        };
        // The assembly's own origin and its work features (the hidden tools
        // part at the origin, spec 3.10 T0) are sized by the assembly, and
        // a plane is drawn about the assembly's centre.
        let whole = g.occurrence() == relation::ASSEMBLY
            || Some(g.occurrence()) == self.asm_tools_occurrence();
        let centre = whole
            .then(|| self.assembly_box())
            .flatten()
            .map(|(lo, hi)| nalgebra::center(&lo, &hi));
        let (t, size) = if whole {
            let size = self
                .assembly_box()
                .map_or(60.0, |(lo, hi)| (hi - lo).norm() * 0.4);
            (Transform3::identity(), size.max(20.0))
        } else {
            let Some(occ) = self.assembly().and_then(|a| a.find(g.occurrence())) else {
                return;
            };
            let t = self
                .cons
                .preview
                .as_ref()
                .and_then(|p| p.get(&occ.id).copied())
                .unwrap_or(occ.transform);
            let size = self
                .asm_occ_mesh(occ)
                .and_then(|m| m.bbox)
                .map_or(40.0, |(lo, hi)| (hi - lo).norm() * 0.6);
            (t, size.max(10.0))
        };
        let geom = local.moved(&t);
        let stroke = Stroke::new(2.0, col);
        let fill = Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 50);
        let pr = |p: Point3| self.camera.project(&p, rect);
        match geom {
            Geom::Plane { p, n } => {
                let p = centre.map_or(p, |c| c - n * (c - p).dot(&n));
                let u = if n.x.abs() < 0.9 {
                    n.cross(&crate::kernel::Vector3::x())
                } else {
                    n.cross(&crate::kernel::Vector3::y())
                }
                .normalize();
                let v = n.cross(&u);
                let h = size / 2.0;
                let pts: Vec<Pos2> = [(-h, -h), (h, -h), (h, h), (-h, h)]
                    .iter()
                    .filter_map(|&(a, b)| pr(p + u * a + v * b))
                    .collect();
                if pts.len() == 4 {
                    painter.add(egui::Shape::convex_polygon(pts, fill, stroke));
                }
            }
            Geom::Axis { p, d } => {
                if let (Some(a), Some(b)) = (pr(p - d * size / 2.0), pr(p + d * size / 2.0)) {
                    painter.line_segment([a, b], stroke);
                }
            }
            Geom::Cylinder { p, d, .. } => {
                if let (Some(a), Some(b)) = (pr(p - d * size / 2.0), pr(p + d * size / 2.0)) {
                    painter.line_segment([a, b], stroke);
                }
            }
            Geom::Point { p } | Geom::Circle { c: p, .. } | Geom::Sphere { c: p, .. } => {
                if let Some(s) = pr(p) {
                    painter.circle(s, 5.0, fill, stroke);
                }
            }
            Geom::Frame { p, .. } => {
                if let Some(s) = pr(p) {
                    painter.circle(s, 5.0, fill, stroke);
                }
            }
        }
    }

    /// A joint origin as a small triad (x red, y green, z blue) where the
    /// picked geometry puts it.
    fn draw_joint_origin(&self, painter: &egui::Painter, rect: Rect, g: &GeomRef) {
        let Ok(local) = self.asm_local_geom(g) else {
            return;
        };
        let (t, size) = match self.assembly().and_then(|a| a.find(g.occurrence())) {
            Some(occ) => (
                self.cons
                    .preview
                    .as_ref()
                    .and_then(|p| p.get(&occ.id).copied())
                    .unwrap_or(occ.transform),
                self.asm_occ_mesh(occ)
                    .and_then(|m| m.bbox)
                    .map_or(30.0, |(lo, hi)| (hi - lo).norm() * 0.15),
            ),
            None => (Transform3::identity(), 20.0),
        };
        let f = crate::assembly::joint::frame_of(&local.as_frame().moved(&t));
        let y = f.z.cross(&f.x);
        let Some(o) = self.camera.project(&f.p, rect) else {
            return;
        };
        for (axis, col) in [
            (f.x, Color32::from_rgb(235, 80, 70)),
            (y, Color32::from_rgb(90, 200, 110)),
            (f.z, Color32::from_rgb(80, 160, 255)),
        ] {
            if let Some(e) = self.camera.project(&(f.p + axis * size), rect) {
                painter.line_segment([o, e], Stroke::new(2.5, col));
            }
        }
        painter.circle_filled(o, 4.0, Color32::WHITE);
    }

    // ---- browser and Properties ----------------------------------------------

    pub(super) fn toggle_constraint_suppress(&mut self, id: u32) {
        let r = self.asm_try("Suppress Constraint", |a| {
            if let Some(c) = a.constraint_mut(id) {
                c.suppressed = !c.suppressed;
            }
        });
        if let Err(e) = r {
            self.file_status = Some(Err(format!("Suppress: {e}")));
        }
    }

    pub(super) fn delete_constraint(&mut self, id: u32) {
        let _ = self.asm_try("Delete Constraint", |a| {
            a.constraints.retain(|c| c.id != id)
        });
        if self.cons.selected == Some(id) {
            self.cons.selected = None;
        }
        self.cons.more.retain(|x| *x != id);
    }

    /// What a command on constraint `id` works on: the whole selection when `id` is in it.
    pub(super) fn constraints_with(&self, id: u32) -> Vec<u32> {
        let mut all: Vec<u32> = self.cons.selected.into_iter().collect();
        all.extend(&self.cons.more);
        if all.contains(&id) { all } else { vec![id] }
    }

    /// Properties of the constraint selected in the browser; `false` when
    /// there is none.
    /// Is this a Mate / Flush of two axes?
    pub(super) fn is_axis_mate_refs(
        &self,
        kind: ConstraintKind,
        a: Option<&GeomRef>,
        b: Option<&GeomRef>,
    ) -> bool {
        let (Some(a), Some(b)) = (a, b) else {
            return false;
        };
        matches!((self.asm_local_geom(a), self.asm_local_geom(b)),
        (Ok(x), Ok(y)) if relation::is_axis_mate(
            kind,
            &relation::for_kind(kind, a, x),
            &relation::for_kind(kind, b, y),
        ))
    }

    /// The turn about the axes of a Mate as the components stand.
    pub(super) fn relation_turn(&self, c: &Constraint) -> Option<Real> {
        let asm = self.assembly()?;
        let world = |r: &GeomRef| -> Option<Geom> {
            let t = match r.occurrence() {
                relation::ASSEMBLY => Transform3::identity(),
                o => asm.find(o)?.transform,
            };
            Some(self.asm_local_geom(r).ok()?.as_frame().moved(&t))
        };
        relation::measure(c, &world(&c.a)?, &world(&c.b)?)
    }

    /// [`Self::relation_turn`] for the open dialog.
    fn axis_turn(&self, d: &ConstrainDraft) -> Option<Real> {
        self.relation_turn(&d.constraint()?)
    }

    pub(super) fn constraint_properties(&mut self, ui: &mut egui::Ui) -> bool {
        let Some(c) = self
            .cons
            .selected
            .and_then(|id| self.assembly()?.constraint(id).cloned())
        else {
            return false;
        };
        ui.label(RichText::new(&c.name).strong());
        ui.label(format!("{}: {}", self.geom_label(&c.a), c.a.label()));
        ui.label(format!("{}: {}", self.geom_label(&c.b), c.b.label()));
        if let Some((_, e)) = self.cons.last.sick.iter().find(|(id, _)| *id == c.id) {
            ui.colored_label(super::theme::tokens().error, format!("Sick: {e}"));
        }
        if c.kind.is_joint() {
            ui.label(format!("Joint type: {}", c.kind.label()));
            if let Some(what) = c.kind.joint_value() {
                let unit = |v: Real| if what == "Angle" { v.to_degrees() } else { v };
                let sfx = if what == "Angle" { "°" } else { " mm" };
                ui.label(if c.locked {
                    format!("{what}: {:.3}{sfx} (locked)", unit(c.value))
                } else {
                    format!("{what}: free")
                });
                if c.min.is_some() || c.max.is_some() {
                    let f = |x: Option<Real>| {
                        x.map_or("—".to_owned(), |v| format!("{:.3}{sfx}", unit(v)))
                    };
                    ui.label(format!("Limits: {} … {}", f(c.min), f(c.max)));
                }
            }
            let mut s = c.suppressed;
            if ui.checkbox(&mut s, "Suppress").changed() {
                self.toggle_constraint_suppress(c.id);
            }
            ui.horizontal(|ui| {
                if ui.button("Edit...").clicked() {
                    self.edit_constraint(c.id);
                }
                if ui
                    .button("Drive...")
                    .on_hover_text("Animate its value")
                    .clicked()
                {
                    self.open_drive(c.id);
                }
                if ui.button("Delete").clicked() {
                    self.delete_constraint(c.id);
                }
            });
            return true;
        }
        // Mate or Flush, at any time.
        if matches!(c.kind, ConstraintKind::Mate | ConstraintKind::Flush) {
            let mut to = None;
            ui.horizontal(|ui| {
                ui.label("Solution");
                for k in [ConstraintKind::Mate, ConstraintKind::Flush] {
                    if ui.selectable_label(c.kind == k, k.label()).clicked() && c.kind != k {
                        to = Some(k);
                    }
                }
            });
            if let Some(k) = to
                && let Err(e) = self.asm_try("Edit Constraint", |a| {
                    if let Some(x) = a.constraint_mut(c.id) {
                        x.kind = k;
                    }
                })
            {
                self.file_status = Some(Err(format!("{}: {e}", k.label())));
            }
        }
        let axes = self.is_axis_mate_refs(c.kind, Some(&c.a), Some(&c.b));
        if axes {
            let mut lock = c.locked;
            if ui
                .checkbox(&mut lock, "Lock Rotation")
                .on_hover_text("Hold the turn about the axes at the angle below")
                .changed()
            {
                let now = self.relation_turn(&c).unwrap_or(c.value);
                if let Err(e) = self.asm_try("Edit Constraint", |a| {
                    if let Some(x) = a.constraint_mut(c.id) {
                        x.locked = lock;
                        if lock {
                            x.value = now;
                        }
                    }
                }) {
                    self.file_status = Some(Err(format!("{}: {e}", c.kind.label())));
                }
            }
        }
        let angle = c.kind == ConstraintKind::Angle || axes;
        let mut v = if angle { c.value.to_degrees() } else { c.value };
        let mut expr = c.expr.clone();
        let before = v;
        ui.add_enabled_ui(!axes || c.locked, |ui| {
            ui.horizontal(|ui| {
                ui.label(if angle { "Angle" } else { "Offset" });
                ui.add(
                    ExprValue::new(&mut v)
                        .suffix(if angle { "°" } else { " mm" })
                        .equation(&mut expr),
                );
            });
        });
        if v != before {
            let value = if angle { v.to_radians() } else { v };
            if let Err(e) = self.asm_try("Edit Constraint", |a| {
                if let Some(x) = a.constraint_mut(c.id) {
                    x.value = value;
                    x.expr = expr;
                }
            }) {
                self.file_status = Some(Err(format!("{}: {e}", c.kind.label())));
            }
        }
        let mut s = c.suppressed;
        if ui.checkbox(&mut s, "Suppress").changed() {
            self.toggle_constraint_suppress(c.id);
        }
        ui.horizontal(|ui| {
            if ui.button("Edit...").clicked() {
                self.edit_constraint(c.id);
            }
            if ui
                .button("Drive...")
                .on_hover_text("Animate its value")
                .clicked()
            {
                self.open_drive(c.id);
            }
            if ui.button("Delete").clicked() {
                self.delete_constraint(c.id);
            }
        });
        true
    }
}

/// Distance from `p` to the segment `a`–`b` (screen) and the parameter of
/// the nearest point.
fn seg_dist(p: Pos2, a: Pos2, b: Pos2) -> (f32, f32) {
    let ab = b - a;
    let len2 = ab.length_sq();
    let s = if len2 < 1e-6 {
        0.0
    } else {
        ((p - a).dot(ab) / len2).clamp(0.0, 1.0)
    };
    ((a + ab * s - p).length(), s)
}

/// Whether Shift is held (Joint: hold the face under the cursor).
fn shift_down(painter: &egui::Painter) -> bool {
    painter.ctx().input(|i| i.modifiers.shift)
}
