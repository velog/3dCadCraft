//! The assembly environment, step A1 (`docs/spec/3.1-assemblies.md` §3.1):
//! Place (with a box preview on the cursor, 90° turns and Place Grounded
//! at Origin), selection and prehighlight of occurrences, Free Move (a
//! drag in the view plane), Free Rotate (trackball inside the circle, roll
//! on its rim), Grounded / Visibility / Open / Delete, the browser tree,
//! Properties (position and rotation as expression fields) and the scene
//! (each occurrence drawn with its part's appearances, moved by its
//! transform).
//!
//! The data and the geometry (names, ids, picking in the occurrence's own
//! frame) are GUI-free in [`crate::assembly`]. While an assembly is the
//! active document, `part()` is the empty stand-in, so no part command
//! can touch anything (and `apply` refuses commands not valid in an
//! assembly).

use std::collections::HashMap;
use std::sync::Arc;

use eframe::egui::{self, Color32, PointerButton, Pos2, Rect, RichText, Stroke};

use super::CadCraftApp;
use super::icons::{Icon, menu_item};
use super::ribbon::Action;
use super::valuefield::ExprValue;
use crate::assembly::{self as asm, Hit, PickMesh};
use crate::document::{AssemblyDocument, DocRef, DocumentData, DocumentId};
use crate::kernel::{Plane, Point3, Real, Transform3, Vector3};
use crate::part::PlaneRef;

/// An open assembly command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum AsmTool {
    /// Place: every click puts the document down as a new occurrence
    /// (named after `AsmUi::place_name`).
    Place(DocRef),
    /// Free Move: drag any component (grounded ones too).
    FreeMove,
    /// Free Rotate: the component turned (after the first click).
    FreeRotate(Option<u32>),
    /// Smart Drop: a library family resized to the hole under the cursor
    /// (`AsmUi::smart` holds its state).
    SmartDrop,
    /// Show: every click shows (or takes away) a component's relationships.
    ShowRel,
}

impl AsmTool {
    fn action(self) -> Action {
        match self {
            AsmTool::Place(_) => Action::AsmPlace,
            AsmTool::FreeMove => Action::AsmFreeMove,
            AsmTool::FreeRotate(_) => Action::AsmFreeRotate,
            AsmTool::SmartDrop => Action::AsmPlace,
            AsmTool::ShowRel => Action::AsmShowRel,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum DragKind {
    /// Along the view plane through `grab`.
    Move { grab: Point3 },
    /// Free rotation about `pivot` (inside the circle).
    Trackball { pivot: Point3 },
    /// In the screen plane about `pivot` (on the circle's rim).
    Roll { pivot: Point3, center: Pos2 },
}

/// A drag of an occurrence in progress.
#[derive(Clone, Copy, Debug)]
pub(super) struct AsmDrag {
    id: u32,
    /// A component inside `id` when that is a flexible subassembly (the
    /// drag moves it there; `start` is then its place in the assembly).
    inside: Option<u32>,
    kind: DragKind,
    start: Transform3,
    last: Pos2,
    /// Free Rotate's circle radius in points.
    radius: f32,
}

/// A picking mesh with the signature it was built for.
type CachedMesh = (String, Arc<PickMesh>);

/// Each belt or chain drive's seat coordinate systems: (belt occurrence, UCS
/// ids of the Assembly Features part).
pub(super) type DriveSeats = std::rc::Rc<Vec<(u32, Vec<String>)>>;

/// The assembly environment's UI state.
#[derive(Default)]
pub(super) struct AsmUi {
    /// Representations: the Override window, the table, renaming (spec 3.9).
    pub(super) reps: super::reps::RepsUi,
    /// The Variants window (parts and assemblies).
    pub(super) variants: super::variants::VariantsUi,
    /// Selected occurrences (ids).
    pub sel: Vec<u32>,
    /// The open panel of a frame joint's glyph, with its preview (spec 6.1
    /// §3.14, `gui/frame_joints.rs`).
    pub corner_menu: Option<super::frame_joints::JointEdit>,
    /// The open Create New Frame dialog (spec 6.1 §3.6a).
    pub frame_new: Option<super::frame_ctx::FrameNew>,
    /// Frame Generator Missing Member: members whose skeleton geometry is
    /// gone (member, reason), shown once each until kept or deleted.
    pub frame_missing: Vec<(u32, String)>,
    /// Members already reported missing (not shown again).
    pub frame_missing_seen: Vec<u32>,
    /// The open Frame Member Naming dialog with the members it names.
    pub frame_naming: Option<super::frame::FrameNaming>,
    /// The frame panel's manipulator being dragged (`gui/frame_manip.rs`).
    pub frame_grip: Option<super::frame_manip::Held>,
    /// The Lengthen/Shorten arrow being dragged (`gui/frame_drag.rs`).
    pub frame_end_grip: Option<super::frame_drag::EndHeld>,
    /// The Pattern Component handle being dragged (`gui/asm_pattern_drag.rs`).
    pub pattern_grip: Option<super::asm_pattern_drag::PatternHeld>,
    /// The occurrence under the cursor.
    pub hover: Option<u32>,
    /// The open command.
    pub tool: Option<AsmTool>,
    drag: Option<AsmDrag>,
    /// The turn given to the next placed occurrences (right-click → Rotate).
    place_turn: Option<Transform3>,
    /// The Place Component window, while it is open.
    pub place: Option<super::place::PlaceDialog>,
    /// The Place window was opened by Replace's Browse: the chosen part
    /// becomes Replace's new component instead of being placed.
    pub place_for_replace: bool,
    /// The Place from Library window.
    pub(super) library: Option<super::library::LibraryUi>,
    /// Smart Drop's state while its tool runs.
    pub(super) smart: Option<super::smart_drop::SmartDrop>,
    /// The Change Size window.
    pub(super) change_size: Option<super::smart_drop::ChangeSize>,
    /// The Create Part Family window.
    pub(super) part_family: Option<super::part_family::PartFamilyUi>,
    /// The Place window chooses the Derive panel's source part.
    pub place_for_derive: bool,
    /// The Derive panel's chosen source and its name.
    pub derive_source: Option<(DocRef, String)>,
    /// The bodies an edited derived feature leaves out (kept by Edit).
    pub derive_exclude: Vec<String>,
    /// Occurrences cut by assembly features: their cut copies.
    pub cuts: super::asm_features::CutCache,
    /// Replace's new component and the name its occurrences get.
    pub replace_with: Option<(DocRef, String)>,
    /// The name the placed occurrences get (`bracket` → `bracket:1`).
    pub place_name: String,
    /// The part files the assembly links (loaded once, reloaded when the
    /// file changes on disk).
    pub libs: super::place::LibCache,
    /// Picking triangles per component (by its body signature).
    meshes: std::cell::RefCell<HashMap<DocRef, (String, Arc<PickMesh>)>>,
    /// Picking triangles of flexible subassembly occurrences (their parts
    /// where they stand in that occurrence), by component and occurrence.
    flex_meshes: std::cell::RefCell<HashMap<(DocRef, u32), CachedMesh>>,
    /// Features, faces and edges selected under Feature priority / Select
    /// Faces and Edges (`gui/asm_select.rs`), and the one under the cursor.
    pub sub: Vec<super::asm_select::AsmSub>,
    pub sub_hover: Option<super::asm_select::AsmSub>,
    /// The open component selection mode (`asm_select_modes`).
    pub sel_mode: Option<super::asm_select_modes::SelModeDraft>,
    /// The selection before the last mode, for Previous Selection.
    pub prev_sel: Vec<u32>,
    /// The feature row under the cursor in the browser (prehighlighted).
    pub tree_hover: Option<super::asm_select::AsmSub>,
    /// The browser's search text.
    pub search: String,
    /// The browser's component rows and the key they were built for
    /// (`assembly::browser::key` + the linked files): rebuilt only when it
    /// changes, never walked per row.
    pub tree_rows: Option<(u64, std::rc::Rc<crate::assembly::browser::Rows>)>,
    /// Each belt or chain drive's seat coordinate systems (belt occurrence,
    /// UCS ids) and the key they were found for: listed under the belt in
    /// the browser, found again only when the assembly changes (rule 20).
    pub drive_seats: Option<(u64, DriveSeats)>,
    /// The (selection, hover) the scene was last built with.
    scene_state: (Vec<u32>, Option<u32>),
    /// The (hovered occurrence, hovered feature / face) the overlay was last built with.
    overlay_state: (Option<u32>, Option<super::asm_select::AsmSub>),
    /// The frame panel's tinted members the scene was last built with.
    scene_frame: Vec<(u32, [u8; 3])>,
    scene_sub: (
        Vec<super::asm_select::AsmSub>,
        Option<super::asm_select::AsmSub>,
    ),
    /// The assembly a component was opened from (browser *Return*).
    pub came_from: Option<DocumentId>,
    /// An assembly sketch is open (spec 3.10 T0): the tools part is edited
    /// in place for it, and the sketch's end returns to the assembly.
    pub sketch_return: bool,
    /// Faces of components an open work feature command picked in place
    /// (`PlaneRef::Context("?k")` = entry `k`), added to the part at OK
    /// after its Undo checkpoint; with their highlight.
    pub work_contexts: Vec<(crate::part::context::ContextRef, Option<ContextHover>)>,
    /// The edge or vertex of another component under the cursor while a
    /// work feature command is open: `?k` for `k` = the next entry.
    pub work_new_context: std::cell::RefCell<Option<crate::part::context::ContextRef>>,
    /// The assembly's box when its work features are drawn or made: the
    /// tools part has no body of its own to size them by.
    pub work_box: std::cell::Cell<Option<(Point3, Point3)>>,
    /// The assembly work feature whose browser row is hovered (lit in the
    /// view on the next frame).
    pub work_hover: std::cell::RefCell<Option<String>>,
    /// The features of the part edited in place seen so far (*Features are
    /// initially adaptive*).
    pub in_place_features: Option<(DocumentId, Vec<String>)>,
    /// Edit in place (spec 3.10 §3.2): the part being edited and where it
    /// lies in the assembly it came from (the rest is drawn around it).
    pub in_place: Option<InPlace>,
    /// The cross-part reference a sketch-plane click on another component
    /// makes (taken by `plane_picked` after its Undo checkpoint).
    pub pending_context: Option<crate::part::context::ContextRef>,
    /// The other component's face under the cursor while a sketch plane is
    /// picked (prehighlight): its component, face and placement in the
    /// edited part's coordinates.
    pub context_hover: Option<ContextHover>,
    /// Why the last Update of cross-part references failed (sick sources,
    /// an assembly that does not settle); `None` when it went through.
    pub context_error: Option<String>,
    /// The references whose source changed since their copies were taken
    /// (the Quick Access Update button), and when that was last looked at.
    pub context_stale: (f64, Vec<String>),
    /// Copied occurrences (Ctrl+C): component, placement, name.
    clipboard: Vec<(DocRef, Transform3, String)>,
    /// Isolate: only these occurrences are drawn and picked until Undo
    /// Isolate (a view state, not saved, as Inventor's temporary
    /// representation).
    pub isolated: Option<Vec<u32>>,
    /// Focus the browser's search field (Ctrl+F; taken by the bar).
    pub search_focus: bool,
    /// Find in Browser: the row to open and scroll to (taken by the tree).
    pub find_in_browser: Option<u32>,
    /// Analyze Interference: the running search and its result window.
    pub interference: super::interference::InterferenceUi,
    /// Pattern Component: the key of the copies drawn as its preview.
    pub pattern_preview: Option<String>,
    /// Pattern Component: why a pattern could not place (all) its copies the
    /// last time it was placed, by pattern id (its browser node is sick).
    pub pattern_health: std::cell::RefCell<std::collections::HashMap<u32, String>>,
    /// Where the view's context menu was opened (cursor, view rect): its
    /// Constrain / Joint take the face under it as the first selection.
    /// `None` when the menu came from the browser.
    pub menu_at: Option<(Pos2, Rect)>,
}

impl AsmUi {
    /// A component is being dragged (its solves are not done yet).
    pub(super) fn dragging(&self) -> bool {
        self.drag.is_some()
    }
}

/// A part or subassembly edited in place (spec 3.10 §3.2).
#[derive(Clone, Debug)]
pub(super) struct InPlace {
    /// The top assembly it is edited in (the context drawn around it, the
    /// assembly cross-part references are made in).
    pub assembly: DocumentId,
    /// Its occurrence there and the path inside a subassembly.
    pub top: u32,
    pub sub: Vec<u32>,
    /// The edited part or subassembly.
    pub document: DocumentId,
    /// Its placement in the top assembly.
    pub place: Transform3,
    /// A part of a linked file: edited in its file's tab, away from the
    /// assembly.
    pub linked: Option<LinkedEdit>,
    /// The document Return goes back to: the top assembly, or the
    /// subassembly being edited in place that this was opened from.
    pub parent: DocumentId,
    /// That subassembly's own edit, restored on Return.
    pub outer: Option<Box<InPlace>>,
    /// The occurrence names from the top assembly down to it (the
    /// browser's path bar), taken when the edit starts.
    pub crumbs: Option<Vec<String>>,
}

/// The path and placement in the top assembly of what sits at `top`/`sub`
/// (placed `local`) inside the subassembly at `o_top`/`o_sub` (placed
/// `o_place` in the top assembly).
fn nest_in(
    o_top: u32,
    o_sub: &[u32],
    o_place: Transform3,
    top: u32,
    sub: &[u32],
    local: Transform3,
) -> (u32, Vec<u32>, Transform3) {
    let mut path = o_sub.to_vec();
    path.push(top);
    path.extend(sub);
    (o_top, path, o_place * local)
}

/// Where a linked part or subassembly edited in place sits: the top
/// assembly, its path there, its placement in the top assembly and in the
/// document it was opened from.
pub(super) struct LinkedAt {
    pub assembly: DocumentId,
    pub top: u32,
    pub sub: Vec<u32>,
    pub place: Transform3,
    pub local: Transform3,
}

/// Edit in place of a linked part file (spec 3.10 §3.2): the part's file is
/// the active tab, so the assembly around it is kept as copies taken at the
/// start.
#[derive(Clone, Debug)]
pub(super) struct LinkedEdit {
    /// The assembly's file and its name (for *Return*).
    pub assembly_path: String,
    pub assembly_name: String,
    /// The edited part's file.
    pub part_path: std::path::PathBuf,
    /// The other parts in the edited part's coordinates.
    pub context: Vec<(std::rc::Rc<crate::part::PartDocument>, Transform3)>,
    /// What each of them is in the assembly (aligned with `context`), for
    /// cross-part references made against them.
    pub leaves: Vec<LinkedLeaf>,
}

/// One other part of a linked part's Edit in place (spec 3.10 §3.3).
#[derive(Clone, Debug)]
pub(super) struct LinkedLeaf {
    /// Its occurrence path in the assembly.
    pub path: Vec<u32>,
    /// Its component in the assembly file's terms (the hover's key).
    pub component: DocRef,
    /// Its occurrence's name.
    pub name: String,
    /// Its triangles for picking (part coordinates).
    pub mesh: Arc<PickMesh>,
}

/// The other components while a part is edited in place: grey, see-through.
const CONTEXT_GREY: [f32; 3] = [0.62, 0.63, 0.66];
const CONTEXT_ALPHA: f32 = 0.22;

/// An adaptation of a part of this design file: its document and result.
pub(super) type AdaptedIn = (DocRef, crate::assembly::adapt::Adapted);

/// The tooltip of the Adaptive switch.
const FLEXIBLE_TIP: &str = "The subassembly's free components move in this assembly, held by its own relationships and by this assembly's; stored in this assembly only, so each placement can stand otherwise (Adaptive goes off)";

const ADAPTIVE_TIP: &str = "The part's adaptive sketches and features take their free sizes from this \
occurrence's relationships (right-click a sketch or feature of the part: Adaptive). One occurrence of a part \
can be adaptive";

/// The other component's face under the cursor: component, face and its
/// placement in the edited part's coordinates.
pub(super) type ContextHover = (DocRef, crate::kernel::FaceId, Transform3);

impl CadCraftApp {
    /// Forgets the assembly UI state of the document being left (selection,
    /// open command, picking meshes by `DocRef`), but keeps the linked part
    /// files: they are cached by path and file time, and dropping them made
    /// every switch to an assembly tab load and rebuild each linked part
    /// again inside one frame (the pause on changing tabs).
    pub(super) fn reset_asm_ui(&mut self) {
        self.fa = Default::default();
        let libs = std::mem::take(&mut self.asm.libs);
        // Edit in place of a linked part lives across its tab switch.
        let in_place = self.asm.in_place.take().filter(|ip| ip.linked.is_some());
        self.asm = AsmUi {
            libs,
            in_place,
            ..Default::default()
        };
    }

    /// Whether the active document is an assembly.
    pub(super) fn is_assembly(&self) -> bool {
        self.assembly().is_some()
    }

    /// The active assembly.
    pub(super) fn assembly(&self) -> Option<&AssemblyDocument> {
        match self.project.document(self.part_id).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => Some(a),
            _ => None,
        }
    }

    pub(super) fn assembly_mut(&mut self) -> Option<&mut AssemblyDocument> {
        match self.project.document_mut(self.part_id).map(|d| &mut d.data) {
            Some(DocumentData::Assembly(a)) => Some(a),
            _ => None,
        }
    }

    /// Changes the active assembly after an Undo checkpoint `label`
    /// (nothing happens without an assembly).
    pub(super) fn edit_assembly(&mut self, label: &str, f: impl FnOnce(&mut AssemblyDocument)) {
        if !self.is_assembly() {
            return;
        }
        self.checkpoint(label);
        if let Some(a) = self.assembly_mut() {
            f(a);
        }
        self.scene_dirty = true;
    }

    /// The picking triangles of a component (cached by body signature).
    pub(super) fn asm_mesh(&self, r: DocRef) -> Option<Arc<PickMesh>> {
        if crate::assembly::tree::assembly_of(&self.project, &self.linked(), r).is_some() {
            return self.subassembly_mesh(r);
        }
        let sig = self.with_part(r, |p| p.body_signature())?;
        if let Some((k, m)) = self.asm.meshes.borrow().get(&r)
            && *k == sig
        {
            return Some(m.clone());
        }
        let m = Arc::new(self.with_part(r, PickMesh::of)?);
        self.asm.meshes.borrow_mut().insert(r, (sig, m.clone()));
        Some(m)
    }

    /// The picking triangles of occurrence `o` in its own coordinates: its
    /// component's, or for a flexible subassembly its parts where they
    /// stand in this occurrence (cached by occurrence and places).
    pub(super) fn asm_occ_mesh(&self, o: &crate::document::Occurrence) -> Option<Arc<PickMesh>> {
        if !o.flexible {
            return self.asm_mesh(o.component);
        }
        let linked = self.linked();
        let Some(sub) = crate::assembly::tree::assembly_of(&self.project, &linked, o.component)
        else {
            return self.asm_mesh(o.component);
        };
        let leaves = crate::assembly::tree::leaves_in(&self.project, &linked, o, o.component, sub);
        let mut sig = serde_json::to_string(sub).unwrap_or_default();
        sig.push_str(&serde_json::to_string(&o.flex).unwrap_or_default());
        let mut parts = Vec::new();
        for l in &leaves {
            sig.push_str(
                &self
                    .with_part(l.component, |p| p.body_signature())
                    .unwrap_or_default(),
            );
            if let Some(m) = self.part_mesh(l.component) {
                parts.push((m, l.world));
            }
        }
        let key = (o.component, o.id);
        if let Some((k, m)) = self.asm.flex_meshes.borrow().get(&key)
            && *k == sig
        {
            return Some(m.clone());
        }
        let m = Arc::new(PickMesh::merged(parts.iter().map(|(m, t)| (&**m, *t))));
        self.asm
            .flex_meshes
            .borrow_mut()
            .insert(key, (sig, m.clone()));
        Some(m)
    }

    /// A subassembly's parts as one picking mesh in its own coordinates
    /// (spec 3.1a: it is picked and moved as a whole), cached by its
    /// content and its parts' bodies.
    fn subassembly_mesh(&self, r: DocRef) -> Option<Arc<PickMesh>> {
        let linked = self.linked();
        let sub = crate::assembly::tree::assembly_of(&self.project, &linked, r)?;
        let leaves = crate::assembly::tree::leaves(&self.project, &linked, r, sub);
        let mut sig = serde_json::to_string(sub).unwrap_or_default();
        let mut parts = Vec::new();
        for l in &leaves {
            let c = l.component;
            sig.push_str(
                &self
                    .with_part(c, |p| p.body_signature())
                    .unwrap_or_default(),
            );
            if let Some(m) = self.part_mesh(c) {
                parts.push((m, l.world));
            }
        }
        if let Some((k, m)) = self.asm.meshes.borrow().get(&r)
            && *k == sig
        {
            return Some(m.clone());
        }
        let m = Arc::new(PickMesh::merged(parts.iter().map(|(m, t)| (&**m, *t))));
        self.asm.meshes.borrow_mut().insert(r, (sig, m.clone()));
        Some(m)
    }

    /// A part's picking mesh (never a subassembly's: no recursion here).
    fn part_mesh(&self, r: DocRef) -> Option<Arc<PickMesh>> {
        if crate::assembly::tree::assembly_of(&self.project, &self.linked(), r).is_some() {
            return None;
        }
        self.asm_mesh(r)
    }

    /// The occurrence under the screen point and the model point hit.
    pub(super) fn asm_pick_pub(&self, pos: Pos2, rect: Rect) -> Option<(Hit, Point3)> {
        self.asm_pick(pos, rect)
    }

    fn asm_pick(&self, pos: Pos2, rect: Rect) -> Option<(Hit, Point3)> {
        let a = self.assembly()?;
        let (o, d) = self.camera.ray(pos, rect)?;
        let d = d.try_normalize(1e-12)?;
        let h = asm::pick_among(a, &o, &d, &|x| self.asm_occ_mesh(x), &|o| {
            self.asm_isolated(o.id)
        })?;
        Some((h, o + d * h.t))
    }

    /// Whether Isolate leaves occurrence `id` in the view.
    pub(super) fn asm_isolated(&self, id: u32) -> bool {
        self.asm.isolated.as_ref().is_none_or(|v| v.contains(&id))
    }

    /// Whether occurrence `o` is drawn (visible, not suppressed, not
    /// isolated away).
    pub(super) fn asm_shown(&self, o: &crate::document::Occurrence) -> bool {
        o.shown() && self.asm_isolated(o.id) && !(self.fa.active && self.is_frame_member(o.id))
    }

    /// The box of occurrence `id` in assembly coordinates.
    pub(super) fn asm_box(&self, id: u32) -> Option<(Point3, Point3)> {
        let o = self.assembly()?.find(id)?;
        let local = self.asm_occ_mesh(o)?.bbox?;
        Some(asm::occurrence_box(o, local))
    }

    // ---- documents ---------------------------------------------------------

    /// Makes document `id` of the project the active one (browser click,
    /// Open, Return).
    pub(super) fn activate_document(&mut self, id: DocumentId) {
        if id == self.part_id || self.project.document(id).is_none() {
            return;
        }
        // The part being built stays the active document (spec 0.19 §3.3).
        if self.refuse_while_building("Open document") {
            return;
        }
        self.leave_document();
        self.asm.tool = None;
        self.asm.drag = None;
        self.asm.sel.clear();
        self.asm.hover = None;
        self.asm.place = None;
        self.part_id = id;
        // Rebuilding what was saved is no change of the user's: `*` stays as it was.
        let was_saved = self.project_signature_now() == self.saved_sig;
        if let Some(DocumentData::Part(p)) = self.project.document_mut(id).map(|d| &mut d.data) {
            let _ = p.regenerate();
        }
        if was_saved {
            self.mark_saved();
        }
        self.selection = super::Selection::Body;
        self.editing = None;
        self.drw.reset();
        self.tab = if self.is_drawing() {
            super::ribbon::Tab::PlaceViews
        } else if self.is_assembly() {
            super::ribbon::Tab::Assemble
        } else {
            super::ribbon::Tab::Model
        };
        self.after_restore();
        self.asm_refresh_status();
        self.follow_patterns();
        self.follow_frames();
        // Bolted connections follow their holes and plates (spec 6.2 §4).
        self.bolts_follow(false);
        // Derived parts follow their sources (spec 3.10 §3.5, §3.6).
        self.make_follow();
        self.derive_follow();
        self.scene_dirty = true;
        self.fit_view();
    }

    /// Opens the component of occurrence `id` in a tab of its own (the
    /// assembly stays open in its tab).
    pub(super) fn open_component(&mut self, id: u32) {
        let Some((r, place)) = self
            .assembly()
            .and_then(|a| a.find(id))
            .map(|o| (o.component, o.transform))
        else {
            return;
        };
        // Spec 0.21 D5: the component is seen from where the assembly was looked at, in its
        // own coordinates (the occurrence's turn taken off), fitted.
        let (back, up) = self.camera.frame();
        let tab = self.active_tab;
        self.open_doc(r);
        if self.doc_opts.open_with_assembly_camera && self.active_tab != tab && !self.is_drawing() {
            let inv = place.inverse();
            self.camera.set_frame(inv * back, inv * up);
            self.fit_view();
        }
    }

    /// Opens component document `r` (a part or a subassembly) in a tab of
    /// its own; the assembly's tab stays.
    pub(super) fn open_doc(&mut self, r: DocRef) {
        // A linked part file opens in a tab of its own (Inventor: Open).
        if let Some(lib) = r.library {
            match self.library_path(lib) {
                Some(path) => self.open_path(&path),
                None => self.file_status = Some(Err("Open: the part file was not found".into())),
            }
            return;
        }
        // A document of this file: in a tab of its own too, the assembly
        // stays open in its tab (edits there show here, the project is shared).
        self.open_document_in_tab(r.document);
    }

    /// Opens the part of occurrence `id` with its feature `k` selected
    /// (browser, Modeling View).
    pub(super) fn open_component_feature(&mut self, id: u32, k: usize) {
        let local = self
            .assembly()
            .and_then(|a| a.find(id))
            .is_some_and(|o| o.component.library.is_none());
        self.open_component(id);
        if local && k < self.part().features.len() {
            self.selection = super::Selection::Feature(k);
        }
    }

    /// Zooms to the faces feature `fid` made on occurrence `id`.
    pub(super) fn find_feature_in_window(&mut self, id: u32, fid: &str) {
        let Some(o) = self.assembly().and_then(|a| a.find(id)).cloned() else {
            return;
        };
        let Some(mesh) = self.asm_occ_mesh(&o) else {
            return;
        };
        let faces: Vec<crate::kernel::FaceId> = self
            .with_part(o.component, |p| {
                p.body
                    .faces()
                    .filter(|(_, f)| {
                        f.name
                            .as_deref()
                            .is_some_and(|n| crate::document::feature_of_face(n) == fid)
                    })
                    .map(|(i, _)| i)
                    .collect()
            })
            .unwrap_or_default();
        let mut bb: Option<(Point3, Point3)> = None;
        for (f, tri) in mesh.triangles() {
            if !faces.contains(f) {
                continue;
            }
            for p in tri {
                let w = o.transform * p;
                bb = Some(match bb {
                    Some((lo, hi)) => (lo.inf(&w), hi.sup(&w)),
                    None => (w, w),
                });
            }
        }
        match bb {
            Some((lo, hi)) => self.camera.fit(lo, hi),
            None => {
                self.file_status = Some(Err(
                    "Find in Window: the feature has no faces on this component".into(),
                ))
            }
        }
    }

    /// The camera `view` seen in coordinates moved by `m` (rigid): the same
    /// picture of the same things, so Edit in place and Return do not jump
    /// (Inventor keeps the assembly's view).
    fn keep_view(&mut self, view: super::camera::OrbitCamera, m: Transform3) {
        self.camera = view.moved(&m);
    }

    /// Back to the assembly a component was opened from.
    pub(super) fn return_to_assembly(&mut self) {
        // "Edit: … in place" no longer holds.
        if self
            .file_status
            .as_ref()
            .is_some_and(|s| s.as_ref().is_ok_and(|t| t.starts_with("Edit: ")))
        {
            self.file_status = None;
        }
        let view = self.camera.clone();
        let place = self.in_place_now().map(|ip| ip.place);
        if let Some(le) = self.in_place_now().and_then(|ip| ip.linked.as_ref()) {
            let (back, part) = (le.assembly_path.clone(), le.part_path.clone());
            // The assembly shows the part as edited, saved or not.
            self.asm
                .libs
                .take_open(&part, std::rc::Rc::new(self.project.clone()));
            let outer = self.in_place_now().and_then(|ip| ip.outer.clone());
            let ip_place = place;
            self.asm.in_place = None;
            match self.tab_of_path(std::path::Path::new(&back)) {
                Some(k) => self.switch_tab(k),
                None => self.open_path(std::path::Path::new(&back)),
            }
            match (outer, ip_place) {
                // Back into the subassembly edited in place it was opened from.
                (Some(o), Some(m)) => {
                    self.keep_view(view, o.place.inverse() * m);
                    self.asm.came_from = Some(o.parent);
                    self.asm.in_place = Some(*o);
                }
                (None, Some(m)) => self.keep_view(view, m),
                _ => {}
            }
            // Bolted connections follow the edited part file's holes.
            if self.is_assembly() {
                self.bolts_follow(false);
            }
            self.scene_dirty = true;
            return;
        }
        // Back into a subassembly edited in place: its own edit again.
        if let Some(ip) = self.in_place_now().cloned()
            && let Some(outer) = ip.outer
        {
            self.asm.came_from = Some(ip.parent);
            self.activate_document(ip.parent);
            self.keep_view(view, outer.place.inverse() * ip.place);
            self.asm.came_from = Some(outer.parent);
            self.asm.in_place = Some(*outer);
            self.scene_dirty = true;
            return;
        }
        let was_tools = self.in_place_now().map(|ip| ip.document);
        self.asm.in_place = None;
        if let Some(a) = self.asm.came_from.take() {
            self.activate_document(a);
            if let Some(m) = place {
                self.keep_view(view, m);
            }
            // Back from the tools part: its new bodies cut what they reach.
            if let Some(d) = was_tools {
                self.asm_features_refresh(d);
            }
            // What was built on other components follows them.
            if self.is_assembly() {
                self.checkpoint("Update");
                if !self.context_follow() {
                    self.history.cancel();
                }
            }
        }
    }

    /// Return to Top (spec 3.10 §3.2): up level by level until no edit in
    /// place is left, so each level's own Return work (Update of cross-part
    /// references, bolted connections, a linked file's tab) is done.
    pub(super) fn return_to_top(&mut self) {
        for _ in 0..=crate::assembly::tree::MAX_DEPTH {
            if self.in_place_now().is_none() {
                break;
            }
            self.return_to_assembly();
        }
        if self.in_place_now().is_none() && self.asm.came_from.is_some() {
            self.return_to_assembly();
        }
    }

    /// How many levels Edit in place is below the top assembly (0: none).
    pub(super) fn in_place_depth(&self) -> usize {
        let mut n = 0;
        let mut at = self.in_place_now();
        while let Some(ip) = at {
            n += 1;
            at = ip.outer.as_deref();
        }
        n
    }

    /// The path of Edit in place for the browser's bar: the top assembly's
    /// name, then every occurrence down to the edited one (`Top › Bracket:2
    /// › Post:1`).
    pub(super) fn in_place_crumbs(&self) -> Vec<String> {
        let Some(ip) = self.in_place_now() else {
            return Vec::new();
        };
        let top_name = match &ip.linked {
            Some(le) => le.assembly_name.clone(),
            None => self
                .project
                .document(ip.assembly)
                .map_or_else(|| "Assembly".to_owned(), |d| d.name.clone()),
        };
        let mut path = vec![ip.top];
        path.extend(&ip.sub);
        if let Some(c) = &ip.crumbs {
            return std::iter::once(top_name).chain(c.iter().cloned()).collect();
        }
        crate::assembly::browser::crumbs(&top_name, &path, |_| None)
    }

    /// Goes back up until the edited level is crumb `i` of
    /// [`Self::in_place_crumbs`] (0: the top assembly).
    fn return_to_crumb(&mut self, i: usize) {
        for _ in 0..=crate::assembly::tree::MAX_DEPTH {
            let Some(ip) = self.in_place_now() else {
                break;
            };
            if ip.sub.len() < i {
                break;
            }
            self.return_to_assembly();
        }
    }

    /// The crumbs that are a level of Edit in place one can return to (the
    /// top assembly and every subassembly edited in place on the way).
    fn crumb_levels(&self) -> Vec<usize> {
        let mut v = vec![0];
        let mut at = self.in_place_now().and_then(|ip| ip.outer.as_deref());
        while let Some(ip) = at {
            v.push(ip.sub.len() + 1);
            at = ip.outer.as_deref();
        }
        v
    }

    /// The bar above the browser while a component is edited in place
    /// (spec 3.10 §3.2): Return (one level up), Return to Top, and the path
    /// from the top assembly, each level a link back to it. Also for a
    /// component opened from an assembly without Edit in place. `true` when
    /// it returned (the browser starts again next frame).
    pub(super) fn in_place_bar(&mut self, ui: &mut egui::Ui) -> bool {
        let k = super::theme::tokens();
        if self.in_place_now().is_none() {
            let Some(back) = self
                .asm
                .came_from
                .and_then(|id| self.project.document(id))
                .map(|d| d.name.clone())
            else {
                return false;
            };
            if ui
                .button(format!("Return to {back}"))
                .on_hover_text("Back to the assembly this was opened from")
                .clicked()
            {
                self.return_to_assembly();
                return true;
            }
            return false;
        }
        let crumbs = self.in_place_crumbs();
        let levels = self.crumb_levels();
        let depth = self.in_place_depth();
        let mut go: Option<usize> = None;
        let mut up = false;
        egui::Frame::new()
            .fill(k.raised)
            .stroke(egui::Stroke::new(1.0, k.accent))
            .corner_radius(4.0)
            .inner_margin(egui::Margin::same(4))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    let parent = crumbs
                        .len()
                        .checked_sub(2)
                        .and_then(|i| crumbs.get(levels.iter().copied().filter(|&l| l <= i).max()?))
                        .cloned()
                        .unwrap_or_default();
                    let r = menu_item(ui, Some(Icon::ReturnUp), "Return", true)
                        .on_hover_text(format!("Up one level, to {parent} (Ctrl+=, RU, Esc)"));
                    up = r.clicked();
                    if depth > 1
                        && menu_item(ui, Some(Icon::ReturnTop), "Return to Top", true)
                            .on_hover_text("Back to the top assembly (Ctrl+-, RTT)")
                            .clicked()
                    {
                        go = Some(0);
                    }
                    ui.label(RichText::new("Edit in place").color(k.text_weak).small());
                });
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let last = crumbs.len().saturating_sub(1);
                    for (i, c) in crumbs.iter().enumerate() {
                        if i > 0 {
                            ui.label(RichText::new("›").color(k.text_weak));
                        }
                        if i == last {
                            ui.label(RichText::new(c).strong().color(k.accent));
                        } else if levels.contains(&i) {
                            if ui.link(c).on_hover_text(format!("Return to {c}")).clicked() {
                                go = Some(i);
                            }
                        } else {
                            ui.label(RichText::new(c).color(k.text_weak));
                        }
                    }
                });
            });
        if up {
            self.return_to_assembly();
            return true;
        }
        match go {
            Some(0) => self.return_to_top(),
            Some(i) => self.return_to_crumb(i),
            None => return false,
        }
        true
    }

    /// Return and Return to Top as menu items while editing in place; `true`
    /// when one was chosen.
    pub(super) fn return_menu_items(&mut self, ui: &mut egui::Ui) -> bool {
        if self.in_place_now().is_none() {
            return false;
        }
        let up = menu_item(ui, Some(Icon::ReturnUp), "Return", true).clicked();
        let top = self.in_place_depth() > 1
            && menu_item(ui, Some(Icon::ReturnTop), "Return to Top", true).clicked();
        if up {
            self.return_to_assembly();
        } else if top {
            self.return_to_top();
        }
        if up || top {
            ui.close();
            return true;
        }
        ui.separator();
        false
    }

    /// Edit (double-click, right-click › Edit; spec 3.10 §3.2): the part at
    /// `sub` below occurrence `top` becomes the edited document, drawn where
    /// it lies with the rest of the assembly around it; *Return* comes back.
    /// A subassembly or a linked part file opens as with Open (in place for
    /// them comes later).
    pub(super) fn edit_in_place(&mut self, top: u32, sub: Vec<u32>) {
        let asm_id = self.part_id;
        let linked = self.linked();
        let Some(a) = self.assembly() else {
            return;
        };
        let Ok(n) = crate::assembly::tree::nested(&self.project, &linked, a, top, &sub) else {
            return;
        };
        let (r, name) = (n.component, n.name);
        let Some(local) = a.find(top).map(|t| t.transform * n.at) else {
            return;
        };
        // A subassembly edited in place: what is opened inside it is placed
        // in the top assembly through it.
        let outer = self
            .in_place_now()
            .filter(|ip| ip.linked.is_none() && ip.document == asm_id)
            .cloned();
        // The names down the path, after the subassembly's own.
        let mut crumbs = outer
            .as_ref()
            .and_then(|o| o.crumbs.clone())
            .unwrap_or_default();
        for k in 0..=sub.len() {
            let name = crate::assembly::tree::nested(&self.project, &linked, a, top, &sub[..k])
                .map_or_else(|_| "?".to_owned(), |n| n.name);
            // `nested` names a part inside a subassembly `Bracket:1/Post:2`.
            crumbs.push(name.rsplit('/').next().unwrap_or(&name).to_owned());
        }
        let (assembly, top, sub, place) = match &outer {
            Some(o) => {
                let (top, sub, place) = nest_in(o.top, &o.sub, o.place, top, &sub, local);
                (o.assembly, top, sub, place)
            }
            None => (asm_id, top, sub, local),
        };
        // A linked part or subassembly: edited in its file's tab, the rest
        // of the top assembly around it as copies.
        if let Some(lib) = r.library {
            let at = LinkedAt {
                assembly,
                top,
                sub,
                place,
                local,
            };
            self.edit_linked_in_place(lib, r.document, at, outer, name, crumbs);
            return;
        }
        let view = self.camera.clone();
        self.asm.came_from = Some(asm_id);
        self.activate_document(r.document);
        self.keep_view(view, local.inverse());
        self.asm.came_from = Some(asm_id);
        self.asm.in_place = Some(InPlace {
            assembly,
            top,
            sub,
            document: r.document,
            place,
            linked: None,
            parent: asm_id,
            outer: outer.map(Box::new),
            crumbs: Some(crumbs),
        });
        self.scene_dirty = true;
        self.file_status = Some(Ok(format!("Edit: {name} in place (Return goes back)")));
    }

    /// Edit in place of part `doc` of linked file `lib`: copies of the other
    /// parts are taken, then the part's file opens in its tab.
    fn edit_linked_in_place(
        &mut self,
        lib: crate::document::LibraryId,
        doc: DocumentId,
        at: LinkedAt,
        outer: Option<InPlace>,
        name: String,
        crumbs: Vec<String>,
    ) {
        let LinkedAt {
            assembly,
            top,
            sub,
            place,
            local,
        } = at;
        let Some(part_path) = self.library_path(lib) else {
            self.file_status = Some(Err("Edit: the file was not found".into()));
            return;
        };
        let linked = self.linked();
        let Some(a) =
            crate::assembly::tree::assembly_of(&self.project, &linked, DocRef::local(assembly))
        else {
            return;
        };
        let mut edited = vec![top];
        edited.extend(&sub);
        let inv = place.inverse();
        let mut parts: HashMap<DocRef, std::rc::Rc<crate::part::PartDocument>> = HashMap::new();
        let mut meshes: HashMap<DocRef, Arc<PickMesh>> = HashMap::new();
        let mut context = Vec::new();
        let mut leaves = Vec::new();
        for l in crate::assembly::tree::leaves(&self.project, &linked, DocRef::local(assembly), a) {
            // The edited part, or every part of the edited subassembly.
            if l.path.starts_with(&edited) {
                continue;
            }
            let p = match parts.get(&l.component) {
                Some(p) => p.clone(),
                None => match self.with_part(l.component, |p| std::rc::Rc::new(p.clone())) {
                    Some(p) => {
                        parts.insert(l.component, p.clone());
                        p
                    }
                    None => continue,
                },
            };
            let mesh = meshes
                .entry(l.component)
                .or_insert_with(|| Arc::new(PickMesh::of(&p)))
                .clone();
            leaves.push(LinkedLeaf {
                path: l.path.clone(),
                component: l.component,
                name: l.occurrence.name.clone(),
                mesh,
            });
            context.push((p, inv * l.world));
        }
        let le = LinkedEdit {
            assembly_path: self.file_path.clone(),
            assembly_name: self.document_title(),
            part_path: part_path.clone(),
            context,
            leaves,
        };
        let asm_id = self.part_id;
        let view = self.camera.clone();
        self.open_path(&part_path);
        if self.file_path.trim() != part_path.display().to_string()
            || self.project.document(doc).is_none()
        {
            return;
        }
        if self.part_id != doc {
            self.activate_document(doc);
        }
        self.keep_view(view, local.inverse());
        self.asm.in_place = Some(InPlace {
            assembly,
            top,
            sub,
            document: doc,
            place,
            linked: Some(le),
            parent: asm_id,
            outer: outer.map(Box::new),
            crumbs: Some(crumbs),
        });
        self.scene_dirty = true;
        self.file_status = Some(Ok(format!(
            "Edit: {name} in place, in its file {} (Return goes back)",
            part_path.display()
        )));
    }

    /// The in-place context while it holds: the edited part is the active
    /// document and came from that assembly (a linked part: its file is the
    /// active tab).
    pub(super) fn in_place_now(&self) -> Option<&InPlace> {
        if let Some(ip) = &self.asm.in_place
            && let Some(le) = &ip.linked
        {
            let here = std::path::Path::new(self.file_path.trim()) == le.part_path;
            return (here && ip.document == self.part_id).then_some(ip);
        }
        self.asm
            .in_place
            .as_ref()
            .filter(|ip| ip.document == self.part_id && self.asm.came_from == Some(ip.parent))
    }

    /// A planar face of another component under the cursor while a part of
    /// this design file is edited in place (spec 3.10 §3.3): its distance
    /// along the (unit) eye ray and the cross-part reference a sketch on it
    /// makes.
    pub(super) fn context_face_under(
        &self,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(f64, crate::part::context::ContextRef, ContextHover)> {
        use crate::part::context::{ContextRef, ContextSource};
        let ip = self.in_place_now()?;
        let (o, d) = self.camera.ray(pos, rect)?;
        let d = d.normalize();
        if let Some(le) = &ip.linked {
            return linked_face_under(ip, le, o, d);
        }
        let linked = self.linked();
        let asm = DocRef::local(ip.assembly);
        let a = crate::assembly::tree::assembly_of(&self.project, &linked, asm)?;
        let mut edited = vec![ip.top];
        edited.extend(&ip.sub);
        let inv = ip.place.inverse();
        let mut best: Option<(f64, Vec<u32>, String, Point3, ContextHover)> = None;
        for l in crate::assembly::tree::leaves(&self.project, &linked, asm, a) {
            if l.path == edited || !l.occurrence.pickable() {
                continue;
            }
            // The leaf's frame seen from the edited part (rigid: same t).
            let to_leaf = (inv * l.world).inverse();
            let (lo, ld) = (to_leaf * o, to_leaf * d);
            let Some((f, t)) = self.asm_mesh(l.component).and_then(|m| m.hit(&lo, &ld)) else {
                continue;
            };
            if best.as_ref().is_some_and(|b| b.0 <= t) {
                continue;
            }
            let name = self
                .with_part(l.component, |p| {
                    p.body.face_plane(f)?;
                    p.body.face(f)?.name.clone()
                })
                .flatten();
            if let Some(name) = name {
                let hover = (l.component, f, inv * l.world);
                best = Some((t, l.path.clone(), name, lo + ld * t, hover));
            }
        }
        let (t, path, face, q, hover) = best?;
        // A part that builds on this one already: a loop (never settles).
        if crate::assembly::context::would_loop(&self.project, &linked, ip.assembly, &edited, &path)
        {
            return None;
        }
        let (&top, sub) = path.split_first()?;
        let label = crate::assembly::tree::nested(&self.project, &linked, a, top, sub)
            .map_or_else(|_| "?".to_owned(), |n| n.name);
        let source = ContextSource {
            vertex: None,
            assembly: ip.assembly,
            target: edited,
            path,
            face,
            edge: None,
            hint: [q.x, q.y, q.z],
            label: format!("{label} face"),
        };
        let geom = crate::assembly::context::current(&self.project, &linked, a, &source).ok()?;
        Some((
            t,
            ContextRef {
                id: String::new(),
                source,
                geom,
            },
            hover,
        ))
    }

    /// An edge of another component under the cursor while a part of this
    /// design file is edited in place (Project Geometry, spec 3.10 §3.3):
    /// the cross-part reference projecting it makes, and the edge's points
    /// in the edited part's coordinates. Edges behind a face (the part's
    /// own or another component's) are skipped; only straight and circular
    /// edges.
    pub(super) fn context_edge_under(
        &self,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(crate::part::context::ContextRef, Vec<Point3>)> {
        use crate::part::context::{ContextRef, ContextSource};
        let ip = self.in_place_now()?;
        let (o, d) = self.camera.ray(pos, rect)?;
        let d = d.try_normalize(1e-12)?;
        if let Some(le) = &ip.linked {
            return self.linked_edge_under(ip, le, pos, rect, o, d);
        }
        let linked = self.linked();
        let asm = DocRef::local(ip.assembly);
        let a = crate::assembly::tree::assembly_of(&self.project, &linked, asm)?;
        let mut edited = vec![ip.top];
        edited.extend(&ip.sub);
        let inv = ip.place.inverse();
        let leaves: Vec<_> = crate::assembly::tree::leaves(&self.project, &linked, asm, a)
            .into_iter()
            .filter(|l| l.path != edited && l.occurrence.pickable())
            .collect();
        // The nearest face along the ray: the part's own or another's.
        let mut front = self.picker().pick(&o, &d).map(|(_, t)| t);
        for l in &leaves {
            let to_leaf = (inv * l.world).inverse();
            if let Some((_, t)) = self
                .asm_mesh(l.component)
                .and_then(|m| m.hit(&(to_leaf * o), &(to_leaf * d)))
                && front.is_none_or(|f| t < f)
            {
                front = Some(t);
            }
        }
        // (screen distance, path, edge ref, points in the part's frame)
        let mut best: Option<(f32, Vec<u32>, crate::part::EdgeRef, Vec<Point3>)> = None;
        for l in &leaves {
            let t = inv * l.world;
            let found = self.with_part(l.component, |p| {
                self.edge_near(p, &t, pos, rect, o, d, front)
            });
            if let Some(Some((dist, r, pts))) = found
                && best.as_ref().is_none_or(|b| dist < b.0)
            {
                best = Some((dist, l.path.clone(), r, pts));
            }
        }
        let (_, path, edge, pts) = best?;
        if crate::assembly::context::would_loop(&self.project, &linked, ip.assembly, &edited, &path)
        {
            return None;
        }
        let (&top, sub) = path.split_first()?;
        let label = crate::assembly::tree::nested(&self.project, &linked, a, top, sub)
            .map_or_else(|_| "?".to_owned(), |n| n.name);
        let source = ContextSource {
            vertex: None,
            assembly: ip.assembly,
            target: edited,
            path,
            face: edge.faces[0].clone(),
            hint: edge.hint,
            edge: Some(edge),
            label: format!("{label} edge"),
        };
        let geom = crate::assembly::context::current(&self.project, &linked, a, &source).ok()?;
        Some((
            ContextRef {
                id: String::new(),
                source,
                geom,
            },
            pts,
        ))
    }

    /// The vertex of another component under the cursor while editing in
    /// place, as a reference, and its point in the edited part's frame.
    pub(super) fn context_vertex_under(
        &self,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(crate::part::context::ContextRef, Point3)> {
        use crate::part::context::{ContextRef, ContextSource};
        if !self.cat_on(crate::command::selection::Category::Vertex) {
            return None;
        }
        let ip = self.in_place_now()?;
        if ip.linked.is_some() {
            return None;
        }
        let linked = self.linked();
        let asm = DocRef::local(ip.assembly);
        let a = crate::assembly::tree::assembly_of(&self.project, &linked, asm)?;
        let mut edited = vec![ip.top];
        edited.extend(&ip.sub);
        let inv = ip.place.inverse();
        let leaves: Vec<_> = crate::assembly::tree::leaves(&self.project, &linked, asm, a)
            .into_iter()
            .filter(|l| l.path != edited && l.occurrence.pickable())
            .collect();
        // Seen along the ray through its own pixel, past the part's faces
        // and every other component's.
        let visible = |p: &Point3, s: Pos2| {
            let Some((o, d)) = self.camera.ray(s, rect) else {
                return false;
            };
            let Some(d) = d.try_normalize(1e-12) else {
                return false;
            };
            let t = (p - o).dot(&d);
            let limit = t - 0.01 * t.abs().max(1.0);
            if self.picker().pick(&o, &d).is_some_and(|(_, f)| f < limit) {
                return false;
            }
            !leaves.iter().any(|l| {
                let to_leaf = (inv * l.world).inverse();
                self.asm_mesh(l.component)
                    .and_then(|m| m.hit(&(to_leaf * o), &(to_leaf * d)))
                    .is_some_and(|(_, f)| f < limit)
            })
        };
        let mut best: Option<(f32, Vec<u32>, String, Point3)> = None;
        for l in &leaves {
            let t = inv * l.world;
            self.with_part(l.component, |p| {
                for (_, v) in p.body.vertices() {
                    let Some(name) = &v.name else {
                        continue;
                    };
                    let q = t * v.point;
                    let Some(s) = self.camera.project(&q, rect) else {
                        continue;
                    };
                    let dist = s.distance(pos);
                    if dist <= 8.0 && best.as_ref().is_none_or(|b| dist < b.0) && visible(&q, s) {
                        best = Some((dist, l.path.clone(), name.clone(), q));
                    }
                }
            });
        }
        let (_, path, name, point) = best?;
        if crate::assembly::context::would_loop(&self.project, &linked, ip.assembly, &edited, &path)
        {
            return None;
        }
        let (&top, sub) = path.split_first()?;
        let label = crate::assembly::tree::nested(&self.project, &linked, a, top, sub)
            .map_or_else(|_| "?".to_owned(), |n| n.name);
        let source = ContextSource {
            vertex: Some(name.clone()),
            assembly: ip.assembly,
            target: edited,
            path,
            face: name,
            edge: None,
            hint: [point.x, point.y, point.z],
            label: format!("{label} vertex"),
        };
        let geom = crate::assembly::context::current(&self.project, &linked, a, &source).ok()?;
        Some((
            ContextRef {
                id: String::new(),
                source,
                geom,
            },
            point,
        ))
    }

    /// The sketch plane under the cursor: the edited part's own (faces,
    /// work and origin planes), or a face of another component in front of
    /// them while editing in place — then `PlaneRef::Context("")`, and the
    /// reference waits in `pending_context` for the click.
    pub(super) fn sketch_plane_under(
        &mut self,
        pos: Pos2,
        rect: Rect,
        click: bool,
    ) -> Option<PlaneRef> {
        let own = self.plane_under_pub(pos, rect);
        let ctx = self.context_face_under(pos, rect);
        let own_t = self.camera.ray(pos, rect).and_then(|(o, d)| {
            let d = d.normalize();
            self.face_hit(&o, &d).map(|(_, t)| t)
        });
        self.asm.context_hover = None;
        match ctx {
            // A face of another component beats the part's own planes (faces beat origin
            // planes, which fill the view); only a nearer face of the part goes first.
            Some((t, c, hover)) if own_t.is_none_or(|o| t < o) => {
                self.asm.context_hover = Some(hover);
                if click {
                    self.asm.pending_context = Some(c);
                }
                Some(PlaneRef::Context(String::new()))
            }
            _ => own,
        }
    }

    /// The prehighlighted face of another component (see
    /// [`Self::sketch_plane_under`]) as triangles in the edited part's
    /// coordinates.
    pub(super) fn context_hover_mesh(&self) -> Option<crate::kernel::TriangleMesh> {
        self.context_mesh(self.asm.context_hover?)
    }

    /// The face of another component `hover` as triangles in the edited
    /// part's coordinates.
    pub(super) fn context_mesh(&self, hover: ContextHover) -> Option<crate::kernel::TriangleMesh> {
        let (comp, f, t) = hover;
        let mut mesh = self
            .with_context_part(comp, |p| {
                p.body
                    .face_mesh(f, &crate::kernel::TessellationOptions::default())
                    .ok()
            })
            .flatten()?;
        for q in &mut mesh.positions {
            *q = t * *q;
        }
        for n in &mut mesh.normals {
            *n = t * *n;
        }
        Some(mesh)
    }

    /// A face of another component in front of the part's own faces under
    /// the cursor, for an extent (Extrude / Revolve *To*, spec 3.10 §3.3).
    pub(super) fn context_target_under(
        &self,
        pos: Pos2,
        rect: Rect,
    ) -> Option<(crate::part::context::ContextRef, ContextHover)> {
        let (t, c, hover) = self.context_face_under(pos, rect)?;
        let own = self.camera.ray(pos, rect).and_then(|(o, d)| {
            let d = d.normalize();
            self.face_hit(&o, &d).map(|(_, t)| t)
        });
        own.is_none_or(|o| t < o).then_some((c, hover))
    }

    /// The edges of the face of another component `hover`, sampled, in the
    /// edited part's coordinates (Project Geometry's highlight).
    pub(super) fn context_face_edges(&self, hover: ContextHover) -> Vec<Vec<Point3>> {
        let (doc, f, t) = hover;
        let opts = crate::kernel::TessellationOptions::default();
        self.with_context_part(doc, |p| {
            crate::part::select::edges_of_face(&p.body, f)
                .into_iter()
                .filter_map(|e| p.body.sample_edge(e, &opts).ok())
                .map(|pts| pts.iter().map(|q| t * q).collect())
                .collect()
        })
        .unwrap_or_default()
    }

    /// Every edge of the face `face` names as a cross-part reference of its
    /// own, in the assembly edited in place (Project Geometry of a whole
    /// face, `assembly::context::face_outline`).
    pub(super) fn context_face_outline(
        &self,
        face: &crate::part::context::ContextSource,
    ) -> Result<Vec<crate::part::context::ContextRef>, String> {
        if let Some((p, m)) = self.linked_context_part(&face.path) {
            return crate::assembly::context::face_outline_of(&p, face, &m);
        }
        let linked = self.linked();
        let a = crate::assembly::tree::assembly_of(
            &self.project,
            &linked,
            DocRef::local(face.assembly),
        )
        .ok_or("the assembly is not open")?;
        crate::assembly::context::face_outline(&self.project, &linked, a, face)
    }

    /// While a linked part is edited in place: the copy of the other part at
    /// occurrence `path` and its placement in the edited part.
    fn linked_context_part(
        &self,
        path: &[u32],
    ) -> Option<(std::rc::Rc<crate::part::PartDocument>, Transform3)> {
        let le = self.in_place_now()?.linked.as_ref()?;
        let k = le.leaves.iter().position(|l| l.path == path)?;
        le.context.get(k).cloned()
    }

    /// [`Self::with_part`] for another component of the edit in place: the
    /// copy a linked part's edit took, else the part itself.
    fn with_context_part<R>(
        &self,
        doc: DocRef,
        f: impl FnOnce(&crate::part::PartDocument) -> R,
    ) -> Option<R> {
        if let Some(le) = self.in_place_now().and_then(|ip| ip.linked.as_ref()) {
            let k = le.leaves.iter().position(|l| l.component == doc)?;
            return le.context.get(k).map(|(p, _)| f(p));
        }
        self.with_part(doc, f)
    }

    /// [`Self::context_edge_under`] while a linked part is edited in its
    /// tab: the other parts are the copies taken at the start.
    fn linked_edge_under(
        &self,
        ip: &InPlace,
        le: &LinkedEdit,
        pos: Pos2,
        rect: Rect,
        o: Point3,
        d: crate::kernel::Vector3,
    ) -> Option<(crate::part::context::ContextRef, Vec<Point3>)> {
        use crate::part::context::{ContextRef, ContextSource};
        let mut front = self.picker().pick(&o, &d).map(|(_, t)| t);
        for (k, leaf) in le.leaves.iter().enumerate() {
            let to_leaf = le.context[k].1.inverse();
            if let Some((_, t)) = leaf.mesh.hit(&(to_leaf * o), &(to_leaf * d))
                && front.is_none_or(|f| t < f)
            {
                front = Some(t);
            }
        }
        let mut best: Option<(f32, usize, crate::part::EdgeRef, Vec<Point3>)> = None;
        for (k, (p, t)) in le.context.iter().enumerate() {
            if let Some((dist, r, pts)) = self.edge_near(p, t, pos, rect, o, d, front)
                && best.as_ref().is_none_or(|b| dist < b.0)
            {
                best = Some((dist, k, r, pts));
            }
        }
        let (_, k, edge, pts) = best?;
        let mut edited = vec![ip.top];
        edited.extend(&ip.sub);
        let source = ContextSource {
            vertex: None,
            assembly: ip.assembly,
            target: edited,
            path: le.leaves[k].path.clone(),
            face: edge.faces[0].clone(),
            hint: edge.hint,
            edge: Some(edge),
            label: format!("{} edge", le.leaves[k].name),
        };
        let geom = crate::assembly::context::geom_from(&le.context[k].0, &source, &le.context[k].1)
            .ok()?;
        Some((
            ContextRef {
                id: String::new(),
                source,
                geom,
            },
            pts,
        ))
    }

    /// The visible edge of part `p` (placed `t` in the edited part) nearest
    /// `pos` on screen within the pick radius, not behind `front` along the
    /// eye ray `o`, `d`: its screen distance, reference and points.
    #[allow(clippy::too_many_arguments)]
    fn edge_near(
        &self,
        p: &crate::part::PartDocument,
        t: &Transform3,
        pos: Pos2,
        rect: Rect,
        o: Point3,
        d: crate::kernel::Vector3,
        front: Option<f64>,
    ) -> Option<(f32, crate::part::EdgeRef, Vec<Point3>)> {
        let opts = crate::kernel::TessellationOptions::default();
        let mut mine: Option<(f32, crate::part::EdgeRef, Vec<Point3>)> = None;
        for e in p.body.visible_edges() {
            let Ok(pts) = p.body.sample_edge(e, &opts) else {
                continue;
            };
            let pts: Vec<Point3> = pts.iter().map(|q| t * q).collect();
            for w in pts.windows(2) {
                let (Some(sa), Some(sb)) = (
                    self.camera.project(&w[0], rect),
                    self.camera.project(&w[1], rect),
                ) else {
                    continue;
                };
                let ab = sb - sa;
                let k = ((pos - sa).dot(ab) / ab.length_sq().max(1e-6)).clamp(0.0, 1.0);
                let dist = (sa + ab * k).distance(pos);
                if dist > super::overlay::EDGE_PICK_PX || mine.as_ref().is_some_and(|m| m.0 <= dist)
                {
                    continue;
                }
                let q = super::closest_on_segment(&w[0], &w[1], &o, &d);
                let te = (q - o).dot(&d);
                if front.is_some_and(|f| f < te - 0.02 * te.abs().max(1.0)) {
                    continue;
                }
                if let Some(r) = crate::part::blend::edge_ref(&p.body, e) {
                    mine = Some((dist, r, pts.clone()));
                }
            }
        }
        mine
    }

    /// The loop of another component's face through edge `edge` (an edge
    /// reference), one cross-part reference per edge
    /// (`assembly::context::edge_loop`); `normal` is the sketch's.
    pub(super) fn context_edge_loop(
        &self,
        edge: &crate::part::context::ContextSource,
        normal: crate::kernel::Vector3,
    ) -> Result<Vec<crate::part::context::ContextRef>, String> {
        if let Some((p, m)) = self.linked_context_part(&edge.path) {
            return crate::assembly::context::edge_loop_of(&p, edge, Some(normal), &m);
        }
        let linked = self.linked();
        let a = crate::assembly::tree::assembly_of(
            &self.project,
            &linked,
            DocRef::local(edge.assembly),
        )
        .ok_or("the assembly is not open")?;
        crate::assembly::context::edge_loop(&self.project, &linked, a, edge, Some(normal))
    }

    /// A new sketch `i` on another component's face (Application Options ›
    /// Assembly): its loops projected (*Enable associative edge/loop
    /// projection*), and everything made a copy when *Cross-part geometry
    /// projection* is off. No Undo step (the sketch's).
    pub(super) fn sketch_on_other_component(&mut self, i: usize) {
        let source = match &self.part().sketches[i].placement.plane {
            PlaneRef::Context(id) => self.part().context_ref(id).map(|c| c.source.clone()),
            _ => None,
        };
        if self.in_place_opts.project_loops
            && let Some(face) = source
            && let Ok(edges) = self.context_face_outline(&face)
        {
            let _ = self.part_mut().project_context_edges(i, edges, false);
        }
        if !self.in_place_opts.associative {
            let _ = self.part_mut().copy_sketch_context(i);
        }
    }

    /// *Features are initially adaptive* (Application Options › Assembly):
    /// every feature added while a part is edited in place becomes adaptive.
    /// Called each frame; the ids seen are kept per edit.
    pub(super) fn in_place_features_adaptive(&mut self) {
        let Some(doc) = self.in_place_now().map(|ip| ip.document) else {
            self.asm.in_place_features = None;
            return;
        };
        if self.is_assembly() || self.is_drawing() {
            return;
        }
        let ids: Vec<String> = self
            .part()
            .features
            .iter()
            .map(|f| f.id().to_owned())
            .collect();
        let known = match &self.asm.in_place_features {
            Some((d, k)) if *d == doc => k.clone(),
            _ => {
                self.asm.in_place_features = Some((doc, ids));
                return;
            }
        };
        let new: Vec<String> = ids
            .iter()
            .filter(|id| !known.contains(id))
            .cloned()
            .collect();
        if new.is_empty() {
            return;
        }
        if self.in_place_opts.features_adaptive {
            for id in &new {
                self.part_mut().set_adaptive(id, true);
            }
        }
        self.asm.in_place_features = Some((doc, ids));
    }

    /// `plane` with a pending cross-part reference added to the active part
    /// (after the caller's Undo checkpoint).
    pub(super) fn take_context_plane(&mut self, plane: PlaneRef) -> PlaneRef {
        match (&plane, self.asm.pending_context.take()) {
            (PlaneRef::Context(id), Some(c)) if id.is_empty() => {
                PlaneRef::Context(self.part_mut().add_context(c))
            }
            _ => plane,
        }
    }

    /// Update of the cross-part references made in the active assembly
    /// (spec 3.10 §3.3): changed copies are written, their parts rebuilt
    /// and the constraints solved again, until nothing changes (at most
    /// `SETTLE_ROUNDS`, as `assembly::context::settle`). No Undo step (call
    /// it after the change's checkpoint); `true` when a part changed.
    /// Failures go to `context_error` and the status bar.
    pub(super) fn context_follow(&mut self) -> bool {
        use crate::assembly::context;
        if !self.is_assembly() {
            return false;
        }
        let linked = self.linked();
        let mut changed = false;
        self.asm.context_error = None;
        self.asm.context_stale.0 = f64::NEG_INFINITY;
        for _ in 0..context::SETTLE_ROUNDS {
            let r = context::update(&mut self.project, &linked, self.part_id);
            if !r.sick.is_empty() {
                self.asm.context_error = Some(format!("Update: {}", r.sick.join("; ")));
            }
            if r.changed.is_empty() {
                if let Some(e) = &self.asm.context_error {
                    self.file_status = Some(Err(e.clone()));
                }
                return changed;
            }
            changed = true;
            self.scene_dirty = true;
            // A linked part's copies may have changed (`linked_edits`).
            self.asm.libs.forget_linked();
            self.note_linked_bases();
            self.asm_solve_once(None);
        }
        let still = context::out_of_date(&self.project, &linked, self.part_id);
        let e = format!(
            "Update: the assembly does not settle ({})",
            still.join(", ")
        );
        self.file_status = Some(Err(e.clone()));
        self.asm.context_error = Some(e);
        changed
    }

    /// The Quick Access toolbar's Update button of an assembly: shown while
    /// a cross-part reference is out of date (its source changed, e.g. in
    /// its own tab), checked once a second. Click: Update.
    pub(super) fn context_update_button(&mut self, ui: &mut egui::Ui) {
        if !self.is_assembly() {
            return;
        }
        let now = ui.input(|i| i.time);
        if now - self.asm.context_stale.0 > 1.0 || now < self.asm.context_stale.0 {
            let linked = self.linked();
            self.asm.context_stale = (
                now,
                crate::assembly::context::out_of_date(&self.project, &linked, self.part_id),
            );
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_secs(1));
        }
        let stale = &self.asm.context_stale.1;
        if stale.is_empty() {
            return;
        }
        let tip = format!(
            "Out of date: {} changed since it was referenced. Update rebuilds the parts built on it",
            stale.join(", ")
        );
        if ui
            .button(
                egui::RichText::new("Update")
                    .color(ui.visuals().warn_fg_color)
                    .strong(),
            )
            .on_hover_text(tip)
            .clicked()
        {
            self.update_assembly();
        }
    }

    /// The other components around a part edited in place: see-through and
    /// grey, in the part's coordinates.
    pub(super) fn in_place_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(ip) = self.in_place_now() else {
            return;
        };
        let grey = |_: Option<&str>| super::material::FaceOver {
            look: None,
            tint: Some(CONTEXT_GREY),
        };
        if let Some(le) = &ip.linked {
            for (p, t) in &le.context {
                super::material::add_part_meshes_with(g, p, Some(t), Some(CONTEXT_ALPHA), &grey);
            }
            return;
        }
        let linked = self.linked();
        let Some(a) =
            crate::assembly::tree::assembly_of(&self.project, &linked, DocRef::local(ip.assembly))
        else {
            return;
        };
        let mut edited = vec![ip.top];
        edited.extend(&ip.sub);
        let inv = ip.place.inverse();
        for l in
            crate::assembly::tree::leaves(&self.project, &linked, DocRef::local(ip.assembly), a)
        {
            // The edited part, or every part of the edited subassembly.
            if l.path.starts_with(&edited) {
                continue;
            }
            let t = inv * l.world;
            self.with_part(l.component, |p| {
                super::material::add_part_meshes_with(g, p, Some(&t), Some(CONTEXT_ALPHA), &grey)
            });
        }
    }

    /// The box for Zoom All of the assembly.
    pub(super) fn assembly_box(&self) -> Option<(Point3, Point3)> {
        let a = self.assembly()?;
        // The components' visible sketch lines too (a frame's skeleton
        // sketch has no body).
        let lines = self.sketch_lines().into_iter().filter_map(|(_, _, v)| {
            let first = *v.first()?;
            Some(
                v.iter()
                    .fold((first, first), |(a, b), q| (a.inf(q), b.sup(q))),
            )
        });
        a.occurrences
            .iter()
            .filter(|o| self.asm_shown(o))
            .filter_map(|o| self.asm_box(o.id))
            .chain(lines)
            .reduce(|(a, b), (c, d)| (a.inf(&c), b.sup(&d)))
    }

    /// The assembly's keys (Inventor's defaults): P Place, C Constrain,
    /// V Free Move, G Free Rotate, J Joint, M Measure, Ctrl+C / Ctrl+V copy and paste
    /// components.
    pub(super) fn assembly_keys(&mut self, ctx: &egui::Context, letter: bool) {
        let pressed = |k: egui::Key| ctx.input(|i| i.key_pressed(k));
        let cmd = ctx.input(|i| i.modifiers.command);
        if letter && !cmd {
            for (k, a) in [
                (egui::Key::P, Action::AsmPlace),
                (egui::Key::C, Action::AsmConstrain),
                (egui::Key::V, Action::AsmFreeMove),
                (egui::Key::G, Action::AsmFreeRotate),
                (egui::Key::J, Action::AsmJoint),
                (egui::Key::M, Action::App(super::commands::AppCmd::Measure)),
            ] {
                if pressed(k) {
                    self.apply(a);
                }
            }
        }
        let (copy, paste) = ctx.input(|i| {
            let ev = |f: fn(&egui::Event) -> bool| i.events.iter().any(f);
            (
                ev(|e| matches!(e, egui::Event::Copy))
                    || (i.modifiers.command && i.key_pressed(egui::Key::C)),
                ev(|e| matches!(e, egui::Event::Paste(_)))
                    || (i.modifiers.command && i.key_pressed(egui::Key::V)),
            )
        });
        if copy {
            self.copy_occurrences();
            // Something in the system clipboard, so Ctrl+V arrives as a paste.
            ctx.copy_text("3DCadCraft components".into());
        }
        if paste {
            self.paste_occurrences();
        }
    }

    /// Ctrl+C: the selected components.
    pub(super) fn copy_occurrences(&mut self) {
        let Some(a) = self.assembly() else {
            return;
        };
        let list: Vec<(DocRef, Transform3, String)> = self
            .asm
            .sel
            .iter()
            .filter_map(|id| a.find(*id))
            .map(|o| {
                let base = o
                    .name
                    .rsplit_once(':')
                    .filter(|(_, k)| k.parse::<u32>().is_ok())
                    .map_or(o.name.as_str(), |(b, _)| b)
                    .to_owned();
                (o.component, o.transform, base)
            })
            .collect();
        if list.is_empty() {
            return;
        }
        self.file_status = Some(Ok(format!(
            "Copied {} component(s): Ctrl+V pastes",
            list.len()
        )));
        self.asm.clipboard = list;
    }

    /// Ctrl+V: one copied component hangs on the cursor as in Place (same
    /// orientation); several are pasted at once beside the originals.
    pub(super) fn paste_occurrences(&mut self) {
        let list = self.asm.clipboard.clone();
        match list.as_slice() {
            [] => {}
            [(r, t, base)] => {
                self.asm.place = None;
                self.cons.draft = None;
                self.asm.place_name = base.clone();
                self.asm.place_turn = Some(Transform3::from_parts(
                    nalgebra::Translation3::identity(),
                    t.rotation,
                ));
                self.asm.tool = Some(AsmTool::Place(*r));
            }
            many => {
                // Beside the copied ones: shifted by their width along X.
                let boxes: Vec<(Point3, Point3)> = many
                    .iter()
                    .filter_map(|(r, t, _)| {
                        let local = self.asm_mesh(*r)?.bbox?;
                        let o = crate::document::Occurrence::new("", *r, *t);
                        Some(asm::occurrence_box(&o, local))
                    })
                    .collect();
                let dx = boxes
                    .iter()
                    .copied()
                    .reduce(|(a, b), (c, d)| (a.inf(&c), b.sup(&d)))
                    .map_or(10.0, |(lo, hi)| (hi.x - lo.x) * 1.2 + 5.0);
                let mut new = Vec::new();
                self.edit_assembly("Paste", |a| {
                    for (r, t, base) in &many.to_vec() {
                        let t = Transform3::translation(dx, 0.0, 0.0) * t;
                        new.push(a.place(*r, base, t, false));
                    }
                });
                self.asm.sel = new;
            }
        }
    }

    // ---- commands ------------------------------------------------------------

    /// Runs an Assemble command.
    pub(super) fn asm_apply(&mut self, action: Action) {
        match action {
            Action::AsmPlace => {
                self.asm.tool = None;
                self.open_place_dialog();
            }
            Action::AsmFreeMove => {
                self.asm.tool =
                    (self.asm.tool != Some(AsmTool::FreeMove)).then_some(AsmTool::FreeMove);
            }
            Action::AsmFreeRotate => {
                let target = (self.asm.sel.len() == 1).then(|| self.asm.sel[0]);
                self.asm.tool = match self.asm.tool {
                    Some(AsmTool::FreeRotate(_)) => None,
                    _ => Some(AsmTool::FreeRotate(target)),
                };
            }
            Action::AsmConstrain => self.start_constrain(),
            Action::AsmAssemble => self.start_assemble(),
            Action::AsmShowRel => self.show_relationships(),
            Action::AsmShowSick => self.show_sick_relationships(),
            Action::AsmHideRel => self.hide_relationships(),
            Action::AsmShowCons => self.toggle_glyphs(false),
            Action::AsmShowJoints => self.toggle_glyphs(true),
            Action::AsmDof => self.cons.glyphs.dof = !self.cons.glyphs.dof,
            Action::AsmUpdate => self.update_assembly(),
            Action::AsmJoint => self.start_joint(),
            Action::AsmBom => self.open_bom(),
            Action::AsmRecognize => self.open_recognize(),
            Action::AsmGround => {
                let ids = self.asm.sel.clone();
                if ids.is_empty() {
                    self.file_status = Some(Err("Grounded: select components first".into()));
                    return;
                }
                self.toggle_ground(&ids);
            }
            _ => {}
        }
    }

    /// Assemble › Update: every linked part file read again, the
    /// constraints solved (one Undo step when something moved).
    pub(super) fn update_assembly(&mut self) {
        self.asm.libs = Default::default();
        if !self.is_assembly() {
            return;
        }
        self.checkpoint("Update");
        self.asm_solve(None);
        self.scene_dirty = true;
        if let Some(e) = self.asm.context_error.clone() {
            self.file_status = Some(Err(e));
            return;
        }
        let sick = self.cons.last.sick.len();
        self.file_status = Some(if sick == 0 {
            Ok("Update: the part files were read again and the constraints solved".into())
        } else {
            Err(format!(
                "Update: {sick} constraint(s) lost their geometry (red in Relationships)"
            ))
        });
    }

    /// The Assemble command that is open (the ribbon shows it pressed).
    pub(super) fn asm_tool_action(&self) -> Option<Action> {
        self.asm.tool.map(AsmTool::action)
    }

    /// Grounds the occurrences `ids`, or frees them when all are grounded.
    fn toggle_ground(&mut self, ids: &[u32]) {
        let all = self
            .assembly()
            .is_some_and(|a| ids.iter().all(|&i| a.find(i).is_some_and(|o| o.grounded)));
        self.edit_assembly("Grounded", |a| {
            for &i in ids {
                if let Some(o) = a.find_mut(i) {
                    o.grounded = !all;
                }
            }
        });
    }

    pub(super) fn toggle_visible(&mut self, ids: &[u32]) {
        self.toggle_flag(ids, "Visibility", |o| &mut o.visible);
    }

    /// Turns the flag `field` of the occurrences `ids` off when it is on
    /// for all of them, else on for all (one Undo step `label`).
    /// Whether occurrence `id` of the active assembly places a subassembly.
    pub(super) fn places_subassembly(&self, id: u32) -> bool {
        let Some(o) = self.assembly().and_then(|a| a.find(id)) else {
            return false;
        };
        let linked = self.linked();
        crate::assembly::tree::assembly_of(&self.project, &linked, o.component).is_some()
    }

    /// Flexible on / off for subassembly occurrence `id` (spec 3.1a S5):
    /// on lets its free components move here (and turns Adaptive off, as
    /// Inventor does); off puts them back where the subassembly has them.
    pub(super) fn toggle_flexible(&mut self, id: u32) {
        let Some(o) = self.assembly().and_then(|a| a.find(id)).cloned() else {
            return;
        };
        self.edit_assembly("Flexible", |a| {
            if let Some(x) = a.find_mut(id) {
                x.flexible = !o.flexible;
                x.adaptive = false;
                if o.flexible {
                    x.flex.clear();
                }
            }
        });
        self.asm_solve(None);
    }

    /// Adaptive on / off for occurrence `id` (spec 3.10 §3.4): on makes the
    /// other occurrences of its part plain (one adaptive occurrence per
    /// part), and the assembly is solved again so the part adapts.
    pub(super) fn toggle_adaptive(&mut self, id: u32) {
        let Some(o) = self.assembly().and_then(|a| a.find(id)).cloned() else {
            return;
        };
        self.edit_assembly("Adaptive", |a| {
            for x in &mut a.occurrences {
                if x.id == id {
                    x.adaptive = !o.adaptive;
                } else if x.component == o.component {
                    x.adaptive = false;
                }
            }
        });
        if !o.adaptive {
            self.asm_solve(None);
        }
    }

    /// Adaptivity on a copy `a` of the active assembly whose rigid solve
    /// does not hold: the first adaptive occurrence of a part of this
    /// design file whose sizes can meet the relationships, with the part's
    /// new state and the solve. `Err`: why none could.
    pub(super) fn adapt_copy(
        &self,
        a: &crate::document::AssemblyDocument,
    ) -> Result<Option<AdaptedIn>, String> {
        let mut why = None;
        for o in a.occurrences.iter().filter(|o| o.adaptive && !o.suppressed) {
            // A part of this file or of a linked part file (only that file's
            // own parts: one linked level).
            if o.component
                .library
                .is_some_and(|l| self.project.library(l).is_none())
            {
                continue;
            }
            let Some(base) = self.with_part(o.component, Clone::clone) else {
                continue;
            };
            let local = |r: &crate::assembly::GeomRef| self.asm_local_in(a, r);
            match crate::assembly::adapt::adapt(a, o.id, &base, &local) {
                Ok(Some(r)) => return Ok(Some((o.component, r))),
                Ok(None) => {}
                Err(e) => why = Some(format!("{}: {e}", o.name)),
            }
        }
        // Adaptive parts inside subassemblies (spec 3.10 §3.4).
        for (target, doc, name) in self.nested_adaptive(a) {
            let Some(DocumentData::Part(base)) = self.project.document(doc).map(|d| &d.data) else {
                continue;
            };
            let local = |r: &crate::assembly::GeomRef| self.asm_local_in(a, r);
            match crate::assembly::adapt::adapt_nested(a, &target, base, &local, None) {
                Ok(Some(r)) => return Ok(Some((DocRef::local(doc), r))),
                Ok(None) => {}
                Err(e) => why = Some(format!("{name}: {e}")),
            }
        }
        why.map_or(Ok(None), Err)
    }

    /// The adaptive parts of this design file inside the subassemblies of
    /// `a`: where they are, their document and name.
    pub(super) fn nested_adaptive(
        &self,
        a: &crate::document::AssemblyDocument,
    ) -> Vec<(crate::assembly::adapt::Target, DocumentId, String)> {
        let linked = self.linked();
        crate::assembly::tree::leaves(&self.project, &linked, DocRef::local(self.part_id), a)
            .into_iter()
            .filter(|l| l.path.len() > 1 && l.occurrence.adaptive && l.component.library.is_none())
            .filter_map(|l| {
                let top = a.find(l.path[0])?;
                let target = crate::assembly::adapt::Target {
                    top: l.path[0],
                    sub: l.path[1..].to_vec(),
                    at: top.transform.inverse() * l.world,
                };
                Some((target, l.component.document, l.occurrence.name.clone()))
            })
            .collect()
    }

    /// Writes an adaptation found by [`Self::adapt_copy`] (after the
    /// caller's checkpoint): the part's new state and the placements.
    pub(super) fn adapt_write(&mut self, a: &mut crate::document::AssemblyDocument, r: AdaptedIn) {
        let (doc, ad) = r;
        match doc.library {
            // A part of a linked file: an edit of that file, saved with this one.
            Some(lib) => self.edit_linked_part(lib, doc.document, ad.part),
            None => {
                if let Some(DocumentData::Part(p)) =
                    self.project.document_mut(doc.document).map(|d| &mut d.data)
                {
                    *p = ad.part;
                }
            }
        }
        crate::assembly::flexible::apply(&ad.solved, a);
        self.cons.last = ad.solved;
        self.scene_dirty = true;
    }

    pub(super) fn toggle_flag(
        &mut self,
        ids: &[u32],
        label: &str,
        field: fn(&mut crate::document::Occurrence) -> &mut bool,
    ) {
        let all = self.assembly().is_some_and(|a| {
            ids.iter()
                .all(|&i| a.find(i).cloned().is_some_and(|mut o| *field(&mut o)))
        });
        self.edit_assembly(label, |a| {
            for &i in ids {
                if let Some(o) = a.find_mut(i) {
                    *field(o) = !all;
                }
            }
        });
        if label == "Suppress" {
            // Suppressed components leave the selection; the others' places
            // follow their relationships again.
            self.asm.sel.retain(|i| !ids.contains(i));
            self.asm_solve(None);
        }
    }

    /// Isolate: only `ids` stay in the view (and are picked) until Undo
    /// Isolate.
    pub(super) fn isolate(&mut self, ids: Option<Vec<u32>>) {
        self.asm.isolated = ids;
        if let Some(keep) = &self.asm.isolated {
            self.asm.sel.retain(|i| keep.contains(i));
        }
        self.asm.hover = None;
        self.scene_dirty = true;
        self.fit_view();
    }

    /// Hide Others: every occurrence but `ids` gets Visibility off.
    fn hide_others(&mut self, ids: &[u32]) {
        self.edit_assembly("Hide Others", |a| {
            for o in &mut a.occurrences {
                o.visible = ids.contains(&o.id);
            }
        });
    }

    /// Show All: Visibility on for every occurrence (Undo Isolate too).
    fn show_all(&mut self) {
        self.asm.isolated = None;
        self.edit_assembly("Show All", |a| {
            for o in &mut a.occurrences {
                o.visible = true;
            }
        });
    }

    /// Deletes the occurrences `ids` (Delete key, context menu).
    pub(super) fn delete_occurrences(&mut self, ids: &[u32]) {
        if self.reps_refuse_structure() {
            return;
        }
        if ids.is_empty() {
            return;
        }
        // Frame members go with their parts and end treatments.
        let (members, ids): (Vec<u32>, Vec<u32>) =
            ids.iter().partition(|&&o| self.is_top_frame_member(o));
        if !members.is_empty() {
            self.frame_delete_members(&members);
        }
        let ids = ids.as_slice();
        if ids.is_empty() {
            return;
        }
        // A pin's holes go with it (one Undo step with the Delete).
        let pins = self.assembly().is_some_and(|a| {
            ids.iter()
                .any(|o| crate::assembly::pin_holes::of(a, *o).is_some())
        });
        if pins {
            self.history.break_coalescing();
            self.checkpoint("Delete");
            if let Err(e) = self.pin_holes_remove(ids) {
                self.history.cancel();
                self.file_status = Some(Err(format!("Delete: the pin's holes: {e}")));
                return;
            }
        }
        self.edit_assembly("Delete", |a| {
            for &i in ids {
                a.remove(i);
            }
            a.frame_links.retain(|l| !ids.contains(&l.frame));
        });
        self.asm.sel.retain(|i| !ids.contains(i));
        self.asm.hover = None;
        if matches!(self.asm.tool, Some(AsmTool::FreeRotate(Some(i))) if ids.contains(&i)) {
            self.asm.tool = Some(AsmTool::FreeRotate(None));
        }
    }

    /// Places `doc` at `at` (its origin there, with the current turn).
    pub(super) fn place_at(&mut self, doc: DocRef, at: Point3, grounded_origin: bool) {
        let base = self.asm.place_name.clone();
        let turn = self.asm.place_turn.unwrap_or_else(Transform3::identity);
        let t = if grounded_origin {
            turn
        } else {
            Transform3::translation(at.x, at.y, at.z) * turn
        };
        let mut placed = 0;
        self.edit_assembly("Place", |a| {
            // The first component of an assembly is grounded (Inventor).
            let ground = grounded_origin || a.occurrences.is_empty();
            placed = a.place(doc, &base, t, ground);
        });
        self.asm.sel = vec![placed];
        if grounded_origin {
            self.asm.tool = None;
        }
    }

    /// Where a click places a component: on the component under the
    /// cursor, else on the assembly's XY plane.
    pub(super) fn place_point(&self, pos: Pos2, rect: Rect) -> Option<Point3> {
        if let Some((_, p)) = self.asm_pick(pos, rect) {
            return Some(p);
        }
        self.camera.ray_plane(pos, rect, &Plane::xy())
    }

    // ---- view ------------------------------------------------------------------

    /// The scene of the assembly: each visible occurrence in its part's
    /// appearances, selected ones tinted blue, the one under the cursor
    /// green.
    /// Where occurrence `o` is drawn (the Constrain preview and Motion move components before
    /// OK) and how see-through: disabled faint, Transparent (or showing an interference, or a
    /// source of Pattern at Placements while places are picked) half.
    pub(super) fn occurrence_place_alpha(
        &self,
        o: &crate::document::Occurrence,
    ) -> (Transform3, Option<f32>) {
        let place = self
            .cons
            .preview
            .as_ref()
            .and_then(|p| p.get(&o.id).copied())
            .or_else(|| self.motion.display.get(&o.id).copied())
            .unwrap_or(o.transform);
        let overlap = self
            .asm
            .interference
            .report
            .as_ref()
            .is_some_and(|r| r.found.iter().any(|i| i.a == o.id || i.b == o.id));
        // Pattern at Placements: its sources see-through while places are picked.
        let alpha = if !o.enabled {
            Some(0.15)
        } else if o.transparent || overlap || self.pattern_see_through().contains(&o.id) {
            Some(0.35)
        } else {
            None
        };
        (place, alpha)
    }

    pub(super) fn assembly_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(a) = self.assembly() else {
            return;
        };
        let looks = {
            let _t = super::frame_trace::span("asm looks");
            self.asm_scene_looks()
        };
        let base = self.asm_scene_base_key(&looks);
        // An opaque occurrence's prehighlight is the overlay's (`asm_hover_overlay`).
        let with_hover = self.asm_hover_in_overlay().is_none();
        let mut used = HashMap::new();
        let mut threads = Vec::new();
        for o in a.occurrences.iter().filter(|o| self.asm_shown(o)) {
            let (place, alpha) = self.occurrence_place_alpha(o);
            g.tints_show_through = self.colors.enhanced;
            {
                // Kept per occurrence: a hover or a selection change packs only the occurrences
                // it touches again (a board of 465 occurrences took 1-3 s for every hover).
                let _t = super::frame_trace::span("occurrence meshes");
                let key = self.occurrence_scene_key(base, o, &place, alpha, with_hover);
                let kept = key.and_then(|k| ASM_SCENE.with(|c| c.borrow().get(&k).cloned()));
                let own = kept.unwrap_or_else(|| {
                    let _t = super::frame_trace::span("occurrence packed");
                    let mut own = super::renderer::SceneGeometry::default();
                    own.tints_show_through = g.tints_show_through;
                    self.add_occurrence_mesh(&mut own, o, &place, alpha, &looks, with_hover, false);
                    std::rc::Rc::new(own)
                });
                g.append(&own);
                if let Some(k) = key {
                    used.insert(k, own);
                }
            }
            g.tints_show_through = false;
            if self.thread_texture && o.enabled {
                let _t = super::frame_trace::span("occurrence threads");
                self.occurrence_threads(o, &place, &mut threads);
            }
        }
        // Only what this scene used stays.
        ASM_SCENE.with(|c| *c.borrow_mut() = used);
        // Cosmetic threads: one mesh for every occurrence (spec 2.9).
        if !threads.is_empty() {
            g.add_thread_bands(&crate::part::ThreadBands::of(&threads));
        }
        // A subassembly edited in place: the rest of the top assembly.
        self.in_place_scene(g);
        self.interference_scene(g);
        self.pattern_preview_scene(g);
        self.shaft_preview_scene(g);
        self.gear_preview_scene(g);
        self.more_preview_scene(g);
        self.cam_preview_scene(g);
        self.pin_preview_scene(g);
        self.belt_preview_scene(g);
        self.spring_preview_scene(g);
    }

    /// The cosmetic threads of occurrence `o` at `place`, a subassembly's parts
    /// where its own solve put them.
    fn occurrence_threads(
        &self,
        o: &crate::document::Occurrence,
        place: &crate::kernel::Transform3,
        out: &mut Vec<crate::part::CosmeticThread>,
    ) {
        let mut add = |component, at: crate::kernel::Transform3| {
            let m = at.to_homogeneous();
            self.with_part(component, |p| {
                out.extend(p.cosmetic_threads.iter().map(|c| c.transformed(&m)));
            });
        };
        let linked = self.linked();
        if let Some(sub) = crate::assembly::tree::assembly_of(&self.project, &linked, o.component) {
            for l in crate::assembly::tree::leaves_in(&self.project, &linked, o, o.component, sub) {
                add(l.component, place * l.world);
            }
        } else {
            add(o.component, *place);
        }
    }

    /// Everything the view does while an assembly is active: picking,
    /// Place, Free Move / Rotate, navigation, the scene and its overlays.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn assembly_viewport(
        &mut self,
        ui: &mut egui::Ui,
        frame: &eframe::Frame,
        rect: Rect,
        response: &egui::Response,
        pointer: Option<Pos2>,
        on_cube: bool,
        cube_drag: bool,
    ) {
        if self.fa.active {
            self.fa_viewport(ui, frame, rect, response, pointer, on_cube);
            return;
        }
        let ctx = ui.ctx().clone();
        let modal = self.asm.place.is_some()
            || self.asm.library.is_some()
            || self.asm.change_size.is_some()
            || self.asm.frame_new.is_some();
        // A linked part file saved meanwhile: reload it.
        if self.poll_libraries() {
            self.scene_dirty = true;
            self.asm_solve(None);
        }
        let constraining = self.cons.draft.is_some();
        if constraining
            && (response.hovered() || ctx.memory(|m| m.focused().is_none()))
            && ui.input(|i| i.key_pressed(egui::Key::Escape))
        {
            self.cancel_constrain();
        }
        // Keys: Esc ends the command (then clears the selection), Delete
        // deletes the selected components.
        if response.hovered() || self.asm.tool.is_some() {
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                if self.part_planned.is_some() {
                    self.part_planned = None;
                } else if self.asm.tool.is_some() {
                    self.asm.tool = None;
                    self.asm.place_turn = None;
                } else {
                    self.asm.sel.clear();
                    self.asm.sub.clear();
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Delete)) && !ctx.egui_wants_keyboard_input() {
                let ids = self.asm.sel.clone();
                if self.frame_occ().is_some() {
                    let members = self.frame_selected();
                    if !members.is_empty() {
                        self.frame_delete_members(&members);
                    }
                }
                self.delete_occurrences(&ids);
                if ids.is_empty()
                    && let Some(c) = self.cons.selected
                {
                    for k in self.constraints_with(c) {
                        self.delete_constraint(k);
                    }
                }
            }
        }
        // A moving view picks nothing under the cursor (`view_moving`).
        let hit = match (pointer, on_cube, modal) {
            (Some(p), false, false) if self.asm.drag.is_none() && !self.view_moving => {
                self.asm_pick(p, rect)
            }
            _ => None,
        };
        // Feature priority / Select Faces and Edges take a feature, face or
        // edge of the component under the cursor (`gui/asm_select.rs`);
        // Part priority a part inside a subassembly (spec 3.1a).
        let part_priority = self.asm_priority() == crate::command::selection::AsmPriority::Part;
        let nested = match (pointer, hit) {
            (Some(p), Some((h, _))) if part_priority && self.asm.tool.is_none() => self
                .assembly()
                .and_then(|a| a.find(h.occurrence))
                .is_some_and(|o| {
                    crate::assembly::tree::assembly_of(&self.project, &self.linked(), o.component)
                        .is_some()
                })
                .then(|| self.asm_sub_under(p, rect))
                .flatten(),
            _ => None,
        };
        // A member of a frame assembly is taken whole under any component
        // priority (spec 6.1 §3.6a).
        let nested = nested.or_else(|| match (pointer, hit) {
            (Some(p), Some(_))
                if self.asm.tool.is_none() && self.asm_priority().takes_components() =>
            {
                self.frame_member_sub(p, rect)
            }
            _ => None,
        });
        let sub_mode = !self.asm_priority().takes_components() || nested.is_some();
        let sub_hit = match (pointer, hit) {
            _ if nested.is_some() => nested,
            (Some(p), Some(_)) if sub_mode && self.asm.tool.is_none() => {
                self.asm_sub_under(p, rect)
            }
            _ => None,
        };
        if self.asm.drag.is_none() {
            let pre = self.select.prehighlight;
            // Smart Drop lights what it would land on, never a whole component (rule 19);
            // nor does Constrain (it takes faces, edges and points: `constrain_view`).
            let hover = hit.map(|(h, _)| h.occurrence).filter(|_| {
                pre && !sub_mode && !constraining && self.asm.tool != Some(AsmTool::SmartDrop)
            });
            self.asm.hover = self.frame_hover(hover);
            self.asm.sub_hover = sub_hit.clone().filter(|s| pre && self.frame_sub_takes(s));
        }
        // Measure (no command open) takes the clicks on faces and edges.
        let measuring = self.measure.open && !constraining && self.asm.tool.is_none();
        // A planned command's panel takes the clicks (`gui/asm_planned.rs`).
        let planned = self.part_planned.is_some();
        if planned
            && response.clicked_by(PointerButton::Primary)
            && !on_cube
            && !modal
            && let Some(p) = pointer
        {
            self.asm_planned_click(p, rect);
        }
        let primary_click = response.clicked_by(PointerButton::Primary)
            && !on_cube
            && !modal
            && !constraining
            && !measuring
            && !planned;
        let measure_click =
            response.clicked_by(PointerButton::Primary) && !on_cube && !modal && measuring;
        // Constrain takes the clicks (drawn and handled after the scene).
        let constrain_click =
            response.clicked_by(PointerButton::Primary) && !on_cube && !modal && constraining;
        let ctrl = ui.input(|i| i.modifiers.command || i.modifiers.shift);

        // --- clicks ---
        // A frame corner's glyph opens its menu (spec 6.1 §3.10).
        let corner_click = primary_click
            && self.asm.tool.is_none()
            && pointer.is_some_and(|p| self.frame_corner_click(p, rect));
        // A relationship's glyph takes the click (spec 3.1 §3.2b).
        let glyph = pointer.and_then(|p| self.relation_glyph_at(p));
        let member_glyph = pointer.and_then(|p| self.member_glyph_at(p));
        let glyph_click = primary_click
            && !corner_click
            && matches!(self.asm.tool, None | Some(AsmTool::ShowRel))
            && (glyph.is_some() || member_glyph.is_some());
        if glyph_click {
            if let Some(id) = glyph {
                self.relation_glyph_select(id, ctrl);
            } else if let Some(m) = member_glyph {
                self.member_glyph_select(m);
            }
        }
        if primary_click && !corner_click && !glyph_click {
            match self.asm.tool {
                Some(AsmTool::Place(doc)) => {
                    if let Some(p) = pointer.and_then(|p| self.place_point(p, rect)) {
                        self.place_at(doc, p, false);
                    }
                }
                Some(AsmTool::SmartDrop) => self.smart_drop_click(pointer, rect),
                Some(AsmTool::ShowRel) => {
                    if let Some((h, _)) = hit {
                        self.show_relationships_of(h.occurrence, true);
                    }
                }
                Some(AsmTool::FreeRotate(_)) => {
                    if let Some((h, _)) = hit {
                        self.asm.tool = Some(AsmTool::FreeRotate(Some(h.occurrence)));
                        self.asm.sel = vec![h.occurrence];
                    }
                }
                _ if sub_mode => self.asm_sub_click(sub_hit.clone(), ctrl),
                _ => match hit {
                    Some((h, _)) if ctrl => {
                        let group = self.bolt_group(h.occurrence);
                        if self.asm.sel.contains(&h.occurrence) {
                            self.asm.sel.retain(|i| !group.contains(i));
                        } else {
                            self.asm.sel.extend(group);
                        }
                    }
                    Some((h, _)) => {
                        self.asm.sel = self.bolt_group(h.occurrence);
                        self.asm.sub.clear();
                        self.cons.selected = None;
                        self.cons.more.clear();
                        self.cons.focus.link_sel = None;
                    }
                    None if !ctrl => {
                        self.asm.sel.clear();
                        self.asm.sub.clear();
                        self.cons.selected = None;
                        self.cons.more.clear();
                        self.cons.focus.link_sel = None;
                    }
                    None => {}
                },
            }
        }
        if response.double_clicked_by(PointerButton::Primary)
            && !constraining
            && let Some(id) = glyph
        {
            self.edit_constraint(id);
            return;
        }
        if response.double_clicked_by(PointerButton::Primary)
            && !constraining
            && let Some(m) = member_glyph
        {
            self.edit_members_start(&[m]);
            return;
        }
        if response.double_clicked_by(PointerButton::Primary)
            && self.asm.tool.is_none()
            && !constraining
            && let Some(p) = pointer
            && self.frame_occ().is_some()
            && let Some((m, _)) = self.frame_member_under(p, rect)
        {
            // Inventor: double-click a member = Edit with Frame Generator.
            self.edit_members_start(&[m]);
            return;
        }
        if response.double_clicked_by(PointerButton::Primary)
            && self.asm.tool.is_none()
            && !constraining
            && let Some((h, _)) = hit
        {
            // Edit in place; under Part Priority the part inside a
            // subassembly.
            let nested = (self.asm_priority() == crate::command::selection::AsmPriority::Part)
                .then(|| pointer.and_then(|p| self.part_hit(p, rect)))
                .flatten()
                .map(|(part, _, _)| (part.top, part.sub));
            let (top, sub) = nested.unwrap_or((h.occurrence, Vec::new()));
            self.edit_in_place(top, sub);
            return;
        }

        // --- drags: Free Rotate's circle, moving a component ---
        let circle = self.rotate_circle(rect);
        // Bolted Connection's length arrow takes its own drag.
        let bolt_grip = !on_cube
            && !modal
            && (self.bolt_grip(ui, response, rect)
                || self.frame_grip(ui, response, rect)
                || self.relation_glyph_grip(ui, response, rect)
                || self.lengthen_grip(ui, response, rect)
                || self.pattern_grip(ui, response, rect));
        if response.drag_started_by(PointerButton::Primary)
            && !bolt_grip
            && !on_cube
            && !modal
            && !constraining
            && let Some(press) = ui.input(|i| i.pointer.press_origin())
        {
            self.asm.drag = self.start_drag(press, rect, circle);
            // From empty space: a selection box (window or crossing, as in a part).
            if self.asm.drag.is_none()
                && self.asm.tool.is_none()
                && !measuring
                && !planned
                && self.mouse == super::MousePreset::Inventor
                && !ui.input(|i| {
                    i.key_down(egui::Key::F2)
                        || i.key_down(egui::Key::F3)
                        || i.key_down(egui::Key::F4)
                })
                && self.asm_pick(press, rect).is_none()
            {
                self.box_select = Some(press);
            }
        }
        self.asm_box_gesture(ui, response, rect);
        let mut busy = bolt_grip || self.asm.drag.is_some() || self.box_select.is_some();
        if let (Some(d), Some(now)) = (self.asm.drag, response.interact_pointer_pos())
            && response.dragged_by(PointerButton::Primary)
        {
            self.continue_drag(d, now, rect);
        }
        if self.asm.drag.is_some() && !response.dragged() {
            self.asm.drag = None;
            // A belt follows the shafts or the tensioner the drag moved
            // (never during the drag: rule 20); part of the drag's Undo step.
            self.belt_drives_follow();
            self.history.break_coalescing();
            busy = false;
            // A drag's solves do not work out what stays free.
            self.asm_refresh_status();
        }

        // --- navigation ---
        self.asm_navigate(ui, response, rect, cube_drag, busy);
        self.draw_orbit_pivot(ui.ctx(), rect);

        // --- context menu (the ViewCube's own when it was clicked) ---
        let cube_menu = self.cube_context;
        if response.secondary_clicked() {
            self.asm.menu_at = ui.input(|i| i.pointer.interact_pos()).map(|p| (p, rect));
            // A glyph's menu works on that glyph: it is selected first (rule 17).
            if let Some((p, _)) = self.asm.menu_at {
                if let Some(id) = self.relation_glyph_at(p) {
                    self.relation_glyph_select(id, false);
                } else if let Some(m) = self.member_glyph_at(p) {
                    self.member_glyph_select(m);
                }
            }
            self.shift_rmb = ui.input(|i| i.modifiers.shift);
        }
        response.context_menu(|ui| {
            if cube_menu {
                return;
            }
            // Shift + right click: the Select options next to the cursor.
            if self.shift_rmb {
                ui.label(RichText::new("Selection").strong());
                self.asm_select_body(ui);
                return;
            }
            if self.part_planned.is_some() && self.command_context_menu(ui) {
                return;
            }
            if self.cons.draft.is_none()
                && let Some(id) = self
                    .asm
                    .menu_at
                    .and_then(|(p, _)| self.relation_glyph_at(p))
            {
                self.relation_glyph_menu(ui, id);
                return;
            }
            if self.cons.draft.is_none()
                && let Some(m) = self.asm.menu_at.and_then(|(p, _)| self.member_glyph_at(p))
            {
                if ui.button("Edit Member...").clicked() {
                    self.edit_members_start(&[m]);
                    ui.close();
                }
                self.frame_member_menu(ui, &[m]);
                return;
            }
            if self.cons.draft.is_some() {
                self.step_menu(ui);
                ui.separator();
                if ui.add(super::theme::ok_button("OK")).clicked() {
                    self.commit_constrain_pub(true);
                    ui.close();
                }
                if ui.button("Apply").clicked() {
                    self.commit_constrain_pub(false);
                    ui.close();
                }
                if ui.button("Cancel").clicked() {
                    self.cancel_constrain();
                    ui.close();
                }
                return;
            }
            // A member stays selected while the pointer is over the open menu.
            let member_menu = self.frame_occ().is_some() && !self.frame_selected().is_empty();
            if (sub_mode || member_menu) && self.asm.tool.is_none() {
                self.asm_sub_menu(ui, sub_hit.clone());
            } else {
                self.asm_context_menu(ui, hit.map(|(h, _)| h.occurrence))
            }
        });

        // --- 3D ---
        // A frame member's glyph under the pointer lights the member.
        if self.asm.tree_hover.is_none()
            && let Some(m) = self.cons.glyphs.hot_member
        {
            self.frame_tree_hover(m);
        }
        // A prehighlight the overlay draws changes only the overlay.
        let in_overlay = self.asm_hover_in_overlay().is_some();
        let hovered = (
            self.asm.hover,
            self.asm.sub_hover.clone().or(self.asm.tree_hover.clone()),
        );
        if hovered != self.asm.overlay_state {
            self.asm.overlay_state = hovered;
            self.overlay_dirty = true;
        }
        let state = (self.asm.sel.clone(), self.asm.hover.filter(|_| !in_overlay));
        if state != self.asm.scene_state {
            self.asm.scene_state = state;
            self.scene_dirty = true;
        }
        let tints = self.frame_tints();
        if tints != self.asm.scene_frame {
            self.asm.scene_frame = tints;
            self.scene_dirty = true;
        }
        let sub = (
            self.asm.sub.clone(),
            self.asm
                .sub_hover
                .clone()
                .or(self.asm.tree_hover.clone())
                .filter(|_| !in_overlay),
        );
        if sub != self.asm.scene_sub {
            self.asm.scene_sub = sub;
            self.scene_dirty = true;
        }
        // The relationship in focus is lit in the overlay (built when it changes).
        self.rel_focus_tick();
        let painter = ui.painter_at(rect);
        self.render_view(ui, frame, rect, &painter);
        self.asm_sel_mode_window(ui.ctx(), rect);
        self.frame_new_window(ui.ctx());
        self.frame_missing_window(ui.ctx());
        self.frame_naming_window(ui.ctx());
        let cursor = ui
            .input(|i| i.pointer.hover_pos())
            .filter(|p| rect.contains(*p));
        self.draw_cursor_value(ui.ctx(), &painter, rect, cursor);

        // --- overlays ---
        self.files_drag_view(&ctx, &painter, rect);
        if let (Some(AsmTool::Place(doc)), Some(p)) = (self.asm.tool, pointer)
            && !on_cube
            && !modal
            && let Some(at) = self.place_point(p, rect)
            && let Some(mesh) = self.asm_mesh(doc)
        {
            // The part itself, see-through, where the click would put it.
            let turn = self.asm.place_turn.unwrap_or_else(Transform3::identity);
            let t = Transform3::translation(at.x, at.y, at.z) * turn;
            super::place::draw_ghost(&painter, &self.camera, rect, &mesh, &t);
        }
        if !on_cube && !modal {
            self.smart_drop_view(&painter, rect, pointer);
        }
        if let Some((c, r)) = circle {
            let stroke = Stroke::new(1.5, Color32::from_rgb(90, 200, 110));
            painter.circle_stroke(c, r, stroke);
            for (dx, dy) in [(0.0, -r), (0.0, r), (-r, 0.0), (r, 0.0)] {
                painter.circle_filled(c + egui::vec2(dx, dy), 3.5, stroke.color);
            }
        }
        let on_view = !on_cube && !modal;
        self.constrain_view(&painter, rect, pointer.filter(|_| on_view), constrain_click);
        self.dof_glyphs(&painter, rect);
        self.rel_focus_view(&painter, rect);
        self.relation_glyphs(&painter, rect, pointer.filter(|_| on_view));
        self.asm_recognize_view(&painter, rect);
        self.relation_value_box(ui.ctx());
        if measuring || !self.measure.open {
            self.asm_measure_view(&painter, rect, pointer.filter(|_| on_view), measure_click);
        }
        self.asm_sub_overlay(&painter, rect);
        self.asm_sketch_overlay(&painter, rect);
        self.bolt_follow();
        self.shaft_follow(&ctx);
        self.gear_follow(&ctx);
        self.more_follow(&ctx);
        self.cam_follow(&ctx);
        self.pin_follow();
        self.beam_follow();
        self.calc_follow();
        self.stack_follow();
        self.pin_preview_follow(&ctx);
        self.belt_follow(&ctx);
        self.spring_follow(&ctx);
        self.design_follow();
        self.bolt_preview(&painter, rect, pointer.filter(|_| on_view));
        self.pattern_place_overlay(&painter, rect, pointer.filter(|_| on_view));
        self.planned_picks_overlay(&painter, rect, pointer.filter(|_| on_view));
        self.pattern_handles_draw(&painter, rect, pointer.filter(|_| on_view));
        self.bolt_view_menu(&ctx);
        self.frame_overlay(&painter, rect, pointer.filter(|_| on_view));
        self.frame_manip_draw(&painter, rect, pointer.filter(|_| on_view));
        self.frame_select_overlay(&painter, rect, pointer.filter(|_| on_view));
        self.frame_corner_overlay(&painter, rect, pointer.filter(|_| on_view));
        self.frame_corner_menu(&ctx);
        if let Some(g) = self.cons.browser_hover.clone() {
            self.draw_geom(&painter, rect, &g, crate::gui::theme::hover_edge());
        }
        if let (Some(p), Some(text)) = (pointer, self.asm_cursor_hint()) {
            super::command_ui::cursor_hint(&painter, rect, p, &text);
        }
    }

    /// Free Rotate's circle on screen (centre, radius) around its
    /// component.
    fn rotate_circle(&self, rect: Rect) -> Option<(Pos2, f32)> {
        let Some(AsmTool::FreeRotate(Some(id))) = self.asm.tool else {
            return None;
        };
        let (lo, hi) = self.asm_box(id)?;
        let c3 = Point3::from((lo.coords + hi.coords) / 2.0);
        let c = self.camera.project(&c3, rect)?;
        let r = (0..8)
            .filter_map(|k| {
                let q = Point3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                );
                self.camera.project(&q, rect).map(|s| (s - c).length())
            })
            .fold(0.0f32, f32::max);
        Some((c, r.clamp(40.0, rect.height().min(rect.width()) * 0.45)))
    }

    /// The drag that starts at `press`, if any: Free Rotate's circle, a
    /// component under the cursor (Free Move moves grounded ones too; a
    /// plain drag only the free ones). `None` leaves the drag to the
    /// navigation.
    fn start_drag(&self, press: Pos2, rect: Rect, circle: Option<(Pos2, f32)>) -> Option<AsmDrag> {
        let a = self.assembly()?;
        if let (Some(AsmTool::FreeRotate(Some(id))), Some((c, r))) = (self.asm.tool, circle) {
            let o = a.find(id)?;
            let (lo, hi) = self.asm_box(id)?;
            let pivot = Point3::from((lo.coords + hi.coords) / 2.0);
            let d = (press - c).length();
            let kind = if (d - r).abs() <= 8.0 {
                DragKind::Roll { pivot, center: c }
            } else if d < r {
                DragKind::Trackball { pivot }
            } else {
                return None;
            };
            return Some(AsmDrag {
                id,
                inside: None,
                kind,
                start: o.transform,
                last: press,
                radius: r,
            });
        }
        if matches!(
            self.asm.tool,
            Some(AsmTool::Place(_) | AsmTool::FreeRotate(_) | AsmTool::SmartDrop)
        ) {
            return None;
        }
        if let Some(d) = self.flexible_drag(press, rect) {
            return Some(d);
        }
        let (h, grab) = self.asm_pick(press, rect)?;
        let o = a.find(h.occurrence)?;
        let free_move = self.asm.tool == Some(AsmTool::FreeMove);
        if o.grounded && !free_move {
            return None;
        }
        Some(AsmDrag {
            id: o.id,
            inside: None,
            kind: DragKind::Move { grab },
            start: o.transform,
            last: press,
            radius: 0.0,
        })
    }

    /// A drag of a free component inside a flexible subassembly (spec 3.1a
    /// S5): the part under the cursor, when its first-level component in the
    /// subassembly is free there.
    fn flexible_drag(&self, press: Pos2, rect: Rect) -> Option<AsmDrag> {
        let a = self.assembly()?;
        let (part, _, t) = self.part_hit(press, rect)?;
        let &child = part.sub.first()?;
        let holder = a.find(part.top).filter(|o| o.flexible)?;
        let linked = self.linked();
        let sub = crate::assembly::tree::assembly_of(&self.project, &linked, holder.component)?;
        let c = sub.find(child)?;
        if c.grounded || c.suppressed || sub.is_element(child) {
            return None;
        }
        let (o, d) = self.camera.ray(press, rect)?;
        let grab = o + d.try_normalize(1e-12)? * t;
        Some(AsmDrag {
            id: holder.id,
            inside: Some(child),
            kind: DragKind::Move { grab },
            start: holder.transform * holder.child_transform(c),
            last: press,
            radius: 0.0,
        })
    }

    fn continue_drag(&mut self, d: AsmDrag, now: Pos2, rect: Rect) {
        // The Contact Solver: a move that would pass through something does not
        // happen (the part stops at the last free place).
        let contact = self.assembly().is_some_and(|a| a.motion.contact_enabled);
        let before: Vec<(u32, Transform3)> = if contact {
            self.assembly()
                .map(|a| a.occurrences.iter().map(|o| (o.id, o.transform)).collect())
                .unwrap_or_default()
        } else {
            Vec::new()
        };
        let values = if contact {
            self.relation_values()
        } else {
            Vec::new()
        };
        let was_hit = contact && self.contact_hit().is_some();
        self.continue_drag_free(d, now, rect);
        if contact {
            self.contact_guard(&before, &values, was_hit, d.id);
        }
    }

    fn continue_drag_free(&mut self, d: AsmDrag, now: Pos2, rect: Rect) {
        let (back, up) = self.camera.frame();
        let right = up.cross(&back);
        let delta = now - d.last;
        match d.kind {
            DragKind::Move { grab } => {
                let Ok(plane) = Plane::from_normal(grab, back) else {
                    return;
                };
                let Some(q) = self.camera.ray_plane(now, rect, &plane) else {
                    return;
                };
                // A grounded one (Free Move) is put where it is dragged and
                // the others solved after it.
                let constrained = d.inside.is_some()
                    || self.assembly().is_some_and(|a| {
                        a.find(d.id).is_some_and(|o| !o.grounded)
                            && a.constraints.iter().any(|c| !c.suppressed && c.uses(d.id))
                    });
                if constrained {
                    // The grabbed point follows the cursor as far as the
                    // constraints let it: the component moves (or turns)
                    // along its free directions, its partners follow.
                    let drag = asm::Drag {
                        occurrence: d.id,
                        inside: d.inside,
                        local: d.start.inverse() * grab,
                        target: q,
                    };
                    self.checkpoint("Free Move");
                    self.asm_solve(Some(&drag));
                    self.adapt_drag(&drag);
                } else {
                    let v = q - grab;
                    let t = Transform3::translation(v.x, v.y, v.z) * d.start;
                    self.edit_assembly("Free Move", |a| {
                        if let Some(o) = a.find_mut(d.id) {
                            o.transform = t;
                        }
                    });
                    self.asm_solve(None);
                }
            }
            DragKind::Trackball { pivot } => {
                if delta.length() < 0.5 {
                    return;
                }
                // The point under the cursor follows the drag: right → about
                // the screen's up, down → about its right.
                let axis = up * delta.x as Real + right * delta.y as Real;
                let angle = delta.length() as Real / d.radius.max(1.0) as Real;
                self.edit_assembly("Free Rotate", |a| {
                    if let Some(o) = a.find_mut(d.id) {
                        asm::rotate_about(o, pivot, axis, angle);
                    }
                });
                self.asm_solve(None);
                if let Some(x) = self.asm.drag.as_mut() {
                    x.last = now;
                }
            }
            DragKind::Roll { pivot, center } => {
                let (a0, a1) = (d.last - center, now - center);
                if a0.length() < 1.0 || a1.length() < 1.0 {
                    return;
                }
                // Screen angles grow clockwise (y down); about `back`
                // (towards the eye) a positive turn is anticlockwise.
                let da = (a1.y.atan2(a1.x) - a0.y.atan2(a0.x)) as Real;
                let da = (da + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                    - std::f64::consts::PI;
                self.edit_assembly("Free Rotate", |a| {
                    if let Some(o) = a.find_mut(d.id) {
                        asm::rotate_about(o, pivot, back, -da);
                    }
                });
                self.asm_solve(None);
                if let Some(x) = self.asm.drag.as_mut() {
                    x.last = now;
                }
            }
        }
    }

    /// Orbit / pan / zoom as in a part (the mouse preset's buttons); a
    /// left drag that moves a component does not orbit.
    fn asm_navigate(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        rect: Rect,
        cube_drag: bool,
        busy: bool,
    ) {
        use super::MousePreset;
        let delta = response.drag_delta();
        let (shift, f2, f3, f4) = ui.input(|i| {
            (
                i.modifiers.shift,
                i.key_down(egui::Key::F2),
                i.key_down(egui::Key::F3),
                i.key_down(egui::Key::F4),
            )
        });
        let left = response.dragged_by(PointerButton::Primary);
        let middle = response.dragged_by(PointerButton::Middle);
        let right = response.dragged_by(PointerButton::Secondary);
        let orbit = !cube_drag
            && match self.mouse {
                MousePreset::Inventor => (left && f4) || (middle && shift),
                MousePreset::Classic => left && !busy,
            };
        if orbit {
            let press = ui.input(|i| i.pointer.press_origin());
            self.nav_orbit(delta, rect, press);
        } else {
            self.nav_orbit_end();
        }
        let mut moved = orbit;
        if !cube_drag {
            moved |= match self.mouse {
                MousePreset::Inventor if left && f2 => {
                    self.camera.pan(delta.x, delta.y, rect.height());
                    true
                }
                MousePreset::Inventor if left && f3 => {
                    self.camera.zoom(-delta.y * 3.0);
                    true
                }
                MousePreset::Inventor if middle && !shift => {
                    self.camera.pan(delta.x, delta.y, rect.height());
                    true
                }
                MousePreset::Classic if right || middle => {
                    self.camera.pan(delta.x, delta.y, rect.height());
                    true
                }
                _ => false,
            };
        }
        self.nav_dragging = moved;
        if response.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll != 0.0 {
                self.nav_zoom(scroll, response.hover_pos(), rect);
            }
        }
        if response.double_clicked_by(PointerButton::Middle) {
            self.fit_view();
        }
    }

    fn asm_cursor_hint(&self) -> Option<String> {
        if self.asm.tool.is_none() && self.cons.draft.is_none() && self.measure.open {
            if self.measure.loop_mode {
                return Some("Measure Loop: click a face or an edge of a component".into());
            }
            return Some(match self.measure.asm_picks.len() {
                1 => "Measure: click a second point, face or edge".into(),
                _ => "Measure: click a point, a face or an edge".into(),
            });
        }
        match self.asm.tool? {
            AsmTool::Place(_) => {
                let next = self.assembly()?.next_name(&self.asm.place_name);
                Some(format!("Place {next}"))
            }
            // Its own label beside the cursor says more.
            AsmTool::SmartDrop => None,
            AsmTool::FreeMove => Some("Free Move".into()),
            AsmTool::FreeRotate(None) => Some("Free Rotate: click a component".into()),
            AsmTool::FreeRotate(Some(_)) => None,
            AsmTool::ShowRel => Some("Show: click a component".into()),
        }
    }

    /// The status-bar prompt of the assembly environment.
    pub(super) fn asm_prompt(&self) -> String {
        if self.fa.active {
            return self.fa_prompt();
        }
        match self.asm.tool {
            Some(AsmTool::SmartDrop) => self.drop_prompt(),
            Some(AsmTool::Place(_)) => "Place: click in the view to place an occurrence (on a component or the XY plane); right-click for OK, Place Grounded at Origin or a 90° turn; Esc ends".into(),
            Some(AsmTool::ShowRel) => "Show: click components for their relationships, a glyph to select it; Esc ends".into(),
            Some(AsmTool::FreeMove) => "Free Move: drag a component in the view plane (grounded ones too); Esc ends".into(),
            Some(AsmTool::FreeRotate(None)) => "Free Rotate: click the component to turn; Esc ends".into(),
            Some(AsmTool::FreeRotate(Some(_))) => "Free Rotate: drag inside the circle to turn freely, on its rim to turn in the screen plane; click another component to switch; Esc ends".into(),
            None => match self.assembly().map(|a| a.occurrences.len()) {
                Some(0) => "The assembly is empty. Assemble > Place (P) puts a part of the project in it".into(),
                _ if self.asm_priority() == crate::command::selection::AsmPriority::Part => "Part Priority: click a part, also one inside a subassembly, to select it (Ctrl adds); right-click for its commands".into(),
                _ if self.asm_priority() == crate::command::selection::AsmPriority::Feature => "Feature Priority: click a feature of a component to select it (Ctrl adds); right-click for Appearance, Constrain, Measure".into(),
                _ if self.asm_priority() == crate::command::selection::AsmPriority::FacesEdges => "Select Faces and Edges: click a face or an edge of a component (Ctrl adds); right-click for Appearance, Constrain, Measure".into(),
                _ => "Click a component to select it (Ctrl adds), drag one that is not grounded to move it; double-click opens its part".into(),
            },
        }
    }

    /// The view's right-click menu in an assembly.
    fn asm_context_menu(&mut self, ui: &mut egui::Ui, under: Option<u32>) {
        if let Some(AsmTool::Place(doc)) = self.asm.tool {
            if ui.add(super::theme::ok_button("OK")).clicked() {
                self.asm.tool = None;
                self.asm.place_turn = None;
                ui.close();
            }
            if ui.button("Place Grounded at Origin").clicked() {
                self.place_at(doc, Point3::origin(), true);
                ui.close();
            }
            ui.separator();
            for (label, axis) in [
                ("Rotate 90° about X", Vector3::x()),
                ("Rotate 90° about Y", Vector3::y()),
                ("Rotate 90° about Z", Vector3::z()),
            ] {
                if ui.button(label).clicked() {
                    let turn = Transform3::rotation(axis * std::f64::consts::FRAC_PI_2);
                    self.asm.place_turn =
                        Some(turn * self.asm.place_turn.unwrap_or_else(Transform3::identity));
                    ui.close();
                }
            }
            return;
        }
        if self.asm.tool.is_some() {
            if ui.add(super::theme::ok_button("OK")).clicked() {
                self.asm.tool = None;
                ui.close();
            }
            return;
        }
        // A subassembly edited in place: Return first (Inventor's menu).
        if self.return_menu_items(ui) {
            return;
        }
        // The component under the cursor joins the selection.
        if let Some(id) = under
            && !self.asm.sel.contains(&id)
        {
            self.asm.sel = self.bolt_group(id);
            self.asm.sub.clear();
        }
        let ids = self.asm.sel.clone();
        if !ids.is_empty() {
            if self.frame_occ().is_none() && self.frame_member_menu(ui, &ids) {
                ui.separator();
            }
            self.occurrence_menu(ui, &ids);
            if ui
                .add(egui::Button::new("Copy").shortcut_text("Ctrl+C"))
                .clicked()
            {
                self.copy_occurrences();
                ui.close();
            }
            ui.separator();
        }
        // With a selection, its menu above has them already.
        if ids.is_empty() {
            if self.asm.isolated.is_some() && ui.button("Undo Isolate").clicked() {
                self.isolate(None);
                ui.close();
            }
            if menu_item(ui, None, "Show All", true).clicked() {
                self.show_all();
                ui.close();
            }
            if ui.button("Rotate at Angle...").clicked() {
                self.rotate_view = Some(Default::default());
                ui.close();
            }
        }
        if !self.asm.clipboard.is_empty()
            && ui
                .add(egui::Button::new("Paste").shortcut_text("Ctrl+V"))
                .clicked()
        {
            self.paste_occurrences();
            ui.close();
        }
        // Inventor's marking menu in an assembly.
        for (action, icon, label) in [
            (Action::AsmConstrain, Icon::Coincident, "Constrain"),
            (Action::AsmAssemble, Icon::AsmAssemble, "Assemble"),
            (Action::AsmPlace, Icon::Place, "Place..."),
            (Action::AsmFreeMove, Icon::FreeMove, "Free Move"),
            (Action::AsmFreeRotate, Icon::FreeRotate, "Free Rotate"),
        ] {
            if menu_item(ui, Some(icon), label, true).clicked() {
                self.asm_apply(action);
                ui.close();
            }
        }
        if menu_item(ui, None, "Zoom All", true).clicked() {
            self.fit_view();
            ui.close();
        }
    }

    /// The selection box while it is dragged, and what it takes when it ends: components fully
    /// inside it (dragged to the right) or touched by it (to the left). Shift adds, Ctrl toggles.
    fn asm_box_gesture(&mut self, ui: &egui::Ui, response: &egui::Response, rect: Rect) {
        let Some(a) = self.box_select else {
            return;
        };
        let Some(b) = ui.input(|i| i.pointer.interact_pos()) else {
            return;
        };
        let window = b.x >= a.x;
        let color = if window {
            Color32::from_rgb(60, 130, 230)
        } else {
            Color32::from_rgb(60, 180, 90)
        };
        let shown = Rect::from_two_pos(a, b);
        // Above the view's picture, which is painted after this.
        let painter = ui
            .ctx()
            .layer_painter(egui::LayerId::new(
                egui::Order::Foreground,
                egui::Id::new("asm_box"),
            ))
            .with_clip_rect(rect);
        painter.rect_filled(shown, 0.0, color.gamma_multiply(0.15));
        painter.rect_stroke(
            shown,
            0.0,
            Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        if !response.drag_stopped() {
            return;
        }
        self.box_select = None;
        if a.distance(b) <= 3.0 {
            return;
        }
        let Some(doc) = self.assembly() else {
            return;
        };
        let ids: Vec<u32> = doc
            .occurrences
            .iter()
            .filter(|o| o.pickable())
            .map(|o| o.id)
            .collect();
        let mut items: Vec<(u32, [f32; 4])> = Vec::with_capacity(ids.len());
        for id in ids {
            let Some((lo, hi)) = self.asm_box(id) else {
                continue;
            };
            let mut r = [
                f32::INFINITY,
                f32::INFINITY,
                f32::NEG_INFINITY,
                f32::NEG_INFINITY,
            ];
            for k in 0..8 {
                let q = Point3::new(
                    if k & 1 == 0 { lo.x } else { hi.x },
                    if k & 2 == 0 { lo.y } else { hi.y },
                    if k & 4 == 0 { lo.z } else { hi.z },
                );
                if let Some(p) = self.camera.project(&q, rect) {
                    r = [r[0].min(p.x), r[1].min(p.y), r[2].max(p.x), r[3].max(p.y)];
                }
            }
            if r[0] <= r[2] {
                items.push((id, r));
            }
        }
        let got = asm::select::in_screen_box(&items, [a.x, a.y], [b.x, b.y]);
        let (add, toggle) = ui.input(|i| (i.modifiers.shift, i.modifiers.command));
        if toggle {
            for id in got {
                match self.asm.sel.iter().position(|&x| x == id) {
                    Some(k) => {
                        self.asm.sel.remove(k);
                    }
                    None => self.asm.sel.push(id),
                }
            }
        } else if add {
            for id in got {
                if !self.asm.sel.contains(&id) {
                    self.asm.sel.push(id);
                }
            }
        } else {
            self.asm.sel = got;
        }
        self.asm.sub.clear();
        self.cons.selected = None;
        self.cons.more.clear();
        self.cons.focus.link_sel = None;
    }

    /// Grounded / Visibility / Open / Delete for occurrences (view and
    /// browser menus).
    /// Constrain / Joint started from the view's menu: the face, edge or
    /// (Joint) snap point of the component under the cursor where the menu
    /// opened becomes the first selection (rule 17).
    pub(super) fn menu_first_pick(&mut self, ids: &[u32], joint: bool) {
        let Some((p, rect)) = self.asm.menu_at.take() else {
            return;
        };
        let g = if joint {
            self.joint_snap_under_pub(p, rect)
        } else {
            self.geom_under_pub(p, rect)
        };
        if let Some(g) = g.filter(|g| ids.contains(&g.occurrence())) {
            self.constrain_pick(g);
        }
    }

    pub(super) fn occurrence_menu(&mut self, ui: &mut egui::Ui, ids: &[u32]) {
        let Some(a) = self.assembly() else {
            return;
        };
        let all = |f: fn(&crate::document::Occurrence) -> bool| {
            ids.iter().all(|&i| a.find(i).is_some_and(f))
        };
        let grounded = all(|o| o.grounded);
        let visible = all(|o| o.visible);
        let transparent = all(|o| o.transparent);
        let suppressed = all(|o| o.suppressed);
        let enabled = all(|o| o.enabled);
        let adaptive = all(|o| o.adaptive);
        let flexible = all(|o| o.flexible);
        let isolated = self.asm.isolated.is_some();
        // Inventor's first group: relate the component to another one.
        if ui.button("Constrain...").clicked() {
            self.asm_apply(Action::AsmConstrain);
            self.menu_first_pick(ids, false);
            ui.close();
        }
        if ui.button("Joint...").clicked() {
            self.asm_apply(Action::AsmJoint);
            self.menu_first_pick(ids, true);
            ui.close();
        }
        if ui.button("Assemble").clicked() {
            self.asm_apply(Action::AsmAssemble);
            self.menu_first_pick(ids, false);
            ui.close();
        }
        if ui.button("Show Relationships").clicked() {
            for &id in ids {
                self.show_relationships_of(id, false);
            }
            ui.close();
        }
        if ui.button("Measure").clicked() {
            self.apply(Action::App(super::commands::AppCmd::Measure));
            ui.close();
        }
        if let Some(b) = self.bolt_of_all(ids)
            && ui.button("Edit Bolted Connection...").clicked()
        {
            self.bolt_edit(b);
            ui.close();
        }
        if ids.len() == 1 && self.shaft_of(ids[0]).is_some() && ui.button("Edit Shaft...").clicked()
        {
            self.shaft_edit(ids[0]);
            ui.close();
        }
        // A generated element, or the set its OK selected (both gears).
        if let Some(first) = self.element_set(ids)
            && let Some(label) = self.element_menu_label(first)
            && ui.button(label).clicked()
        {
            self.element_edit(first);
            ui.close();
        }
        if ids.len() == 1
            && self.has_calc_report(ids[0])
            && ui.button("Calculation Report...").clicked()
        {
            self.element_report(ids[0]);
            ui.close();
        }
        if self.change_size_offered(ids) && ui.button("Change Size...").clicked() {
            self.change_size_start(ids);
            ui.close();
        }
        if !ids.is_empty() && ui.button("Replace from Library...").clicked() {
            self.replace_from_library_start(ids);
            ui.close();
        }
        // Rule 17: the selected components are its input.
        if !ids.is_empty() && ui.button("Recognize Relationships...").clicked() {
            self.asm.sel = ids.to_vec();
            self.open_recognize();
            ui.close();
        }
        ui.separator();
        if ids.len() == 1 && ui.button("Edit").clicked() {
            self.edit_in_place(ids[0], Vec::new());
            ui.close();
        }
        if ids.len() == 1 && ui.button("Open").clicked() {
            self.open_component(ids[0]);
            ui.close();
        }
        ui.separator();
        let mut g = grounded;
        if ui.checkbox(&mut g, "Grounded").clicked() {
            self.toggle_ground(ids);
            ui.close();
        }
        let mut ad = adaptive;
        if ids.len() == 1
            && ui
                .checkbox(&mut ad, "Adaptive")
                .on_hover_text(ADAPTIVE_TIP)
                .clicked()
        {
            self.toggle_adaptive(ids[0]);
            ui.close();
        }
        let mut fx = flexible;
        if ids.len() == 1
            && self.places_subassembly(ids[0])
            && ui
                .checkbox(&mut fx, "Flexible")
                .on_hover_text(FLEXIBLE_TIP)
                .clicked()
        {
            self.toggle_flexible(ids[0]);
            ui.close();
        }
        let mut v = visible;
        if ui.checkbox(&mut v, "Visibility").clicked() {
            self.toggle_visible(ids);
            ui.close();
        }
        if isolated {
            if ui.button("Undo Isolate").clicked() {
                self.isolate(None);
                ui.close();
            }
        } else if ui.button("Isolate").clicked() {
            self.isolate(Some(ids.to_vec()));
            ui.close();
        }
        if let [id] = ids {
            self.override_menu(ui, super::reps::OverrideOf::Occurrence(*id));
            self.occurrence_variant_menu(ui, *id);
        }
        if ui.button("Hide Others").clicked() {
            self.hide_others(ids);
            ui.close();
        }
        if ui.button("Show All").clicked() {
            self.show_all();
            ui.close();
        }
        let mut t = transparent;
        if ui.checkbox(&mut t, "Transparent").clicked() {
            self.toggle_flag(ids, "Transparent", |o| &mut o.transparent);
            ui.close();
        }
        let mut s = suppressed;
        if ui.checkbox(&mut s, "Suppress").clicked() {
            self.toggle_flag(ids, "Suppress", |o| &mut o.suppressed);
            ui.close();
        }
        let mut e = enabled;
        if ui.checkbox(&mut e, "Enabled").clicked() {
            self.toggle_flag(ids, "Enabled", |o| &mut o.enabled);
            ui.close();
        }
        // Section views in drawings (spec 4.15): over the part's own.
        let now = self
            .assembly()
            .and_then(|a| a.find(*ids.first()?))
            .map(|o| o.section)
            .unwrap_or_default();
        ui.menu_button("Section Participation", |ui| {
            use crate::document::iprops::SectionParticipation as Sp;
            for p in Sp::ALL {
                if ui.selectable_label(now == p, p.label()).clicked() {
                    self.edit_assembly("Section Participation", |a| {
                        for &i in ids {
                            if let Some(o) = a.find_mut(i) {
                                o.section = p;
                            }
                        }
                    });
                    ui.close();
                }
            }
        })
        .response
        .on_hover_text(
            "Whether drawing section views cut this component: Default follows the part (library parts and shafts are not cut)",
        );
        // Inventor's browser: into a new subassembly, into a folder.
        if ui
            .button("Demote")
            .on_hover_text("Move these components into a new subassembly (Tab)")
            .clicked()
        {
            self.asm.sel = ids.to_vec();
            self.demote_selected();
            ui.close();
        }
        self.folder_menu(ui, ids);
        if let [id] = ids {
            let mut name = self
                .assembly()
                .and_then(|a| a.find(*id))
                .map_or_else(String::new, |o| o.name.clone());
            ui.horizontal(|ui| {
                ui.label("Rename");
                if ui.text_edit_singleline(&mut name).changed() && !name.trim().is_empty() {
                    let (id, name) = (*id, name.clone());
                    self.edit_assembly("Rename", |a| {
                        if let Some(o) = a.find_mut(id) {
                            o.name = name;
                        }
                    });
                }
            });
        }
        if ids.len() == 1 && ui.button("Find in Browser").clicked() {
            self.asm.find_in_browser = Some(ids[0]);
            ui.close();
        }
        if ids.len() == 1 && ui.button("Properties...").clicked() {
            self.open_component_iproperties(ids[0]);
            ui.close();
        }
        ui.separator();
        use super::asm_planned::AsmPlanned as Ap;
        let one = [
            Ap::Replace,
            Ap::Pattern,
            Ap::Mirror,
            Ap::Copy,
            Ap::Interference,
        ];
        for k in one {
            if ui.button(format!("{}...", k.title())).clicked() {
                self.asm.sel = ids.to_vec();
                self.start_asm_planned(k);
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Delete").clicked() {
            self.delete_occurrences(ids);
            ui.close();
        }
    }

    // ---- browser and Properties --------------------------------------------------

    /// Properties of the selected occurrence (or of the assembly).
    pub(super) fn assembly_properties(&mut self, ui: &mut egui::Ui) {
        if self.fa.active {
            self.fa_properties(ui);
            return;
        }
        if self.part_planned.is_some() {
            self.part_planned_panel(ui);
            return;
        }
        if self.cons.draft.is_some() {
            self.constrain_panel(ui);
            return;
        }
        if self.constraint_properties(ui) {
            return;
        }
        if self.motion_link_properties(ui) {
            return;
        }
        let Some(a) = self.assembly() else {
            return;
        };
        let one = match self.asm.sel.as_slice() {
            [id] => a.find(*id).cloned(),
            _ => None,
        };
        let Some(o) = one else {
            ui.label(RichText::new("Assembly").strong());
            ui.label(format!("{} occurrences", a.occurrences.len()));
            if self.asm.sel.len() > 1 {
                ui.label(format!("{} selected", self.asm.sel.len()));
            }
            return;
        };
        let component = self.ref_name(o.component);
        ui.label(RichText::new(&o.name).strong());
        egui::Grid::new("occurrence_props")
            .min_col_width(super::panels::label_width(ui.ctx()))
            .num_columns(2)
            .show(ui, |ui| {
                super::panels::plabel(ui, "Component");
                ui.label(component);
                ui.end_row();
                let mut g = o.grounded;
                super::panels::plabel(ui, "Grounded");
                if ui.checkbox(&mut g, "").changed() {
                    self.toggle_ground(&[o.id]);
                }
                ui.end_row();
                let mut v = o.visible;
                super::panels::plabel(ui, "Visibility");
                if ui.checkbox(&mut v, "").changed() {
                    self.toggle_visible(&[o.id]);
                }
                ui.end_row();
                self.occurrence_variant_row(ui, o.id, o.component);
                let mut ad = o.adaptive;
                super::panels::plabel(ui, "Adaptive");
                if ui
                    .checkbox(&mut ad, "")
                    .on_hover_text(ADAPTIVE_TIP)
                    .changed()
                {
                    self.toggle_adaptive(o.id);
                }
                ui.end_row();
                if self.places_subassembly(o.id) {
                    let mut fx = o.flexible;
                    super::panels::plabel(ui, "Flexible");
                    if ui
                        .checkbox(&mut fx, "")
                        .on_hover_text(FLEXIBLE_TIP)
                        .changed()
                    {
                        self.toggle_flexible(o.id);
                    }
                    ui.end_row();
                }
                if self
                    .assembly()
                    .is_some_and(|a| a.pattern_of(o.id).is_some())
                {
                    super::panels::plabel(ui, "Pattern");
                    self.pattern_note(ui, o.id);
                    ui.end_row();
                }
                type Flag = fn(&mut crate::document::Occurrence) -> &mut bool;
                let flags: [(&str, bool, Flag); 3] = [
                    ("Transparent", o.transparent, |o| &mut o.transparent),
                    ("Enabled", o.enabled, |o| &mut o.enabled),
                    ("Suppress", o.suppressed, |o| &mut o.suppressed),
                ];
                for (label, on, field) in flags {
                    let mut b = on;
                    super::panels::plabel(ui, label);
                    if ui.checkbox(&mut b, "").changed() {
                        self.toggle_flag(&[o.id], label, field);
                    }
                    ui.end_row();
                }
                // The assembly's appearance override (spec 3.0 §3.7).
                super::panels::plabel(ui, "Appearance");
                let doc = self
                    .assembly()
                    .map(|a| a.appearances.clone())
                    .unwrap_or_default();
                let now = o
                    .looks
                    .appearance
                    .clone()
                    .unwrap_or_else(|| "As Part".into());
                let mut pick = None;
                ui.menu_button(now, |ui| {
                    ui.set_max_height(480.0);
                    pick = self.asm_appearance_items(ui, &doc);
                });
                if let Some(n) = pick {
                    let t = [crate::assembly::looks::AsmLookTarget::Occurrence(o.id)];
                    self.asm_set_look(&t, n.as_deref());
                }
                ui.end_row();
                super::panels::plabel(ui, "DOF");
                let copy = self.assembly().is_some_and(|a| a.is_element(o.id));
                ui.label(if copy {
                    "0 (placed by its pattern)".to_owned()
                } else if o.grounded {
                    "0 (grounded)".to_owned()
                } else {
                    let n = self.cons.last.dof.get(&o.id).copied().unwrap_or(6);
                    format!("{n} of 6")
                });
                ui.end_row();
            });
        ui.separator();
        ui.label(RichText::new("Position").strong());
        // Offsets and rotations about the assembly axes (X, then Y, then Z).
        let t = o.transform.translation.vector;
        let (rx, ry, rz) = o.transform.rotation.euler_angles();
        // Round-off below a nanometre / nano-degree shows as 0 (not "-0").
        let clean = |v: f64| if v.abs() < 1e-9 { 0.0 } else { v };
        let mut vals = [
            clean(t.x),
            clean(t.y),
            clean(t.z),
            clean(rx.to_degrees()),
            clean(ry.to_degrees()),
            clean(rz.to_degrees()),
        ];
        let before = vals;
        // A pattern's copy is placed by its pattern.
        let copy = self.assembly().is_some_and(|a| a.is_element(o.id));
        ui.add_enabled_ui(!copy, |ui| {
            egui::Grid::new("occurrence_pos")
                .min_col_width(super::panels::label_width(ui.ctx()))
                .num_columns(2)
                .show(ui, |ui| {
                    for (k, label) in ["X", "Y", "Z", "Rotation X", "Rotation Y", "Rotation Z"]
                        .into_iter()
                        .enumerate()
                    {
                        super::panels::plabel(ui, label);
                        let suffix = if k < 3 { " mm" } else { "°" };
                        ui.add(ExprValue::new(&mut vals[k]).suffix(suffix));
                        ui.end_row();
                    }
                });
        });
        if vals != before && !copy {
            let r = nalgebra::UnitQuaternion::from_euler_angles(
                vals[3].to_radians(),
                vals[4].to_radians(),
                vals[5].to_radians(),
            );
            let t =
                Transform3::from_parts(nalgebra::Translation3::new(vals[0], vals[1], vals[2]), r);
            self.edit_assembly("Position", |a| {
                if let Some(x) = a.find_mut(o.id) {
                    x.transform = t;
                }
            });
            self.asm_solve(None);
        }
    }
}

/// The planar face of another part under the eye ray `o`, `d` while a
/// linked part is edited in its tab (the copies taken at the start): its
/// distance, the reference a sketch on it makes, the hover.
fn linked_face_under(
    ip: &InPlace,
    le: &LinkedEdit,
    o: Point3,
    d: crate::kernel::Vector3,
) -> Option<(f64, crate::part::context::ContextRef, ContextHover)> {
    use crate::part::context::{ContextRef, ContextSource};
    let mut best: Option<(f64, usize, String, Point3, crate::kernel::FaceId)> = None;
    for (k, leaf) in le.leaves.iter().enumerate() {
        let (p, t) = &le.context[k];
        let to_leaf = t.inverse();
        let (lo, ld) = (to_leaf * o, to_leaf * d);
        let Some((f, at)) = leaf.mesh.hit(&lo, &ld) else {
            continue;
        };
        if best.as_ref().is_some_and(|b| b.0 <= at) || p.body.face_plane(f).is_none() {
            continue;
        }
        if let Some(name) = p.body.face(f).and_then(|x| x.name.clone()) {
            best = Some((at, k, name, lo + ld * at, f));
        }
    }
    let (at, k, face, q, f) = best?;
    let mut edited = vec![ip.top];
    edited.extend(&ip.sub);
    let source = ContextSource {
        vertex: None,
        assembly: ip.assembly,
        target: edited,
        path: le.leaves[k].path.clone(),
        face,
        edge: None,
        hint: [q.x, q.y, q.z],
        label: format!("{} face", le.leaves[k].name),
    };
    let (p, t) = &le.context[k];
    let geom = crate::assembly::context::geom_from(p, &source, t).ok()?;
    Some((
        at,
        ContextRef {
            id: String::new(),
            source,
            geom,
        },
        (le.leaves[k].component, f, *t),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::{AssemblyDocument, DocumentData, Project};
    use crate::kernel::Vector3;
    use crate::part::PartDocument;

    /// A part edited inside a subassembly edited in place is found at the
    /// path and placement the top assembly's tree gives it (Bracket:2,
    /// turned 90°, and its second Post).
    #[test]
    fn a_part_inside_a_subassembly_in_place_is_placed_through_it() {
        let mut project = Project::new("T");
        let post = project.add_document(
            "Post",
            DocumentData::Part(PartDocument::with_box("Box1", [8.0, 8.0, 20.0]).unwrap()),
        );
        let mut bracket = AssemblyDocument::default();
        bracket.place(
            DocRef::local(post),
            "Post",
            Transform3::translation(4.0, 11.0, 5.0),
            false,
        );
        let p2 = bracket.place(
            DocRef::local(post),
            "Post",
            Transform3::translation(28.0, 11.0, 5.0),
            false,
        );
        let post_local = bracket.find(p2).unwrap().transform;
        let b = project.add_document("Bracket", DocumentData::Assembly(bracket));
        let mut top = AssemblyDocument::default();
        top.place(
            DocRef::local(b),
            "Bracket",
            Transform3::translation(10.0, 10.0, 6.0),
            false,
        );
        let turned = Transform3::new(
            Vector3::new(100.0, 20.0, 6.0),
            Vector3::z() * std::f64::consts::FRAC_PI_2,
        );
        let b2 = top.place(DocRef::local(b), "Bracket", turned, false);
        let top_id = project.add_document("Top", DocumentData::Assembly(top.clone()));
        let (t, sub, place) = nest_in(b2, &[], turned, p2, &[], post_local);
        let linked = crate::assembly::tree::Linked::new();
        let leaf = crate::assembly::tree::leaves(&project, &linked, DocRef::local(top_id), &top)
            .into_iter()
            .find(|l| l.path == [t, sub[0]])
            .expect("the leaf");
        let q = Point3::new(1.0, 2.0, 3.0);
        assert!((leaf.world * q - place * q).norm() < 1e-9);
        assert_eq!(sub, vec![p2]);
    }
}

thread_local! {
    /// The packed meshes of the last assembly scene, per occurrence and what it showed
    /// ([`CadCraftApp::occurrence_scene_key`]).
    static ASM_SCENE: std::cell::RefCell<HashMap<u64, std::rc::Rc<super::renderer::SceneGeometry>>> =
        std::cell::RefCell::new(HashMap::new());
}
