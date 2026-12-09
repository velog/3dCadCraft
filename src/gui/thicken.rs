//! **Thicken/Offset** (3D Model › Modify, `docs/spec/2.14-thicken-offset.md`):
//! the panel with Inventor's two tabs, selectors on the shared flow (faces or
//! quilts, the solid), the preview of the new edges, OK / Apply / Cancel and
//! Edit Feature. The geometry is `part::body_op` + `part/exact.rs::body_op`.

use eframe::egui::{self, RichText};

use super::CadCraftApp;
use super::command_ui::{RowEvents, selector_row};
use super::icons::Icon;
use super::panels::{plabel, psection, warning_box};
use super::select::SelItem;
use super::valuefield::ExprValue;
use crate::command::flow::{Flow, PickKind, Selector, colors};
use crate::kernel::Point3;
use crate::part::boolean::Operation;
use crate::part::{
    BodyOp, BodyOpFeature, Feature, ThickenDirection, ThickenOp, ThickenOutput, ThickenSelect,
};

/// The open Thicken/Offset command.
#[derive(Clone, Debug)]
pub(super) struct ThickenDraft {
    pub def: ThickenOp,
    /// Edit Feature of this feature index.
    pub edit: Option<usize>,
    /// The active selector (`faces`, `quilts`, `solids`).
    pub input: &'static str,
    /// The tab shown (0 Thicken/Offset, 1 More).
    pub tab: usize,
}

const FACES: &[PickKind] = &[PickKind::Face, PickKind::PlanarFace];
const QUILTS: &[PickKind] = &[PickKind::Surface];
const SOLIDS: &[PickKind] = &[PickKind::Body];

impl ThickenDraft {
    pub(super) fn new() -> Self {
        Self {
            def: ThickenOp::new(),
            edit: None,
            input: "faces",
            tab: 0,
        }
    }

    fn first_key(&self) -> &'static str {
        match self.def.select {
            ThickenSelect::Face => "faces",
            ThickenSelect::Quilt => "quilts",
        }
    }

    /// The selectors: Faces (or Quilts), then Solids.
    pub(super) fn flow(&self) -> Flow {
        let first = match self.def.select {
            ThickenSelect::Face => Selector {
                key: "faces",
                label: "Faces",
                prompt: "Select the faces to thicken or offset",
                accepts: FACES,
                single: false,
                required: true,
                count: self.def.faces.len(),
                color: colors::FACES,
            },
            ThickenSelect::Quilt => Selector {
                key: "quilts",
                label: "Quilts",
                prompt: "Select the surface bodies to thicken",
                accepts: QUILTS,
                single: false,
                required: true,
                count: self.def.quilts.len(),
                color: colors::FACES,
            },
        };
        let solids = Selector {
            key: "solids",
            label: "Solids",
            prompt: "Select the solid the result is combined with (multi-body parts)",
            accepts: SOLIDS,
            single: true,
            required: false,
            count: self.def.solids.len(),
            color: colors::PLANE,
        };
        let key = if self.input == "solids" {
            "solids"
        } else {
            self.first_key()
        };
        Flow::new(vec![first, solids], Some(key))
    }
}

impl CadCraftApp {
    /// **Thicken/Offset**: faces selected before are its faces (rule 17).
    pub(super) fn start_thicken(&mut self) {
        let pre = self.sel.clone();
        self.finish_sketch();
        self.mode = super::Mode::Normal;
        self.cancel_extrude();
        self.work_draft = None;
        self.blend_draft = None;
        self.face_sel = None;
        self.edge_sel = None;
        let mut d = ThickenDraft::new();
        for x in pre {
            self.thicken_take(&mut d, &x, None);
        }
        self.sel.clear();
        self.thicken_draft = Some(d);
    }

    /// Edit Feature of Thicken feature `k`.
    pub(super) fn thicken_edit(&mut self, k: usize) {
        let Some(Feature::BodyOp(BodyOpFeature {
            op: BodyOp::Thicken(t),
            ..
        })) = self.part().features.get(k).cloned()
        else {
            return;
        };
        self.roll_back_to(k);
        let mut d = ThickenDraft::new();
        d.input = match t.select {
            ThickenSelect::Face => "faces",
            ThickenSelect::Quilt => "quilts",
        };
        d.def = t;
        d.edit = Some(k);
        self.thicken_draft = Some(d);
    }

    /// Adds (or with a second pick removes) item `x` to the active selector;
    /// `at`: the click point on a face.
    fn thicken_take(&self, d: &mut ThickenDraft, x: &SelItem, at: Option<Point3>) {
        let body = &self.part().body;
        match (d.input, x) {
            ("faces", SelItem::Face(n)) => {
                if let Some(f) = body.find_face(n) {
                    take_face(body, &mut d.def, f, at);
                }
            }
            ("quilts", SelItem::Body(n)) | ("quilts", SelItem::Face(n))
                if self
                    .body_name_of(x)
                    .is_some_and(|b| crate::part::select::body_is_surface(body, &b)) =>
            {
                let b = self.body_name_of(x).unwrap_or_else(|| n.clone());
                match d.def.quilts.iter().position(|q| *q == b) {
                    Some(i) => {
                        d.def.quilts.remove(i);
                    }
                    None => d.def.quilts.push(b),
                }
            }
            ("solids", _) => {
                if let Some(b) = self.body_name_of(x)
                    && !crate::part::select::body_is_surface(body, &b)
                {
                    d.def.solids = if d.def.solids.contains(&b) {
                        Vec::new()
                    } else {
                        vec![b]
                    };
                }
            }
            _ => {}
        }
    }

    /// The body an item belongs to.
    fn body_name_of(&self, x: &SelItem) -> Option<String> {
        let body = &self.part().body;
        match x {
            SelItem::Body(n) => Some(n.clone()),
            SelItem::Face(n) => body
                .find_face(n)
                .and_then(|f| crate::part::select::body_of_face(body, f)),
            _ => None,
        }
    }

    /// A click in the view while Thicken/Offset is open.
    pub(super) fn thicken_click(&mut self, p: egui::Pos2, rect: egui::Rect) {
        let Some(mut d) = self.thicken_draft.clone() else {
            return;
        };
        let edge = None;
        let face = match self.plane_under(p, rect, false) {
            Some(crate::part::PlaneRef::Face(n)) => Some(n),
            _ => None,
        };
        // The point on the face (Split pieces are told apart by it).
        let at = self.camera.ray(p, rect).and_then(|(o, dir)| {
            let dir = dir.try_normalize(1e-12)?;
            let (_, t) = self.picker().pick(&o, &dir)?;
            Some(o + dir * t)
        });
        // Quilts: the surface body whose face is under the cursor (the
        // shared pickers resolve a face to a solid body only).
        let quilt = (d.input == "quilts")
            .then(|| {
                let (o, dir) = self.camera.ray(p, rect)?;
                let (f, _) = self.picker().pick(&o, &dir.try_normalize(1e-12)?)?;
                let body = &self.part().body;
                crate::part::select::body_of_face(body, f)
                    .filter(|n| crate::part::select::body_is_surface(body, n))
            })
            .flatten()
            .map(SelItem::Body);
        let item = quilt.or_else(|| {
            self.sel_item_at(p, rect, edge, face.as_deref())
                .or_else(|| face.clone().map(SelItem::Face))
        });
        if let Some(x) = item {
            self.thicken_take(&mut d, &x, at);
            // The first selector done: on to the solid of a multi-body part.
            let solids = self.part().body.solids().filter(|(_, s)| !s.open).count();
            if d.input != "solids"
                && solids > 1
                && d.def.solids.is_empty()
                && d.def.faces.len() == 1
            {
                d.input = "solids";
            }
        }
        self.thicken_draft = Some(d);
    }

    /// A body row picked in the browser (Quilts or Solids selector).
    pub(super) fn thicken_pick_body(&mut self, name: String) {
        if let Some(mut d) = self.thicken_draft.clone() {
            self.thicken_take(&mut d, &SelItem::Body(name), None);
            self.thicken_draft = Some(d);
        }
    }

    /// Makes selector `key` active.
    pub(super) fn thicken_activate(&mut self, key: &str) {
        if let Some(d) = self.thicken_draft.as_mut() {
            d.input = match key {
                "solids" => "solids",
                "quilts" => "quilts",
                _ => "faces",
            };
        }
    }

    /// The new geometry's edges (worker thread), or why it fails.
    pub(super) fn thicken_preview(&self) -> Result<Vec<Vec<Point3>>, String> {
        let Some(d) = &self.thicken_draft else {
            return Err(String::new());
        };
        if d.def.validate().is_err() {
            return Err(String::new());
        }
        let key = format!("thicken|{:?}|{:?}", d.edit, d.def);
        if let Some(r) = self.preview_ready(&key) {
            return r;
        }
        let mut trial = self.part().clone();
        let (def, edit) = (d.def.clone(), d.edit);
        self.preview_async(key, move || {
            // A thickened face that merges into the body keeps its name: faces whose place
            // changed are shown too, not only the feature's own.
            let before = face_boxes(&trial);
            let f = BodyOpFeature::new(BodyOp::Thicken(def));
            let built = match edit {
                Some(k) => trial.replace_feature(k, Feature::BodyOp(f)),
                None => trial.add_body_op(f),
            };
            built
                .map(|id| {
                    let own = format!("{id}:");
                    super::combine_split::face_edges_where(&trial, |_, face| {
                        let Some(n) = face.name.as_deref() else {
                            return false;
                        };
                        n.starts_with(&own) || !unchanged(&before, n, face)
                    })
                })
                .map_err(|e| e.to_string())
        })
    }

    /// OK (`keep_open` false) or Apply.
    pub(super) fn commit_thicken(&mut self, keep_open: bool) {
        let Some(d) = self.thicken_draft.clone() else {
            return;
        };
        let cmd = if d.edit.is_some() {
            "Edit Feature"
        } else {
            "Thicken/Offset"
        };
        // Built on a copy, on a worker when the option is on (spec 0.19 §3.3): a failed edit
        // leaves the part as it is, still rolled back to the edited feature.
        let f = BodyOpFeature::new(BodyOp::Thicken(d.def.clone()));
        let edit = d.edit;
        self.part_job(
            cmd,
            Some(cmd),
            move |part| {
                match edit {
                    Some(k) => part.replace_feature(k, Feature::BodyOp(f)),
                    None => part.add_body_op(f),
                }
                .map_err(|e| e.to_string())
            },
            move |app, built| app.thicken_done(d, keep_open, cmd, built),
        );
    }

    /// `commit_thicken` once the part is built (or not).
    fn thicken_done(
        &mut self,
        d: ThickenDraft,
        keep_open: bool,
        cmd: &'static str,
        built: Result<String, String>,
    ) {
        match built {
            Ok(_) => {
                self.file_status = None;
                self.scene_dirty = true;
                if keep_open && d.edit.is_none() {
                    let mut next = ThickenDraft::new();
                    next.def = ThickenOp {
                        faces: Vec::new(),
                        quilts: Vec::new(),
                        solids: Vec::new(),
                        ..d.def
                    };
                    self.thicken_draft = Some(next);
                } else {
                    self.thicken_draft = None;
                    self.end_feature_edit();
                    self.selection = super::Selection::Body;
                }
            }
            Err(e) => self.file_status = Some(Err(super::background::with_cmd(cmd, e))),
        }
    }

    /// Closes the command (Cancel / Esc).
    pub(super) fn cancel_thicken(&mut self) {
        if self.thicken_draft.take().is_some() {
            self.end_feature_edit();
        }
    }

    /// The status-bar prompt.
    pub(super) fn thicken_prompt(&self) -> Option<String> {
        let d = self.thicken_draft.as_ref()?;
        let f = d.flow();
        let p = f.current().map_or("", |s| s.prompt);
        let ok = if d.def.validate().is_ok() {
            ", or OK (Enter)"
        } else {
            ""
        };
        Some(format!("Thicken/Offset: {p}{ok}"))
    }

    /// The panel (Properties).
    pub(super) fn thicken_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mut d) = self.thicken_draft.clone() else {
            return;
        };
        self.panel_header(ui, Icon::Thicken, "Thicken/Offset");
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.tab, 0, "Thicken/Offset");
            ui.selectable_value(&mut d.tab, 1, "More");
        });
        ui.separator();
        let mut ev = RowEvents::default();
        if d.tab == 0 {
            psection(ui, "thicken_input", "Input Geometry", |ui| {
                plabel(ui, "Select");
                ui.horizontal(|ui| {
                    for (v, l) in [
                        (ThickenSelect::Face, "Face"),
                        (ThickenSelect::Quilt, "Quilt"),
                    ] {
                        if ui.radio(d.def.select == v, l).clicked() && d.def.select != v {
                            d.def.select = v;
                            d.def.faces.clear();
                            d.def.quilts.clear();
                            d.input = d.first_key();
                        }
                    }
                });
                ui.end_row();
                let flow = d.flow();
                for (i, s) in flow.selectors.iter().enumerate() {
                    let text = match s.key {
                        "solids" => d.def.solids.first().cloned().unwrap_or_default(),
                        "quilts" if d.def.quilts.len() == 1 => d.def.quilts[0].clone(),
                        _ if s.count > 0 => format!("{} selected", s.count),
                        _ => String::new(),
                    };
                    selector_row(ui, s, flow.active == Some(i), &text, &mut ev);
                    ui.end_row();
                }
            });
            psection(ui, "thicken_behavior", "Behavior", |ui| {
                plabel(ui, "Output");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.def.output, ThickenOutput::Solid, "Solid");
                    ui.add_enabled_ui(d.def.select == ThickenSelect::Face, |ui| {
                        ui.radio_value(&mut d.def.output, ThickenOutput::Surface, "Surface")
                            .on_disabled_hover_text("An offset surface is made from faces");
                    });
                });
                ui.end_row();
                plabel(ui, "Operation");
                ui.add_enabled_ui(d.def.output == ThickenOutput::Solid, |ui| {
                    ui.vertical(|ui| {
                        for (op, l) in [
                            (Operation::Join, "Join"),
                            (Operation::Cut, "Cut"),
                            (Operation::Intersect, "Intersect"),
                            (Operation::NewSolid, "New Solid"),
                        ] {
                            ui.radio_value(&mut d.def.operation, op, l);
                        }
                    });
                });
                ui.end_row();
                plabel(ui, "Distance");
                ui.add(ExprValue::new(&mut d.def.distance).suffix(" mm"));
                ui.end_row();
                plabel(ui, "Direction");
                ui.vertical(|ui| {
                    ui.radio_value(
                        &mut d.def.direction,
                        ThickenDirection::Direction1,
                        "Direction 1",
                    )
                    .on_hover_text("Along the faces' outward normals");
                    ui.radio_value(
                        &mut d.def.direction,
                        ThickenDirection::Direction2,
                        "Direction 2",
                    )
                    .on_hover_text("Against them (into the solid)");
                    ui.add_enabled_ui(d.def.output == ThickenOutput::Solid, |ui| {
                        ui.radio_value(
                            &mut d.def.direction,
                            ThickenDirection::Symmetric,
                            "Symmetric",
                        )
                        .on_disabled_hover_text("An offset surface goes one way");
                    });
                });
                ui.end_row();
                plabel(ui, "");
                ui.checkbox(&mut d.def.automatic_face_chain, "Automatic Face Chain")
                    .on_hover_text("A picked face brings the faces tangent to it");
                ui.end_row();
                plabel(ui, "");
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut d.def.vertical_surfaces, "Create Vertical Surfaces"),
                )
                .on_disabled_hover_text("Spec 2.14 row Create Vertical Surfaces: not built yet");
                ui.end_row();
            });
        } else {
            psection(ui, "thicken_more", "More", |ui| {
                plabel(ui, "");
                ui.checkbox(&mut d.def.automatic_blending, "Automatic Blending")
                    .on_hover_text(
                        "Smooth neighbouring faces stay smooth (the kernel offsets them together)",
                    );
                ui.end_row();
                plabel(ui, "");
                let mut approx = true;
                ui.add_enabled(
                    false,
                    egui::Checkbox::new(&mut approx, "Allow Approximation"),
                )
                .on_disabled_hover_text(
                    "Free-form faces are always fitted within the tolerance below (spec 2.14)",
                );
                ui.end_row();
                plabel(ui, "Approximation");
                ui.add_enabled_ui(false, |ui| {
                    ui.vertical(|ui| {
                        let mut a = 0usize;
                        for (i, l) in ["Mean", "Never Too Thin", "Never Too Thick"]
                            .iter()
                            .enumerate()
                        {
                            ui.radio_value(&mut a, i, *l);
                        }
                    });
                })
                .response
                .on_disabled_hover_text("Spec 2.14: the kernel fits the mean offset");
                ui.end_row();
                plabel(ui, "Tolerance");
                ui.vertical(|ui| {
                    let mut specify = d.def.tolerance.is_some();
                    ui.radio_value(&mut specify, false, "Optimized")
                        .on_hover_text(
                            "The finest of 0.01 … 1 mm that fits, at most 2 % of the distance",
                        );
                    ui.radio_value(&mut specify, true, "Specify Tolerance")
                        .on_hover_text("How far a fitted free-form face may stray (mm)");
                    match (specify, d.def.tolerance) {
                        (false, Some(_)) => d.def.tolerance = None,
                        (true, None) => d.def.tolerance = Some(0.1),
                        _ => {}
                    }
                });
                ui.end_row();
                if let Some(tol) = d.def.tolerance.as_mut() {
                    plabel(ui, "");
                    ui.add(ExprValue::new(tol).suffix(" mm"));
                    ui.end_row();
                }
            });
        }
        if let Some(k) = ev.activate {
            d.input = match k {
                "solids" => "solids",
                "quilts" => "quilts",
                _ => "faces",
            };
        }
        if let Some(k) = ev.clear {
            match k {
                "solids" => d.def.solids.clear(),
                "quilts" => d.def.quilts.clear(),
                _ => d.def.faces.clear(),
            }
        }
        let editing = d.edit.is_some();
        self.thicken_draft = Some(d.clone());
        // The preview and the buttons.
        let ready = d.def.validate().is_ok();
        let preview = self.thicken_preview();
        match &preview {
            Err(e) if e == super::PREVIEW_PENDING => {
                ui.label(e);
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(50));
            }
            Err(e) if ready && !e.is_empty() => warning_box(ui, e),
            Err(_) if !ready => {
                if let Err(e) = d.def.validate() {
                    ui.label(RichText::new(e).weak());
                }
            }
            _ => {}
        }
        let ok =
            ready && (preview.is_ok() || matches!(&preview, Err(e) if e == super::PREVIEW_PENDING));
        super::theme::panel_footer(ui, |ui| {
            if ui
                .add_enabled(
                    ok,
                    super::theme::ok_button("OK").min_size(egui::vec2(60.0, 22.0)),
                )
                .on_hover_text("Enter, Ctrl+Enter")
                .clicked()
                || super::keys::panel_ok_key(ui, ok)
            {
                self.commit_thicken(false);
            }
            if !editing
                && (ui
                    .add_enabled(
                        ok,
                        egui::Button::new("Apply").min_size(egui::vec2(60.0, 22.0)),
                    )
                    .on_hover_text("Create it and keep the command open")
                    .clicked()
                    || super::keys::panel_apply(ui, ok))
            {
                self.commit_thicken(true);
            }
            if ui
                .add(egui::Button::new("Cancel").min_size(egui::vec2(60.0, 22.0)))
                .clicked()
            {
                self.cancel_thicken();
            }
        });
    }

    /// Properties of a Thicken feature (selected in the browser).
    pub(super) fn thicken_properties(&mut self, ui: &mut egui::Ui, k: usize) {
        let Some(f) = self.part().features.get(k).cloned() else {
            return;
        };
        let Feature::BodyOp(b) = &f else {
            return;
        };
        let icon = match b.op {
            BodyOp::Thicken(_) => Icon::Thicken,
            BodyOp::DeleteFace(_) => Icon::DeleteFace,
            BodyOp::MoveBodies(_) => Icon::MoveBodies,
            BodyOp::Stitch(_) => Icon::Stitch,
            BodyOp::Patch(_) => Icon::Patch,
            BodyOp::Trim(_) => Icon::TrimSurface,
            BodyOp::Extend(_) => Icon::ExtendSurface,
            BodyOp::Ruled(_) => Icon::RuledSurface,
            BodyOp::ReplaceFace(_) => Icon::ReplaceFace,
            BodyOp::Sculpt(_) => Icon::Sculpt,
            BodyOp::CopyObject(_) => Icon::CopyObject,
            BodyOp::Emboss(_) => Icon::Emboss,
            BodyOp::Grill(_) => Icon::Grill,
            BodyOp::Boss(_) => Icon::Boss,
            BodyOp::Rest(_) => Icon::Rest,
            BodyOp::SnapFit(_) => Icon::SnapFit,
            BodyOp::RuleFillet(_) => Icon::RuleFillet,
            BodyOp::Lip(_) => Icon::Lip,
            BodyOp::Import(_) => Icon::Import,
            BodyOp::Prism(_) => Icon::InsertFrame,
            BodyOp::Axial(_) => Icon::Revolve,
            BodyOp::BoltHole(_) => Icon::Hole,
            BodyOp::DirectEdit(_) => Icon::Direct,
            BodyOp::Simplify(_) => Icon::Simplify,
            BodyOp::Freeform(_) => Icon::FfPlane,
        };
        self.panel_header(ui, icon, f.name());
        if let Some(h) = self.part().feature_health.get(f.id()) {
            warning_box(ui, h);
        }
        ui.label(b.describe());
        // A library fastener's shape comes from its table: nothing to edit here.
        let editable = !matches!(b.op, BodyOp::Axial(_) | BodyOp::BoltHole(_));
        if ui
            .add_enabled(editable, egui::Button::new("Edit Feature"))
            .on_disabled_hover_text("A library component's size comes from its table")
            .clicked()
        {
            match b.op {
                BodyOp::Thicken(_) => self.thicken_edit(k),
                BodyOp::DeleteFace(_) => self.delete_face_edit(k),
                BodyOp::MoveBodies(_) => self.move_bodies_edit(k),
                _ => self.surface_op_edit(k),
            }
        }
    }
}

/// Face `f` added to (or with a second pick removed from) the faces of
/// `def`; Automatic Face Chain brings its tangent faces along.
fn take_face(
    body: &crate::kernel::BRep,
    def: &mut ThickenOp,
    f: crate::kernel::FaceId,
    at: Option<Point3>,
) {
    let Some(r) = crate::part::shell::face_ref(body, f, at) else {
        return;
    };
    // Pieces of one name (the sectors of a revolve) are told
    // apart by the face each reference resolves to.
    let resolves = |q: &crate::part::FaceRef| {
        crate::part::shell::face_near(body, &q.face, Point3::from(q.hint))
    };
    if let Some(i) = def.faces.iter().position(|q| resolves(q) == Some(f)) {
        def.faces.remove(i);
        return;
    }
    def.faces.push(r);
    // Automatic Face Chain: the faces tangent to it come along.
    if def.automatic_face_chain {
        let mut have: Vec<_> = def.faces.iter().filter_map(resolves).collect();
        for g in crate::part::select::tangent_faces(body, f) {
            if !have.contains(&g)
                && let Some(q) = crate::part::shell::face_ref(body, g, None)
            {
                have.push(g);
                def.faces.push(q);
            }
        }
    }
}

/// Each named face's box (from its display triangles), per name.
type FaceBoxes = std::collections::HashMap<String, Vec<(Point3, Point3)>>;

fn face_box(face: &crate::kernel::Face) -> Option<(Point3, Point3)> {
    let m = face.mesh.as_ref()?;
    let mut it = m.positions.iter();
    let first = *it.next()?;
    Some(it.fold((first, first), |(lo, hi), q| {
        (
            Point3::new(lo.x.min(q.x), lo.y.min(q.y), lo.z.min(q.z)),
            Point3::new(hi.x.max(q.x), hi.y.max(q.y), hi.z.max(q.z)),
        )
    }))
}

fn face_boxes(part: &crate::part::PartDocument) -> FaceBoxes {
    let mut out = FaceBoxes::new();
    for (_, face) in part.body.faces() {
        if let (Some(n), Some(b)) = (&face.name, face_box(face)) {
            out.entry(n.clone()).or_default().push(b);
        }
    }
    out
}

/// Whether a face of this name stood in the same place before the feature.
fn unchanged(before: &FaceBoxes, name: &str, face: &crate::kernel::Face) -> bool {
    let (Some(boxes), Some((lo, hi))) = (before.get(name), face_box(face)) else {
        return false;
    };
    let tol = 1e-3 * (hi - lo).norm().max(1.0);
    boxes
        .iter()
        .any(|(a, b)| (a - lo).norm() < tol && (b - hi).norm() < tol)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::part::{
        AxisRef, OriginPlane, Output, PartDocument, ProfileRef, RevolveExtent, RevolveFeature,
        SketchOptions, SketchPlacement,
    };
    use crate::sketch::Point2;

    /// A sphere surface (radius 20) revolved 270° about Z: its sectors share
    /// face names.
    fn sphere_surface() -> PartDocument {
        let mut part = PartDocument::default();
        let opts = SketchOptions {
            auto_project_origin: false,
            ..Default::default()
        };
        let i = part
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts)
            .unwrap();
        let sk = &mut part.sketches[i].sketch;
        let c = sk.add_point(Point2::new(0.0, 0.0));
        let s = sk.add_point(Point2::new(0.0, -20.0));
        let e = sk.add_point(Point2::new(0.0, 20.0));
        sk.add_arc(c, s, e).unwrap();
        sk.add_line_between(e, s).unwrap();
        let profiles = sk
            .regions()
            .iter()
            .map(|r| ProfileRef::of(r, r.interior_point()))
            .collect();
        let mut rv = RevolveFeature::new(profiles, AxisRef::Origin(2));
        rv.extent = RevolveExtent::Angle;
        rv.angle = 270f64.to_radians();
        rv.output = Output::Surface;
        part.add_revolve(i, rv).unwrap();
        part
    }

    #[test]
    fn face_chain_takes_every_sector_of_a_surface() {
        let part = sphere_surface();
        let body = &part.body;
        // The kernel gives a whole sphere as one face or as sectors of one name.
        let n = body.faces().count();
        assert!(n >= 1, "{n} faces");
        let (f, _) = body.faces().next().unwrap();
        let mut def = ThickenOp::new();
        take_face(body, &mut def, f, None);
        // Faces of one name are all there, each resolving to its own piece.
        assert_eq!(def.faces.len(), n);
        let mut got: Vec<_> = def
            .faces
            .iter()
            .filter_map(|q| crate::part::shell::face_near(body, &q.face, Point3::from(q.hint)))
            .collect();
        got.sort();
        got.dedup();
        assert_eq!(got.len(), n);
        // A second pick of the same face removes it only.
        take_face(body, &mut def, f, None);
        assert_eq!(def.faces.len(), n - 1);
        // Without the chain one pick is one face.
        let mut one = ThickenOp::new();
        one.automatic_face_chain = false;
        take_face(body, &mut one, f, None);
        assert_eq!(one.faces.len(), 1);
    }
}
