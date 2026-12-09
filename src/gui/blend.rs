//! The Fillet and Chamfer commands (`docs/spec/2.4-fillet.md`,
//! `2.5-chamfer.md`): pick edges in the view (a second click removes one),
//! set the size, see the result as a preview, OK / Apply.

use eframe::egui::{self, Color32, Rect, Shape, Stroke};

use super::CadCraftApp;
use crate::kernel::{EdgeId, Point3, TessellationOptions};
use crate::part::{BlendFeature, EdgeRef, FilletType, VariableRadius};

/// Inventor's Select Mode of the Fillet / Chamfer edge set.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum EdgeMode {
    /// Edges one by one (with Automatic Edge Chain).
    #[default]
    Edge,
    /// A click on a face takes its loop nearest the click.
    Loop,
    /// A click on a face takes the edges where its feature meets others.
    Feature,
    /// All Edges / All Fillets / All Rounds of the body (dialog buttons).
    Solid,
}

/// The open Fillet / Chamfer command.
#[derive(Clone, Debug)]
pub(super) struct BlendDraft {
    /// The feature being defined (id and name are set on OK).
    pub def: BlendFeature,
    /// Automatic Edge Chain: a pick takes the tangentially connected edges.
    pub chain: bool,
    /// Edit Feature of this feature index (OK replaces it in place).
    pub edit: Option<usize>,
    /// The active edge set: 0 = `def.edges`, k = `def.sets[k − 1]`.
    pub set: usize,
    /// Select Mode.
    pub mode: EdgeMode,
    /// The edge under the cursor and what a click on it would take (its
    /// tangent chain with Automatic Edge Chain), lit before the click.
    pub hover: Option<(EdgeId, bool, Vec<EdgeRef>)>,
    /// The Setback tab's Vertex selector is active: clicks pick corners.
    pub corners: bool,
}

/// The status-bar prompt while the Setback row's Vertices toggle is on.
pub(super) const CORNER_PROMPT: &str = "Fillet: click corners where three or more rounded edges meet (a second click removes one); turn Vertices off to pick edges again";

impl BlendDraft {
    pub(super) fn fillet() -> Self {
        Self {
            def: BlendFeature::fillet(Vec::new(), 2.0),
            chain: true,
            edit: None,
            set: 0,
            mode: EdgeMode::Edge,
            hover: None,
            corners: false,
        }
    }

    pub(super) fn chamfer() -> Self {
        Self {
            def: BlendFeature::chamfer(Vec::new(), 1.0),
            chain: true,
            edit: None,
            set: 0,
            mode: EdgeMode::Edge,
            hover: None,
            corners: false,
        }
    }

    /// Edit Feature of blend `k`: its definition, edges and all.
    pub(super) fn editing(def: BlendFeature, k: usize) -> Self {
        Self {
            def,
            chain: true,
            edit: Some(k),
            set: 0,
            mode: EdgeMode::Edge,
            hover: None,
            corners: false,
        }
    }

    /// The active set's edges.
    pub(super) fn edges_mut(&mut self) -> &mut Vec<EdgeRef> {
        match self.set.checked_sub(1).filter(|&k| k < self.def.sets.len()) {
            Some(k) => &mut self.def.sets[k].edges,
            None => &mut self.def.edges,
        }
    }

    /// Setback tab: model vertex `name` becomes a set-back corner (with
    /// the default setback, 1.5 × the radius), or with a second pick stops
    /// being one.
    pub(super) fn pick_corner(&mut self, body: &crate::kernel::BRep, name: &str) {
        let Some(v) = body.find_vertex(name) else {
            return;
        };
        let Some(p) = body.vertex(v).map(|x| x.point) else {
            return;
        };
        let tol = 1e-6 * (1.0 + p.coords.amax());
        if let Some(k) = self
            .def
            .setbacks
            .iter()
            .position(|c| (Point3::from(c.at) - p).norm() <= tol)
        {
            self.def.remove_setback(k);
            return;
        }
        let Some(mut c) = crate::part::CornerSetback::of_vertex(body, v, 1.0) else {
            return;
        };
        // The default is 1.5 × the radius of the set whose edges meet at the
        // corner (an edge between two of its faces), else the first set's.
        let first = match self.def.kind {
            crate::part::BlendKind::Fillet { radius } => radius,
            _ => 1.0,
        };
        let at_corner = |e: &crate::part::EdgeRef| e.faces.iter().all(|f| c.faces.contains(f));
        let radius = std::iter::once((self.def.edges.as_slice(), first))
            .chain(self.def.sets.iter().map(|s| (s.edges.as_slice(), s.radius)))
            .find(|(edges, _)| edges.iter().any(at_corner))
            .map_or(first, |(_, r)| r);
        c.distance = 1.5 * radius;
        self.def.setbacks.push(c);
    }

    /// Whether faces (not edges) are picked: Loop, Feature, Full Round.
    pub(super) fn picks_faces(&self) -> bool {
        self.def.fillet_type == FilletType::FullRound
            || matches!(self.mode, EdgeMode::Loop | EdgeMode::Feature)
    }

    /// Adds `edges` (Loop / Feature / Solid) to the active set, skipping
    /// those already in any set.
    pub(super) fn add_edges(&mut self, body: &crate::kernel::BRep, edges: &[EdgeId]) {
        for &e in edges {
            if let Some(r) = crate::part::blend::edge_ref(body, e)
                && !self.contains(body, &r)
            {
                if self.def.fillet_type == FilletType::Variable {
                    self.add_variable(body, e, r);
                } else {
                    self.edges_mut().push(r);
                }
            }
        }
    }

    /// Variable: a straight edge with the current radius at both ends,
    /// starting at its first vertex.
    fn add_variable(&mut self, body: &crate::kernel::BRep, e: EdgeId, r: EdgeRef) {
        let straight = crate::part::select::edge_is_straight(body, e);
        let start = body
            .edge(e)
            .and_then(|x| body.vertex(x.start))
            .map(|v| [v.point.x, v.point.y, v.point.z]);
        let (true, Some(start)) = (straight, start) else {
            return;
        };
        let radius = match self.def.kind {
            crate::part::BlendKind::Fillet { radius } => radius,
            _ => 1.0,
        };
        self.def.variable.push(VariableRadius {
            edge: r,
            start,
            points: vec![[0.0, radius], [1.0, radius]],
        });
    }

    /// Picks model edge `e`: with Automatic Edge Chain its whole tangent
    /// chain; a pick of an edge already in the set removes its chain.
    pub(super) fn pick(&mut self, body: &crate::kernel::BRep, e: EdgeId) {
        if self.def.fillet_type == FilletType::Variable {
            // One straight edge per pick; a second pick removes it.
            let Some(r) = crate::part::blend::edge_ref(body, e) else {
                return;
            };
            let same = |a: &EdgeRef| {
                let (mut x, mut y) = (a.faces.clone(), r.faces.clone());
                x.sort();
                y.sort();
                x == y
            };
            match self.def.variable.iter().position(|v| same(&v.edge)) {
                Some(k) => {
                    self.def.variable.remove(k);
                }
                None => self.add_variable(body, e, r),
            }
            return;
        }
        let refs = self.takes(body, e);
        let Some(first) = refs.first().cloned() else {
            return;
        };
        let present = self.contains(body, &first);
        for r in refs {
            if self.contains(body, &r) == present {
                self.toggle(body, r);
            }
        }
    }

    /// What a pick of model edge `e` takes: with Automatic Edge Chain its
    /// tangent chain (same convexity), else the edge alone.
    pub(super) fn takes(&self, body: &crate::kernel::BRep, e: EdgeId) -> Vec<EdgeRef> {
        if let Some((h, chain, refs)) = &self.hover
            && *h == e
            && *chain == self.chain
        {
            return refs.clone();
        }
        if self.chain && self.def.fillet_type != FilletType::Variable {
            crate::part::blend::tangent_chain(body, e)
        } else {
            crate::part::blend::edge_ref(body, e).into_iter().collect()
        }
    }

    /// Keeps [`Self::hover`] on the edge under the cursor (worked out once
    /// per edge, not per frame).
    pub(super) fn set_hover(&mut self, body: &crate::kernel::BRep, e: Option<EdgeId>) {
        match e {
            None => self.hover = None,
            Some(e)
                if self
                    .hover
                    .as_ref()
                    .is_some_and(|(h, c, _)| *h == e && *c == self.chain) => {}
            Some(e) => {
                self.hover = None;
                let refs = self.takes(body, e);
                self.hover = Some((e, self.chain, refs));
            }
        }
    }

    /// Adds what a pick of `e` takes (an edge selected before the command),
    /// without removing anything already in the set.
    pub(super) fn add_taken(&mut self, body: &crate::kernel::BRep, e: EdgeId) {
        for r in self.takes(body, e) {
            if !self.contains(body, &r) {
                self.edges_mut().push(r);
            }
        }
    }

    /// Whether edge `r` is in any set (the same two faces and the same run of
    /// edges between them: a round's two floor arcs are two edges).
    pub(super) fn contains(&self, body: &crate::kernel::BRep, r: &EdgeRef) -> bool {
        self.def
            .all_edges()
            .iter()
            .any(|a| crate::part::blend::same_edge(body, a, r))
    }

    /// Adds the edge, or removes it when it is already in the active set.
    pub(super) fn toggle(&mut self, body: &crate::kernel::BRep, r: EdgeRef) {
        let edges = self.edges_mut();
        if let Some(k) = edges
            .iter()
            .position(|a| crate::part::blend::same_edge(body, a, &r))
        {
            edges.remove(k);
        } else if !self.contains(body, &r) {
            self.edges_mut().push(r);
        }
    }
}

impl CadCraftApp {
    /// Starts Fillet (`chamfer` false) or Chamfer, with `edge` already in
    /// the set (from the edge's suggestion bar).
    pub(super) fn start_blend(&mut self, chamfer: bool, edge: Option<EdgeId>) {
        self.finish_sketch();
        self.mode = super::Mode::Normal;
        self.cancel_extrude();
        self.work_draft = None;
        let mut d = if chamfer {
            BlendDraft::chamfer()
        } else {
            BlendDraft::fillet()
        };
        self.preset_start(d.def.command(), &mut d.def);
        if let Some(e) = edge {
            d.pick(&self.part().body, e);
        }
        // Edges selected beforehand (Ctrl/Shift, box, Select Tangencies).
        for x in std::mem::take(&mut self.sel) {
            if let super::select::SelItem::Edge(e) = x
                && Some(e) != edge
            {
                d.add_taken(&self.part().body, e);
            }
        }
        self.face_sel = None;
        self.edge_sel = None;
        self.blend_draft = Some(d);
    }

    /// Loop / Feature / Full Round: a click on face `name` at `at` (screen).
    pub(super) fn blend_face_pick(&mut self, name: &str, at: egui::Pos2, rect: Rect) {
        let body = self.part().body.clone();
        let Some(f) = body.find_face(name) else {
            return;
        };
        let Some(d) = self.blend_draft.as_ref() else {
            return;
        };
        if d.def.fillet_type == FilletType::FullRound {
            if let Some(d) = self.blend_draft.as_mut() {
                d.def.full_round = Some(name.to_owned());
            }
            return;
        }
        let edges = match d.mode {
            EdgeMode::Loop => {
                // The clicked point on the face: the loop nearest to it.
                let Some((o, dir)) = self.camera.ray(at, rect) else {
                    return;
                };
                let Some(dir) = dir.try_normalize(1e-12) else {
                    return;
                };
                let Some((_, t)) = self.picker().pick(&o, &dir) else {
                    return;
                };
                crate::part::select::loop_edges(&body, f, o + dir * t)
            }
            EdgeMode::Feature => match crate::part::select::feature_id_of_face(name) {
                Some(id) => crate::part::select::feature_edges(&body, id),
                None => Vec::new(),
            },
            _ => Vec::new(),
        };
        if let Some(d) = self.blend_draft.as_mut() {
            d.add_edges(&body, &edges);
        }
    }

    /// Select Mode Solid: All Edges / All Fillets / All Rounds of every body.
    pub(super) fn blend_solid_pick(&mut self, which: crate::part::select::SolidEdges) {
        let body = self.part().body.clone();
        let edges = crate::part::select::solid_edges(&body, None, which);
        if let Some(d) = self.blend_draft.as_mut() {
            d.add_edges(&body, &edges);
        }
    }

    /// Model edges of the current body that an edge reference stands for
    /// (for highlighting the set): the edges between the two named faces
    /// nearest to its hint, or all of them for a circular edge.
    pub(super) fn edges_of_ref(&self, r: &EdgeRef) -> Vec<EdgeId> {
        // Asked for every picked edge every frame while the command is open: kept per body.
        let key = (self.body_key(), format!("{:?}", r));
        if let Some(found) = EDGES_OF_REF.with(|c| c.borrow().get(&key).cloned()) {
            return found;
        }
        let found = self.find_edges_of_ref(r);
        EDGES_OF_REF.with(|c| {
            let mut c = c.borrow_mut();
            // One body at a time: a new body's references replace the old ones.
            if c.keys().next().is_some_and(|(b, _)| *b != key.0) {
                c.clear();
            }
            c.insert(key, found.clone());
        });
        found
    }

    fn find_edges_of_ref(&self, r: &EdgeRef) -> Vec<EdgeId> {
        let _t = super::frame_trace::span("edges of ref");
        let body = &self.part().body;
        let (m0, m1) = (
            crate::part::blend::face_matcher(body, &r.faces[0]),
            crate::part::blend::face_matcher(body, &r.faces[1]),
        );
        let name = |f: crate::kernel::FaceId| body.face(f).and_then(|x| x.name.as_deref());
        let picker = self.picker();
        let shared: Vec<EdgeId> = body
            .edges()
            .map(|(e, _)| e)
            .filter(|&e| {
                let fs = picker.faces_of(e);
                fs.iter().any(|&f| m0(name(f))) && fs.iter().any(|&f| m1(name(f)))
            })
            .collect();
        let straight: Vec<EdgeId> = shared
            .iter()
            .copied()
            .filter(|&e| body.edge_direction(e).is_some())
            .collect();
        // Straight edges between planar faces: those on the line through
        // the hint (one run); otherwise (circles, facets) all of them.
        let hint = Point3::from(r.hint);
        let on_line: Vec<EdgeId> = straight
            .iter()
            .copied()
            .filter(|&e| {
                let Some(x) = body.edge(e) else { return false };
                let (Some(a), Some(b)) = (body.vertex(x.start), body.vertex(x.end)) else {
                    return false;
                };
                let d = (b.point - a.point).normalize();
                let off = hint - a.point;
                (off - d * off.dot(&d)).norm() < 1e-3
            })
            .collect();
        // A curved (faceted) face: the whole circle.
        let curved = shared.iter().any(|&e| {
            picker
                .faces_of(e)
                .into_iter()
                .any(|f| body.face(f).is_some_and(|x| x.facet_of.is_some()))
        });
        if on_line.is_empty() || curved {
            // Only the run the hint is on: a round's two floor arcs share their faces.
            let run: Vec<EdgeId> = shared
                .iter()
                .copied()
                .filter(|&e| {
                    crate::part::blend::edge_ref(body, e)
                        .is_some_and(|x| crate::part::blend::same_edge(body, &x, r))
                })
                .collect();
            if run.is_empty() { shared } else { run }
        } else {
            on_line
        }
    }

    /// The preview of the open command: edges of the result's new faces,
    /// or why it cannot be built (cached by the definition).
    pub(super) fn blend_preview(&self) -> Result<Vec<Vec<Point3>>, String> {
        let Some(d) = &self.blend_draft else {
            return Err(String::new());
        };
        if !d.def.has_input() {
            return Err(if d.def.fillet_type == FilletType::FullRound {
                "select the middle face".into()
            } else {
                "select edges".into()
            });
        }
        let key = format!("blend|{:?}|{:?}", d.edit, d.def);
        // Cached or still computing: no copy of the part this frame.
        if let Some(r) = self.preview_ready(&key) {
            return r;
        }
        let mut trial = self.part().clone();
        let (def, edit) = (d.def.clone(), d.edit);
        self.preview_async(key, move || {
            let built = match edit {
                Some(k) => trial.replace_feature(k, crate::part::Feature::Blend(def)),
                None => trial.add_blend(def),
            };
            built
                .map(|id| Self::feature_polylines(&trial, &id))
                .map_err(|e| e.to_string())
        })
    }

    /// Draws the picked edges (blue) and the one under the cursor (green).
    pub(super) fn draw_blend_edges(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        hover: Option<EdgeId>,
        face_hover: Option<&str>,
    ) {
        let Some(d) = &self.blend_draft else { return };
        let _t = super::frame_trace::span("blend edges");
        let body = &self.part().body;
        let opts = TessellationOptions::default();
        let line = |e: EdgeId, color: Color32| {
            if let Ok(pts) = body.sample_edge(e, &opts) {
                self.draw_visible_polyline(painter, rect, &pts, Stroke::new(4.0, color));
            }
        };
        // The active set blue, the others grey-blue.
        let active: Vec<EdgeRef> = match d.set.checked_sub(1) {
            Some(k) => d
                .def
                .sets
                .get(k)
                .map(|s| s.edges.clone())
                .unwrap_or_default(),
            None => d.def.edges.clone(),
        };
        for r in d.def.all_edges() {
            let col = if active.contains(&r) || d.def.fillet_type == FilletType::Variable {
                crate::gui::theme::canvas().selected_edge
            } else {
                Color32::from_rgb(110, 140, 190)
            };
            for e in self.edges_of_ref(&r) {
                line(e, col);
            }
        }
        // Full Round: the middle face's outline.
        if let Some(name) = &d.def.full_round
            && let Some(f) = body.find_face(name)
        {
            for e in crate::part::select::edges_of_face(body, f) {
                line(e, crate::gui::theme::canvas().selected_edge);
            }
        }
        if let Some(e) = hover {
            // What a click takes: the whole tangent chain with Automatic Edge Chain.
            if let Some((h, _, refs)) = &d.hover
                && *h == e
            {
                for r in refs {
                    for x in self.edges_of_ref(r) {
                        line(x, crate::gui::theme::hover_edge());
                    }
                }
            }
            line(e, crate::gui::theme::hover_edge());
        }
        // A face under the cursor (Loop / Feature / Full Round): its outline.
        if let Some(f) = face_hover.and_then(|n| body.find_face(n)) {
            for e in crate::part::select::edges_of_face(body, f) {
                line(e, crate::gui::theme::hover_edge());
            }
        }
        if let Ok(edges) = self.blend_preview() {
            let stroke = Stroke::new(2.0, Color32::from_rgb(230, 120, 20));
            for e in edges {
                let pts: Vec<_> = e
                    .iter()
                    .filter_map(|p| self.camera.project(p, rect))
                    .collect();
                painter.add(Shape::line(pts, stroke));
            }
        }
    }

    /// The Setback tab's corners: each picked vertex marked in the
    /// selector's colour with its number, the vertex under the cursor lit
    /// (rule 23).
    pub(super) fn draw_blend_corners(
        &self,
        painter: &egui::Painter,
        rect: Rect,
        hover: Option<&str>,
    ) {
        let Some(d) = &self.blend_draft else { return };
        let sel = crate::gui::theme::canvas().selected_edge;
        for (k, c) in d.def.setbacks.iter().enumerate() {
            if let Some(s) = self.camera.project(&Point3::from(c.at), rect) {
                painter.circle_filled(s, 5.0, sel);
                painter.circle_stroke(s, 7.0, Stroke::new(1.5, sel));
                // The corner's number on a label beside the dot, as in the
                // panel's Corner rows.
                let scheme = crate::gui::theme::canvas();
                let galley = painter.layout_no_wrap(
                    format!("{}", k + 1),
                    egui::FontId::proportional(13.0),
                    scheme.label_text,
                );
                let at = s + egui::vec2(10.0, -10.0 - galley.size().y);
                let r = egui::Rect::from_min_size(at, galley.size()).expand2(egui::vec2(4.0, 2.0));
                painter.rect_filled(r, 3.0, scheme.label_fill);
                painter.rect_stroke(r, 3.0, Stroke::new(1.0, sel), egui::StrokeKind::Inside);
                painter.galley(at, galley, scheme.label_text);
            }
        }
        if let Some(p) = hover
            .and_then(|n| self.part().body.find_vertex(n))
            .and_then(|v| self.part().body.vertex(v).map(|x| x.point))
            && let Some(s) = self.camera.project(&p, rect)
        {
            painter.circle_filled(s, 5.0, crate::gui::theme::hover_edge());
        }
    }

    /// OK (`keep_open` false) or Apply: adds the feature.
    pub(super) fn commit_blend(&mut self, keep_open: bool) {
        let Some(mut d) = self.blend_draft.clone() else {
            return;
        };
        let cmd = if d.edit.is_some() {
            "Edit Feature"
        } else {
            d.def.command()
        };
        self.preset_stamp(d.def.command(), &mut d.def);
        // Built on a copy, on a worker when the option is on (spec 0.19 §3.3): a failed edit
        // leaves the part as it is, still rolled back to the edited feature.
        let (edit, def) = (d.edit, d.def.clone());
        self.part_job(
            cmd,
            Some(cmd),
            move |part| {
                match edit {
                    Some(k) => part.replace_feature(k, crate::part::Feature::Blend(def)),
                    None => part.add_blend(def),
                }
                .map_err(|e| e.to_string())
            },
            move |app, built| {
                if built.is_ok() {
                    app.file_status = None;
                    app.preset_used(d.def.command(), &d.def, d.edit.is_none());
                }
                match built {
                    Ok(_) if d.edit.is_some() => {
                        app.scene_dirty = true;
                        app.blend_draft = None;
                        app.selection = super::Selection::Body;
                    }
                    Ok(_) => {
                        app.scene_dirty = true;
                        if keep_open {
                            let mut next = d;
                            next.def.edges.clear();
                            next.def.sets.clear();
                            next.def.variable.clear();
                            next.def.full_round = None;
                            next.set = 0;
                            next.hover = None;
                            app.blend_draft = Some(next);
                        } else {
                            app.blend_draft = None;
                            app.selection = super::Selection::Body;
                        }
                    }
                    Err(e) => app.file_status = Some(Err(super::background::with_cmd(cmd, e))),
                }
            },
        );
    }
}

/// The direction on face `name` square to the edge (unit tangent `t`) at
/// `p`, pointing into the face, and the face's outward normal there (from
/// its display mesh: the nearest vertex, the side its vertices lie on).
fn into_face(
    body: &crate::kernel::BRep,
    name: &str,
    p: Point3,
) -> Option<(crate::kernel::Vector3, Vec<Point3>)> {
    let mut best: Option<(f64, crate::kernel::Vector3)> = None;
    let mut pts = Vec::new();
    for (_, f) in body
        .faces()
        .filter(|(_, f)| f.name.as_deref() == Some(name))
    {
        let Some(m) = &f.mesh else { continue };
        for (q, n) in m.positions.iter().zip(&m.normals) {
            let d = (q - p).norm();
            if best.as_ref().is_none_or(|b| d < b.0) {
                best = Some((d, *n));
            }
            pts.push(*q);
        }
    }
    best.map(|(_, n)| (n, pts))
}

impl CadCraftApp {
    /// The arrows of the open Fillet / Chamfer (`handles_for`); a drag sets
    /// the value (`ManipOwner::Blend`).
    pub(super) fn blend_handles(&self) -> Vec<crate::gui::manip::Handle> {
        match &self.blend_draft {
            Some(d) => handles_for(&self.part().body, d),
            None => Vec::new(),
        }
    }
}

/// On the first edge of the active set, along the face(s) square to the
/// edge, as long as the radius / distance(s).
fn handles_for(body: &crate::kernel::BRep, d: &BlendDraft) -> Vec<crate::gui::manip::Handle> {
    use crate::gui::manip::{DragGeom, Handle};
    use crate::part::{BlendKind, ChamferMethod};
    let edges = if d.set == 0 {
        &d.def.edges
    } else {
        match d.def.sets.get(d.set - 1) {
            Some(s) => &s.edges,
            None => return Vec::new(),
        }
    };
    let Some(e) = edges.first() else {
        return Vec::new();
    };
    let p = Point3::from(e.hint);
    let (Some((na, pa)), Some((nb, pb))) = (
        into_face(body, &e.faces[0], p),
        into_face(body, &e.faces[1], p),
    ) else {
        return Vec::new();
    };
    let t = na.cross(&nb);
    if t.norm() < 1e-6 {
        return Vec::new(); // tangent faces: no corner to size
    }
    // On face `n` (its points `pts`): square to the edge, into the face.
    let along = |n: &crate::kernel::Vector3, pts: &[Point3]| {
        let mut dir = t.cross(n).normalize();
        let side: f64 = pts.iter().map(|q| (q - p).dot(&dir)).sum();
        if side < 0.0 {
            dir = -dir;
        }
        dir
    };
    let arrow = |field: &'static str, dir: crate::kernel::Vector3, v: f64| Handle {
        field,
        path: vec![p, p + dir * v],
        grip: p + dir * v,
        geom: DragGeom::Linear {
            origin: p,
            dir,
            scale: 1.0,
        },
        arrow: Some(dir),
        angle: false,
        signed: false,
    };
    let (da, db) = (along(&na, &pa), along(&nb, &pb));
    match &d.def.kind {
        BlendKind::Fillet { radius } => {
            if matches!(
                d.def.fillet_type,
                FilletType::Variable | FilletType::FullRound
            ) {
                return Vec::new();
            }
            let (field, r) = if d.set == 0 {
                ("radius", *radius)
            } else {
                let Some(s) = d.def.sets.get(d.set - 1) else {
                    return Vec::new();
                };
                let Some(f) = crate::part::params::SET_RADII.get(d.set - 1) else {
                    return Vec::new();
                };
                (*f, s.radius)
            };
            vec![arrow(field, da, r)]
        }
        BlendKind::Chamfer {
            method,
            distance,
            distance2,
            flip,
            ..
        } => {
            let (first, second) = if *flip { (db, da) } else { (da, db) };
            match method {
                ChamferMethod::Distance => {
                    vec![arrow("distance", da, *distance)]
                }
                ChamferMethod::TwoDistances => vec![
                    arrow("distance", first, *distance),
                    arrow("distance2", second, *distance2),
                ],
                ChamferMethod::DistanceAngle => vec![arrow("distance", first, *distance)],
            }
        }
    }
}

#[cfg(test)]
mod handle_tests {
    use super::*;
    use crate::part::PartDocument;

    /// The radius arrow of a box edge lies on one of its faces, square to
    /// the edge, as long as the radius; a chamfer with two distances has
    /// one arrow on each face.
    #[test]
    fn arrows_of_a_box_edge() {
        let part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        // Top / Front edge: y = 0, z = 20, along x.
        let e = EdgeRef {
            faces: ["Box1:Top".into(), "Box1:Front".into()],
            hint: [20.0, 0.0, 20.0],
        };
        let mut d = BlendDraft::fillet();
        d.def.edges.push(e.clone());
        if let crate::part::BlendKind::Fillet { radius } = &mut d.def.kind {
            *radius = 3.0;
        }
        let hs = handles_for(&part.body, &d);
        assert_eq!(hs.len(), 1);
        let h = &hs[0];
        assert_eq!(h.field, "radius");
        let tip = h.grip;
        // On the top face (z = 20), 3 mm into it (y = 3).
        assert!(
            (tip.z - 20.0).abs() < 1e-6 && (tip.y - 3.0).abs() < 1e-6,
            "{tip:?}"
        );
        let mut c = BlendDraft::chamfer();
        c.def.edges.push(e);
        if let crate::part::BlendKind::Chamfer {
            method,
            distance,
            distance2,
            ..
        } = &mut c.def.kind
        {
            *method = crate::part::ChamferMethod::TwoDistances;
            *distance = 2.0;
            *distance2 = 4.0;
        }
        let hs = handles_for(&part.body, &c);
        assert_eq!(hs.len(), 2);
        let (a, b) = (hs[0].grip, hs[1].grip);
        assert!(
            (a.y - 2.0).abs() < 1e-6 && (a.z - 20.0).abs() < 1e-6,
            "{a:?}"
        );
        assert!((b.z - 16.0).abs() < 1e-6 && b.y.abs() < 1e-6, "{b:?}");
    }

    /// Automatic Edge Chain: a pick of one top edge of a box with rounded vertical
    /// edges takes the whole rim (4 lines, 4 arcs), lit before the click; a second
    /// pick removes it; off, the pick takes the edge alone. An edge selected before
    /// the command is expanded the same way.
    #[test]
    fn automatic_edge_chain_takes_the_rim() {
        use crate::part::blend::edge_ref;
        let mut part = PartDocument::with_box("Box1", [40.0, 30.0, 20.0]).unwrap();
        let vertical: Vec<EdgeRef> = part
            .body
            .edges()
            .filter_map(|(e, _)| edge_ref(&part.body, e))
            .filter(|r| r.hint[2] > 1.0 && r.hint[2] < 19.0)
            .collect();
        assert_eq!(vertical.len(), 4);
        part.add_blend(BlendFeature::fillet(vertical, 4.0)).unwrap();
        let body = &part.body;
        let Some(top_front) = body.edges().map(|(e, _)| e).find(|&e| {
            edge_ref(body, e)
                .is_some_and(|r| (r.hint[2] - 20.0).abs() < 1e-6 && r.hint[1].abs() < 1e-6)
        }) else {
            panic!("no top front edge");
        };
        let mut d = BlendDraft::fillet();
        d.set_hover(body, Some(top_front));
        assert_eq!(d.hover.as_ref().map(|h| h.2.len()), Some(8));
        d.pick(body, top_front);
        assert_eq!(d.def.edges.len(), 8);
        d.pick(body, top_front);
        assert!(d.def.edges.is_empty());
        d.chain = false;
        d.set_hover(body, Some(top_front));
        assert_eq!(d.hover.as_ref().map(|h| h.2.len()), Some(1));
        d.pick(body, top_front);
        assert_eq!(d.def.edges.len(), 1);
        let mut c = BlendDraft::chamfer();
        c.add_taken(body, top_front);
        c.add_taken(body, top_front);
        assert_eq!(c.def.edges.len(), 8);
    }
}

thread_local! {
    /// [`CadCraftApp::edges_of_ref`] by (body key, reference).
    static EDGES_OF_REF: std::cell::RefCell<
        std::collections::HashMap<(String, String), Vec<EdgeId>>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}
