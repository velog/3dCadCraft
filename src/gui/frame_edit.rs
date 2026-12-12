//! Editing a frame (`docs/spec/6.1-frame-generator.md` §3.3, §3.9): the
//! frame's browser node (members, end treatments), the members' right-click
//! menu (rule 17), Edit / Delete of one end treatment, Change's OK and
//! deleting members.

use super::CadCraftApp;
use super::asm_planned::AsmPlanned;
use super::icons::Icon;
use super::part_planned::PartDialog;
use crate::assembly::frame::{self, Treatment};
use crate::document::{DocumentData, Project};
use crate::part::frame::Library;
use eframe::egui;

/// What a row of the frame's browser node asked for.
pub(super) enum FrameCmd {
    Select(Vec<u32>, bool),
    Start(AsmPlanned, Vec<u32>),
    EditTreatment(u32, usize),
    DeleteTreatment(u32, usize),
    DeleteMembers(Vec<u32>),
    DeleteCap(u32),
    EditCap(u32),
    Retype(u32, usize, frame::CornerType),
    EditMembers(Vec<u32>),
    Orient(Vec<u32>, OrientEdit),
    /// Selects every occurrence of a pattern in the frame (sources and copies).
    SelectPattern(Vec<u32>),
    /// Deletes a pattern of the frame assembly with its copies.
    DeletePattern(u32),
}

/// A change of members' placement from their Position menu (spec 6.1 §3.9).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum OrientEdit {
    Anchor(frame::Anchor),
    Rotate90,
    Mirror,
    Flip,
    Reset,
}

impl OrientEdit {
    /// `o` after the change.
    fn apply(self, o: frame::Orientation) -> frame::Orientation {
        match self {
            OrientEdit::Anchor(anchor) => frame::Orientation { anchor, ..o },
            OrientEdit::Rotate90 => frame::Orientation {
                angle: (o.angle + std::f64::consts::FRAC_PI_2) % std::f64::consts::TAU,
                ..o
            },
            OrientEdit::Mirror => frame::Orientation {
                mirror: !o.mirror,
                ..o
            },
            OrientEdit::Flip => frame::Orientation { flip: !o.flip, ..o },
            OrientEdit::Reset => frame::Orientation::default(),
        }
    }
}

use super::frame_list::ANCHOR_NAMES;

/// A frame's browser node: id, name, members (occurrence, name).
type FrameNode = (u32, String, Vec<(u32, String)>);

/// The commands a frame member offers (Inventor's *Frame Generator* menu).
const MEMBER_COMMANDS: &[AsmPlanned] = &[
    AsmPlanned::FrameChange,
    AsmPlanned::Miter,
    AsmPlanned::CornerJoint,
    AsmPlanned::TrimExtend,
    AsmPlanned::Notch,
    AsmPlanned::LengthenShorten,
    AsmPlanned::RemoveEndTreatments,
    AsmPlanned::FrameMemberInfo,
    AsmPlanned::BeamColumn,
];

impl CadCraftApp {
    /// The frame nodes of the browser: each frame's members, then its end
    /// treatments.
    pub(super) fn frame_rows(&mut self, ui: &mut egui::Ui, cmds: &mut Vec<FrameCmd>) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let frames: Vec<FrameNode> = a
            .frames
            .iter()
            .map(|f| {
                let members = f
                    .members
                    .iter()
                    .filter_map(|m| a.find(m.occurrence).map(|o| (o.id, o.name.clone())))
                    .collect();
                (f.id, f.name.clone(), members)
            })
            .collect();
        let caps: Vec<(u32, String)> = a
            .frames
            .iter()
            .flat_map(|f| &f.caps)
            .filter_map(|c| a.find(c.occurrence).map(|o| (c.occurrence, o.name.clone())))
            .collect();
        // The frame's own Pattern Components, listed in the parent too
        // (spec 6.1 §3.14): name, every occurrence, element count.
        let patterns: Vec<(u32, String, Vec<u32>, usize)> = if self.frame_occ().is_some() {
            a.patterns
                .iter()
                .map(|p| {
                    let ids = p
                        .sources
                        .iter()
                        .chain(p.elements.iter().flat_map(|e| e.occurrences.iter()))
                        .copied()
                        .collect();
                    (p.id, p.name.clone(), ids, p.elements.len() + 1)
                })
                .collect()
        } else {
            Vec::new()
        };
        // Copies and mirrors of members made from the parent (spec 6.1
        // §3.14): occurrences of the frame that are no member, cap, skeleton
        // reference or pattern copy.
        let others: Vec<(u32, String)> = if self.frame_occ().is_some() {
            let taken: Vec<u32> = a
                .frames
                .iter()
                .flat_map(|f| {
                    f.members
                        .iter()
                        .map(|m| m.occurrence)
                        .chain(f.caps.iter().map(|c| c.occurrence))
                })
                .collect();
            a.occurrences
                .iter()
                .filter(|o| {
                    o.visible || o.bom != Some(crate::document::iprops::BomStructure::Reference)
                })
                .filter(|o| !taken.contains(&o.id) && !a.is_element(o.id))
                .map(|o| (o.id, o.name.clone()))
                .collect()
        } else {
            Vec::new()
        };
        let selected = self.frame_selected();
        let sub_selected: Vec<u32> = match self.frame_occ() {
            Some(f) => self
                .asm
                .sub
                .iter()
                .filter_map(|s| match s {
                    super::asm_select::AsmSub::Part { occurrence, sub }
                        if *occurrence == f && sub.len() == 1 =>
                    {
                        Some(sub[0])
                    }
                    _ => None,
                })
                .collect(),
            None => Vec::new(),
        };
        let holder = self
            .frame_occ()
            .and_then(|f| self.assembly()?.find(f).map(|o| o.name.clone()));
        let skeleton: Vec<String> = a
            .occurrences
            .iter()
            .filter(|o| {
                o.bom == Some(crate::document::iprops::BomStructure::Reference) && !o.visible
            })
            .map(|o| o.name.clone())
            .collect();
        // Members lying on another one (spec 6.1 §3.1a): a warning on each,
        // and each member's placement when it is not the default.
        let overlaps = self.frame_overlaps();
        let place_of: std::collections::HashMap<u32, String> = a
            .frames
            .iter()
            .flat_map(|f| &f.members)
            .filter(|m| m.orientation != frame::Orientation::default())
            .map(|m| (m.occurrence, placement_text(&m.orientation)))
            .collect();
        let name_of = |id: u32| {
            a.find(id)
                .map_or_else(|| format!("{id}"), |o| o.name.clone())
        };
        let warn_of: std::collections::HashMap<u32, String> = {
            let mut w: std::collections::HashMap<u32, Vec<String>> = Default::default();
            for (x, y) in &overlaps {
                w.entry(*x).or_default().push(name_of(*y));
                w.entry(*y).or_default().push(name_of(*x));
            }
            w.into_iter()
                .map(|(k, v)| (k, format!("Lies on {} (overlapping members)", v.join(", "))))
                .collect()
        };
        let rows: Vec<(u32, usize, String, Vec<u32>)> = frame::treatment_rows(a)
            .into_iter()
            .map(|(f, i, name, t)| (f, i, name, t.members()))
            .collect();
        for (fid, fname, members) in frames {
            let all: Vec<u32> = members.iter().map(|m| m.0).collect();
            let on = !all.is_empty() && all.iter().all(|i| selected.contains(i));
            let fname = holder.clone().unwrap_or(fname);
            super::panels::tree_fold(ui, ui.make_persistent_id(("asm_frame", fid)), true)
                .show_header(ui, |ui| {
                    super::panels::tree_icon(ui, Icon::InsertFrame);
                    let r = ui.selectable_label(on, &fname);
                    if r.clicked() {
                        cmds.push(FrameCmd::Select(all.clone(), false));
                    }
                    r.context_menu(|ui| {
                        if ui.button("Edit Frame...").clicked() {
                            cmds.push(FrameCmd::EditMembers(all.clone()));
                            ui.close();
                        }
                        if ui.button("Position and Corners...").clicked() {
                            cmds.push(FrameCmd::Start(AsmPlanned::EditFrame, all.clone()));
                            ui.close();
                        }
                        if ui.button("Change").clicked() {
                            cmds.push(FrameCmd::Start(AsmPlanned::FrameChange, all.clone()));
                            ui.close();
                        }
                        if ui.button("Delete").clicked() {
                            cmds.push(FrameCmd::DeleteMembers(all.clone()));
                            ui.close();
                        }
                    });
                })
                .body(|ui| {
                    for (id, name) in &members {
                        ui.horizontal(|ui| {
                            super::panels::tree_icon(ui, Icon::Part);
                            let r = ui.selectable_label(selected.contains(id), name);
                            if r.clicked() {
                                let add = ui.input(|i| i.modifiers.command || i.modifiers.shift);
                                cmds.push(FrameCmd::Select(vec![*id], add));
                            }
                            // Inventor: double-click a member = Edit with Frame Generator.
                            if r.double_clicked() {
                                cmds.push(FrameCmd::EditMembers(vec![*id]));
                            }
                            if r.hovered() {
                                self.frame_tree_hover(*id);
                            }
                            r.context_menu(|ui| {
                                let ids = if selected.contains(id) {
                                    selected.clone()
                                } else {
                                    vec![*id]
                                };
                                member_menu(ui, &ids, cmds);
                            });
                            if let Some(w) = warn_of.get(id) {
                                ui.colored_label(super::theme::tokens().warning, "! overlaps")
                                    .on_hover_text(w);
                            }
                            if let Some(t) = place_of.get(id) {
                                ui.label(egui::RichText::new(t).weak().small())
                                    .on_hover_text("Its placement on the line (Position menu)");
                            }
                        });
                    }
                    if !skeleton.is_empty() {
                        super::panels::tree_fold(
                            ui,
                            ui.make_persistent_id(("asm_frame_skeleton", fid)),
                            false,
                        )
                        .show_header(ui, |ui| {
                            super::panels::tree_icon(ui, Icon::Part);
                            ui.label("Skeleton");
                        })
                        .body(|ui| {
                            for n in &skeleton {
                                ui.horizontal(|ui| {
                                    super::panels::tree_icon(ui, Icon::Part);
                                    ui.label(egui::RichText::new(n).weak());
                                });
                            }
                        });
                    }
                    if !caps.is_empty() {
                        super::panels::tree_fold(
                            ui,
                            ui.make_persistent_id(("asm_frame_caps", fid)),
                            true,
                        )
                        .show_header(ui, |ui| {
                            super::panels::tree_icon(ui, Icon::EndCap);
                            ui.label("End Caps");
                        })
                        .body(|ui| {
                            for (c, n) in &caps {
                                ui.horizontal(|ui| {
                                    super::panels::tree_icon(ui, Icon::Part);
                                    let r = ui.selectable_label(false, n);
                                    if r.double_clicked() {
                                        cmds.push(FrameCmd::EditCap(*c));
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button("Edit with Frame Generator").clicked() {
                                            cmds.push(FrameCmd::EditCap(*c));
                                            ui.close();
                                        }
                                        if ui.button("Delete").clicked() {
                                            cmds.push(FrameCmd::DeleteCap(*c));
                                            ui.close();
                                        }
                                    });
                                });
                            }
                        });
                    }
                    for (id, name) in &others {
                        ui.horizontal(|ui| {
                            super::panels::tree_icon(ui, Icon::Part);
                            let r = ui
                                .selectable_label(sub_selected.contains(id), name)
                                .on_hover_text("A copy in the frame assembly (not a member)");
                            if r.clicked() {
                                cmds.push(FrameCmd::SelectPattern(vec![*id]));
                            }
                            if r.hovered() {
                                self.frame_tree_hover(*id);
                            }
                        });
                    }
                    for (pid, pname, ids, n) in &patterns {
                        ui.horizontal(|ui| {
                            super::panels::tree_icon(ui, Icon::AsmPattern);
                            let on =
                                !ids.is_empty() && ids.iter().all(|i| sub_selected.contains(i));
                            let r = ui
                                .selectable_label(on, pname)
                                .on_hover_text(format!("{n} elements of frame members"));
                            if r.clicked() {
                                cmds.push(FrameCmd::SelectPattern(ids.clone()));
                            }
                            r.context_menu(|ui| {
                                if ui.button("Delete").clicked() {
                                    cmds.push(FrameCmd::DeletePattern(*pid));
                                    ui.close();
                                }
                            });
                        });
                    }
                    let own: Vec<&(u32, usize, String, Vec<u32>)> =
                        rows.iter().filter(|r| r.0 == fid).collect();
                    if own.is_empty() {
                        return;
                    }
                    super::panels::tree_fold(
                        ui,
                        ui.make_persistent_id(("asm_frame_ends", fid)),
                        true,
                    )
                    .show_header(ui, |ui| {
                        super::panels::tree_icon(ui, Icon::Miter);
                        ui.label("End Treatments");
                    })
                    .body(|ui| {
                        for (f, i, name, ms) in own {
                            ui.horizontal(|ui| {
                                super::panels::tree_icon(ui, treatment_icon(name));
                                let on = ms.iter().all(|m| selected.contains(m));
                                let r = ui.selectable_label(on, name);
                                if r.clicked() {
                                    cmds.push(FrameCmd::Select(ms.clone(), false));
                                }
                                if r.double_clicked() {
                                    cmds.push(FrameCmd::EditTreatment(*f, *i));
                                }
                                r.context_menu(|ui| {
                                    if ui.button("Edit").clicked() {
                                        cmds.push(FrameCmd::EditTreatment(*f, *i));
                                        ui.close();
                                    }
                                    if ui.button("Delete").clicked() {
                                        cmds.push(FrameCmd::DeleteTreatment(*f, *i));
                                        ui.close();
                                    }
                                    // A corner can change its kind (spec 6.1 §3.10).
                                    if name.starts_with("Miter") || name.starts_with("Corner") {
                                        ui.separator();
                                        for (label, k) in [
                                            ("Corner: Miter", frame::CornerType::Miter),
                                            (
                                                "Corner: Butt - first through",
                                                frame::CornerType::ButtFirst,
                                            ),
                                            (
                                                "Corner: Butt - second through",
                                                frame::CornerType::ButtSecond,
                                            ),
                                        ] {
                                            if ui.button(label).clicked() {
                                                cmds.push(FrameCmd::Retype(*f, *i, k));
                                                ui.close();
                                            }
                                        }
                                    }
                                });
                            });
                        }
                    });
                });
        }
    }

    /// Runs what the frame rows asked for.
    pub(super) fn frame_cmd(&mut self, c: FrameCmd) {
        match c {
            FrameCmd::Select(ids, add) => {
                let mut now = if add {
                    self.frame_selected()
                } else {
                    Vec::new()
                };
                for id in ids {
                    if let (true, Some(k)) = (add, now.iter().position(|&i| i == id)) {
                        now.remove(k);
                    } else {
                        now.push(id);
                    }
                }
                self.frame_set_selected(now);
                self.cons.selected = None;
            }
            FrameCmd::Start(kind, ids) => {
                self.frame_set_selected(ids);
                self.start_asm_planned(kind);
            }
            FrameCmd::EditTreatment(f, i) => self.edit_treatment(f, i),
            FrameCmd::DeleteTreatment(f, i) => {
                let linked = self.frame_linked();
                let mut trial = self.project.clone();
                match frame::delete_treatment(&mut trial, &linked, self.frame_doc(), f, i) {
                    Ok(_) => self.frame_commit("Delete End Treatment", trial),
                    Err(e) => self.file_status = Some(Err(format!("Delete: {e}"))),
                }
            }
            FrameCmd::DeleteMembers(ids) => self.frame_delete_members(&ids),
            FrameCmd::DeleteCap(c) => {
                let linked = self.frame_linked();
                let mut trial = self.project.clone();
                match frame::delete_caps(&mut trial, &linked, self.frame_doc(), &[c]) {
                    Ok(_) => self.frame_commit("Delete End Cap", trial),
                    Err(e) => self.file_status = Some(Err(format!("Delete: {e}"))),
                }
            }
            FrameCmd::EditCap(c) => self.edit_cap_start(c),
            FrameCmd::EditMembers(ids) => self.edit_members_start(&ids),
            FrameCmd::Orient(ids, e) => self.frame_orient(&ids, e),
            FrameCmd::SelectPattern(ids) => {
                self.frame_set_selected(ids);
                self.cons.selected = None;
            }
            FrameCmd::DeletePattern(id) => {
                let doc = self.frame_doc();
                let mut trial = self.project.clone();
                let gone = match trial.document_mut(doc).map(|d| &mut d.data) {
                    Some(DocumentData::Assembly(a)) => a.remove_pattern(id),
                    _ => None,
                };
                match gone {
                    Some(p) => {
                        self.frame_commit("Delete Component Pattern", trial);
                        self.asm.sub.clear();
                        self.file_status = Some(Ok(format!("{}: deleted with its copies", p.name)));
                    }
                    None => {
                        self.file_status = Some(Err("Delete: the pattern no longer exists".into()))
                    }
                }
            }
            FrameCmd::Retype(f, i, k) => {
                let linked = self.frame_linked();
                let mut trial = self.project.clone();
                match frame::retype_corner(&mut trial, &linked, self.frame_doc(), f, i, k) {
                    Ok(_) => self.frame_commit("Change Corner", trial),
                    Err(e) => self.file_status = Some(Err(format!("Change Corner: {e}"))),
                }
            }
        }
    }

    /// The members' right-click menu in the view (rule 17): true when every
    /// selected occurrence is a frame member and the menu was drawn.
    pub(super) fn frame_member_menu(&mut self, ui: &mut egui::Ui, ids: &[u32]) -> bool {
        if ids.is_empty() || !ids.iter().all(|&o| self.is_frame_member(o)) {
            return false;
        }
        let mut cmds = Vec::new();
        ui.menu_button("Frame", |ui| member_menu(ui, ids, &mut cmds));
        for c in cmds {
            self.frame_cmd(c);
        }
        true
    }

    /// Members' placement changed from their Position menu: one Undo step,
    /// the frame solved (its corners follow); nothing changes on an error.
    pub(super) fn frame_orient(&mut self, ids: &[u32], e: OrientEdit) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let changes: Vec<(u32, frame::Orientation)> = ids
            .iter()
            .filter_map(|&id| frame::orientation_of(a, id).map(|o| (id, e.apply(o))))
            .collect();
        let linked = self.frame_linked();
        let mut trial = self.project.clone();
        match frame::set_orientations(&mut trial, &linked, self.frame_doc(), &changes) {
            Ok(_) => self.frame_commit("Member Position", trial),
            Err(e) => self.file_status = Some(Err(format!("Member Position: {e}"))),
        }
    }

    /// Takes a trial copy of the project into `self` as one Undo step.
    pub(super) fn frame_commit(&mut self, label: &str, trial: Project) {
        self.history.break_coalescing();
        self.checkpoint(label);
        self.project = trial;
        self.history.break_coalescing();
        self.scene_dirty = true;
        self.file_status = Some(Ok(format!("{label}: done")));
    }

    /// Deletes frame members with their parts and end treatments.
    pub(super) fn frame_delete_members(&mut self, ids: &[u32]) {
        let linked = self.frame_linked();
        let mut trial = self.project.clone();
        let top_level = self.frame_occ().is_none();
        match frame::delete_members(&mut trial, &linked, self.frame_doc(), ids)
            .and_then(|_| self.frame_prune(&mut trial))
        {
            Ok(_) => {
                self.frame_commit("Delete", trial);
                if top_level {
                    self.asm.sel.retain(|i| !ids.contains(i));
                } else {
                    self.asm.sub.clear();
                }
                self.asm.hover = None;
            }
            Err(e) => self.file_status = Some(Err(format!("Delete: {e}"))),
        }
    }

    /// The project an end-treatment OK works on: a copy, without the
    /// treatment being edited (OK puts the new one in its place).
    pub(super) fn frame_trial(&self, d: &PartDialog) -> Project {
        let mut trial = self.project.clone();
        if let Some((f, i)) = d.frame_edit
            && let Some(DocumentData::Assembly(a)) =
                trial.document_mut(self.frame_doc()).map(|x| &mut x.data)
        {
            frame::take_treatment(a, f, i);
        }
        trial
    }

    /// Opens Insert End Cap on placed cap `c` with its values; OK rebuilds it.
    fn edit_cap_start(&mut self, c: u32) {
        let Some(cap) = self
            .frame_asm()
            .and_then(|a| {
                a.frames
                    .iter()
                    .flat_map(|f| &f.caps)
                    .find(|x| x.occurrence == c)
            })
            .cloned()
        else {
            return;
        };
        let mut d = PartDialog::new(AsmPlanned::EndCap);
        let o = cap.options;
        d.set_index(0, "Placement", if o.internal { 0 } else { 1 });
        d.set_index(
            0,
            "Profile",
            match o.corners {
                crate::part::frame::CapCorners::Filleted => 0,
                crate::part::frame::CapCorners::Chamfered => 1,
                crate::part::frame::CapCorners::Sharp => 2,
            },
        );
        d.set_num(0, "Thickness", o.thickness);
        d.set_index(0, "Offset Type", usize::from(o.ratio));
        d.set_num(0, "Edge Offset", o.edge_offset);
        d.set_num(0, "Rotate", o.rotate.to_degrees());
        d.set_num(0, "Offset", o.offset);
        let material = self.frame_asm().and_then(|a| {
            let doc = a.find(c)?.component;
            self.with_part(doc, |p| p.material.clone()).flatten()
        });
        if let Some(k) = super::frame::frame_combo(&d, 0, "Material").and_then(|l| {
            l.iter()
                .position(|x| Some(x.as_str()) == material.as_deref())
        }) {
            d.set_index(0, "Material", k);
        }
        d.caps_edit = vec![c];
        d.active = None;
        self.asm.tool = None;
        self.part_planned = Some(d);
    }

    /// Opens end treatment `i` of frame `f` in its panel with its members
    /// and values; OK replaces it.
    fn edit_treatment(&mut self, f: u32, i: usize) {
        let Some(t) = self
            .assembly()
            .and_then(|a| a.frames.iter().find(|x| x.id == f))
            .and_then(|x| x.treatments.get(i))
            .cloned()
        else {
            return;
        };
        let label = |app: &Self, o: u32| app.frame_label(o).unwrap_or_default();
        let kind = match t {
            Treatment::Miter { .. } => AsmPlanned::Miter,
            Treatment::CornerJoint { .. } => AsmPlanned::CornerJoint,
            Treatment::TrimToFace { .. } => AsmPlanned::TrimExtend,
            Treatment::Lengthen { .. } => AsmPlanned::LengthenShorten,
            Treatment::Notch { .. } => AsmPlanned::Notch,
        };
        let mut d = PartDialog::new(kind);
        match &t {
            Treatment::Miter {
                a,
                b,
                gap,
                offset,
                full,
            } => {
                d.picks
                    .insert("members", vec![label(self, *a), label(self, *b)]);
                d.set_num(0, "Distance", *gap);
                d.set_index(0, "Miter Type", if *full { 0 } else { 1 });
                let k = match offset {
                    frame::MiterOffset::Default => 0,
                    frame::MiterOffset::Flipped => 1,
                    frame::MiterOffset::Symmetric => 2,
                };
                d.set_index(0, "Offset", k);
            }
            Treatment::CornerJoint { a, b, offsets } => {
                d.picks.insert("first", vec![label(self, *a)]);
                d.picks.insert("second", vec![label(self, *b)]);
                d.set_num(0, "Offset1", offsets[0]);
                d.set_num(0, "Offset2", offsets[1]);
            }
            Treatment::Notch {
                notched,
                by,
                offset,
            } => {
                d.picks.insert("notched", vec![label(self, *notched)]);
                d.picks.insert("tools", vec![label(self, *by)]);
                d.set_num(0, "Offset", *offset);
            }
            Treatment::TrimToFace {
                member,
                face,
                offset,
            } => {
                let face = self.frame_geom_up(face);
                d.picks.insert("face", vec![self.geom_label(&face)]);
                d.refs.insert("face", vec![face]);
                d.picks.insert("members", vec![label(self, *member)]);
                d.set_num(0, "Offset", *offset);
            }
            Treatment::Lengthen { member, offsets } => {
                // Back to the panel's terms: the end set, the other one.
                let w = label(self, *member);
                let linked = self.frame_linked();
                if let Some((s, e)) = self
                    .assembly()
                    .and_then(|a| frame::member_run(&self.project, &linked, a, *member))
                {
                    let at = if offsets[1].abs() > 1e-12 || offsets[0].abs() < 1e-12 {
                        e
                    } else {
                        s
                    };
                    let at = self.frame_place() * at;
                    d.clicks.push((w.clone(), [at.x, at.y, at.z]));
                }
                d.picks.insert("members", vec![w]);
                let (o0, o1) = (offsets[0], offsets[1]);
                if o0.abs() > 1e-12 && o1.abs() > 1e-12 {
                    if (o0 - o1).abs() < 1e-12 {
                        d.set_index(0, "Offset Type", 2);
                        d.set_num(0, "Offset", o1);
                    } else {
                        d.set_index(0, "Offset Type", 3);
                        d.set_num(0, "Offset", o1);
                        d.set_num(0, "Offset 2", o0);
                    }
                } else {
                    d.set_num(0, "Offset", o0 + o1);
                }
            }
        }
        d.active = None;
        d.frame_edit = Some((f, i));
        self.asm.tool = None;
        self.part_planned = Some(d);
    }

    /// Fills Change's Frame Member and Orientation fields from member
    /// `occ` (Inventor shows the picked member's current values).
    pub(super) fn frame_fill_change(&self, d: &mut PartDialog, occ: u32) {
        let Some(m) = self.frame_asm().and_then(|a| {
            a.frames
                .iter()
                .flat_map(|f| &f.members)
                .find(|m| m.occurrence == occ)
        }) else {
            return;
        };
        let lib = Library::current();
        if let Some(s) = lib.find(&m.family, &m.size) {
            let std_list = lib.standards();
            if let Some(k) = std_list.iter().position(|x| *x == s.standard) {
                d.set_index(0, "Standard", k);
            }
            if let Some(k) = lib
                .families(&s.standard)
                .iter()
                .position(|x| *x == s.family)
            {
                d.set_index(0, "Family", k);
            }
            if let Some(k) = lib.sizes(&s.family).iter().position(|x| *x == s.size) {
                d.set_index(0, "Size", k);
            }
        }
        let o = m.orientation;
        if let Some(k) = frame::Anchor::ALL.iter().position(|x| *x == o.anchor) {
            d.set_index(0, "Anchor", k);
        }
        d.set_num(0, "Horizontal Offset", o.h_offset);
        d.set_num(0, "Vertical Offset", o.v_offset);
        d.set_num(0, "Rotation Angle", o.angle.to_degrees());
        d.set_check(0, "Rotate Around Selected Point", o.about_anchor);
        d.set_check(0, "Mirror", o.mirror);
        d.set_check(0, "Flip Direction", o.flip);
        // Material and appearance of the member part / occurrence.
        let (look, on_part) = match self.frame_asm() {
            Some(a) => frame::member_appearance(&self.project, a, occ),
            None => (None, false),
        };
        let material = self.frame_asm().and_then(|a| {
            let doc = a.find(occ)?.component;
            self.with_part(doc, |p| p.material.clone()).flatten()
        });
        let index_of = |d: &PartDialog, label: &str, name: &str| {
            super::frame::frame_combo(d, 0, label)?
                .iter()
                .position(|x| x == name)
        };
        if let Some(k) = index_of(d, "Material", material.as_deref().unwrap_or("Generic")) {
            d.set_index(0, "Material", k);
        }
        let k = look
            .as_deref()
            .and_then(|n| index_of(d, "Appearance", n))
            .unwrap_or(0);
        d.set_index(0, "Appearance", k);
        d.set_check(0, "Apply Appearance to Part", on_part);
    }

    /// Copy Properties: the next click on a frame member copies its
    /// section, material, appearance and orientation into the panel (spec
    /// 6.1 §3.1). `false`: the panel is not waiting for one.
    pub(super) fn frame_copy_click(&mut self, p: egui::Pos2, rect: egui::Rect) -> bool {
        if !self.part_planned.as_ref().is_some_and(|d| d.copy_props) {
            return false;
        }
        let hit = self.frame_member_under(p, rect);
        let Some((occ, _)) = hit.filter(|(o, _)| self.is_frame_member(*o)) else {
            self.file_status = Some(Err("Copy Properties: click a frame member".into()));
            return true;
        };
        let name = self.frame_label(occ).unwrap_or_default();
        let mut d = self.part_planned.take();
        if let Some(d) = d.as_mut() {
            self.frame_fill_change(d, occ);
            d.copy_props = false;
            d.note = Some(format!(
                "Copied from {}",
                super::frame_select::pick_name(&name)
            ));
        }
        self.part_planned = d;
        self.file_status = None;
        true
    }

    /// Opens Insert Frame as the edit of members `ids` (Inventor: a member's
    /// *Edit Frame*): their skeleton, section, material and orientation in
    /// the panel, the frame's members listed above it.
    pub(super) fn edit_members_start(&mut self, ids: &[u32]) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let Some(f) = a
            .frames
            .iter()
            .find(|f| f.members.iter().any(|m| ids.contains(&m.occurrence)))
        else {
            return;
        };
        let list: Vec<u32> = f.members.iter().map(|m| m.occurrence).collect();
        let edit: Vec<u32> = list.iter().copied().filter(|o| ids.contains(o)).collect();
        let anchor = f
            .members
            .iter()
            .map(|m| {
                let k = frame::Anchor::ALL
                    .iter()
                    .position(|x| *x == m.orientation.anchor)
                    .unwrap_or(0);
                (m.occurrence, k)
            })
            .collect();
        let mut d = PartDialog::new(super::part_planned::Planned::Asm(AsmPlanned::InsertFrame));
        d.members = super::part_planned::MemberEditState {
            list,
            edit: edit.clone(),
            current: edit.first().copied(),
            anchor,
            skeletons: Vec::new(),
            zoom: edit.first().copied(),
            base: None,
        };
        self.frame_fill_change(&mut d, edit[0]);
        self.fill_member_material(&mut d, edit[0]);
        self.member_skeletons(&mut d);
        d.members.base = super::frame::insert_options(&d);
        // Corners are made again only when asked (a Corner Type / T Joints).
        d.set_index(0, "T Joints", 0);
        d.active = None;
        self.asm.tool = None;
        self.part_planned = Some(d);
    }

    /// The panel's Material from member `occ`'s part.
    fn fill_member_material(&self, d: &mut PartDialog, occ: u32) {
        // Member ids are ids of the frame assembly (a subassembly here).
        let Some(c) = self
            .frame_asm()
            .and_then(|a| a.find(occ))
            .map(|o| o.component)
        else {
            return;
        };
        let mat = self.with_part(c, |p| p.material.clone()).flatten();
        let opts = super::frame::frame_combo(d, 0, "Material");
        if let (Some(m), Some(opts)) = (mat, opts)
            && let Some(k) = opts.iter().position(|x| *x == m)
        {
            d.set_index(0, "Material", k);
        }
    }

    /// The edges selector shows the edited members' skeleton lines.
    fn member_skeletons(&self, d: &mut PartDialog) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let mut sk = Vec::new();
        let mut labels = Vec::new();
        for &o in &d.members.edit {
            if let Some(m) = a
                .frames
                .iter()
                .flat_map(|f| &f.members)
                .find(|m| m.occurrence == o)
            {
                sk.push(self.frame_skeleton_up(&m.skeleton));
                let name = a.find(o).map(|x| x.name.clone()).unwrap_or_default();
                labels.push(format!("{name} · skeleton"));
            }
        }
        d.skeletons = sk.clone();
        d.members.skeletons = sk;
        d.picks.insert("edges", labels);
    }

    /// The Members list of Edit Frame Members: a check box per member (OK
    /// changes the checked ones), a click shows the member (zoom, anchor
    /// points in the view) and its anchor in the panel.
    pub(super) fn member_list_ui(&mut self, ui: &mut egui::Ui, d: &mut PartDialog) {
        if let Some(z) = d.members.zoom.take()
            && let Some((lo, hi)) = self.frame_member_box(z)
        {
            let pad = (hi - lo) * 0.6 + crate::kernel::Vector3::repeat(20.0);
            self.camera.fit(lo - pad, hi + pad);
        }
        if let Some(c) = d.members.current
            && let Some(&k) = d.members.anchor.get(&c)
        {
            d.set_index(0, "Anchor", k);
        }
        let names: Vec<(u32, String)> = d
            .members
            .list
            .iter()
            .map(|&o| {
                let a = self.frame_asm();
                let n = a
                    .and_then(|a| a.find(o))
                    .map(|x| x.name.clone())
                    .unwrap_or_default();
                // The row says the member's section too (rule 23).
                let size = a
                    .and_then(|a| {
                        a.frames
                            .iter()
                            .flat_map(|f| &f.members)
                            .find(|m| m.occurrence == o)
                    })
                    .map(|m| m.size.clone())
                    .unwrap_or_default();
                (o, format!("{n} · {size}"))
            })
            .collect();
        let mut toggled = false;
        let mut same = None;
        egui::CollapsingHeader::new(format!("Members ({})", names.len()))
            .default_open(true)
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt("frame_members")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for (o, name) in &names {
                            ui.horizontal(|ui| {
                                let mut on = d.members.edit.contains(o);
                                if ui
                                    .checkbox(&mut on, "")
                                    .on_hover_text("OK changes the checked members")
                                    .changed()
                                {
                                    if on {
                                        d.members.edit.push(*o);
                                    } else if d.members.edit.len() > 1 {
                                        d.members.edit.retain(|x| x != o);
                                    }
                                    toggled = true;
                                }
                                let anchor = d
                                    .members
                                    .anchor
                                    .get(o)
                                    .and_then(|&k| ANCHOR_NAMES.get(k))
                                    .copied()
                                    .unwrap_or("Center");
                                let r = ui.selectable_label(
                                    d.members.current == Some(*o),
                                    format!("{name} · {anchor}"),
                                );
                                if r.clicked() {
                                    d.members.current = Some(*o);
                                    d.members.zoom = Some(*o);
                                    if let Some(&k) = d.members.anchor.get(o) {
                                        d.set_index(0, "Anchor", k);
                                    }
                                }
                            });
                        }
                    });
                ui.label(
                    egui::RichText::new(
                        "Click a member to zoom to it; click one of its points in the view to set its anchor.",
                    )
                    .small()
                    .weak(),
                );
                // A set inserted together has one section: check it at once
                // (spec 6.1 §3.14).
                if let Some(c) = d.members.current
                    && ui
                        .button("Check Same Section")
                        .on_hover_text(
                            "Checks every member with the section of the member clicked last",
                        )
                        .clicked()
                {
                    same = Some(c);
                }
            });
        if let Some(c) = same
            && let Some(a) = self.frame_asm()
        {
            let section = |o: u32| {
                a.frames
                    .iter()
                    .flat_map(|f| &f.members)
                    .find(|m| m.occurrence == o)
                    .map(|m| (m.family.clone(), m.size.clone()))
            };
            if let Some(key) = section(c) {
                d.members.edit = d
                    .members
                    .list
                    .iter()
                    .copied()
                    .filter(|&o| section(o).as_ref() == Some(&key))
                    .collect();
                toggled = true;
            }
        }
        if toggled {
            self.member_skeletons(d);
        }
    }

    /// OK of Edit Frame Members: the checked members get the panel's
    /// section, material and orientation, each its own anchor; one edited
    /// member with one other edge picked moves to it.
    pub(super) fn edit_members_ok(&mut self, d: &PartDialog) -> bool {
        let fail = |app: &mut Self, e: &str| {
            app.file_status = Some(Err(format!("Edit Frame Members: {e}")));
            false
        };
        let Some(o) = super::frame::insert_options(d) else {
            return fail(self, "the section table is empty");
        };
        let moved = d.skeletons != d.members.skeletons;
        if moved && !(d.members.edit.len() == 1 && d.skeletons.len() == 1) {
            return fail(self, "to move a member, edit only it and pick one edge");
        }
        let linked = self.frame_linked();
        let mut trial = self.project.clone();
        let target = if moved {
            match self.frame_skeleton_down(&mut trial, &linked, &d.skeletons[0]) {
                Ok(s) => Some(s),
                Err(e) => return fail(self, &e),
            }
        } else {
            None
        };
        // Each member: its own placement from the lines list when it has one
        // (the rows follow `members.edit`), else the panel's with its anchor.
        let edits: Vec<frame::MemberEdit> =
            d.members
                .edit
                .iter()
                .enumerate()
                .map(|(i, &occurrence)| frame::MemberEdit {
                    occurrence,
                    skeleton: target.clone(),
                    orientation: d.skel.own.get(i).copied().flatten().unwrap_or(
                        frame::Orientation {
                            anchor: d
                                .members
                                .anchor
                                .get(&occurrence)
                                .and_then(|&k| frame::Anchor::ALL.get(k))
                                .copied()
                                .unwrap_or_default(),
                            ..o.orientation
                        },
                    ),
                })
                .collect();
        let lib = Library::current();
        let r = match &d.members.base {
            Some(base) => frame::edit_members_keeping(
                &mut trial,
                &linked,
                self.frame_doc(),
                &edits,
                &o,
                base,
                &lib,
            ),
            None => frame::edit_members(&mut trial, &linked, self.frame_doc(), &edits, &o, &lib),
        }
        .and_then(|s| {
            // A Corner Type other than None makes the frame's corners again.
            if o.corners.kind == frame::CornerType::None && o.corners.tees == frame::TeeJoint::None
            {
                return Ok(s);
            }
            let fid = self
                .frame_asm()
                .and_then(|a| {
                    a.frames
                        .iter()
                        .find(|f| {
                            f.members
                                .iter()
                                .any(|m| d.members.edit.contains(&m.occurrence))
                        })
                        .map(|f| f.id)
                })
                .ok_or("the members belong to no frame")?;
            frame::edit_frame(
                &mut trial,
                &linked,
                self.frame_doc(),
                fid,
                None,
                Some(o.corners),
            )
        });
        match r {
            Ok(_) => {
                self.frame_commit("Edit Frame Members", trial);
                true
            }
            Err(e) => fail(self, &e),
        }
    }

    /// Frame Member Info: member `occ`'s family, size, material, length
    /// (`G_L`), mass and section properties in the panel's fields.
    pub(super) fn fill_member_info(&self, d: &mut PartDialog, occ: u32) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let Some(m) = a
            .frames
            .iter()
            .flat_map(|f| &f.members)
            .find(|m| m.occurrence == occ)
        else {
            return;
        };
        let Some(c) = a.find(occ).map(|o| o.component) else {
            return;
        };
        d.set_text(0, "Family", &m.family);
        d.set_text(0, "Size", &m.size);
        let (material, length, mass) = self
            .with_part(c, |p| {
                let mass = crate::part::physical::physical_properties(p, Default::default())
                    .ok()
                    .map(|ph| ph.total.mass);
                (p.material.clone(), frame::outer_length(p), mass)
            })
            .unwrap_or((None, None, None));
        d.set_text(0, "Material", material.as_deref().unwrap_or("Generic"));
        d.set_text(
            0,
            "Length",
            &length.map(|l| format!("{l:.3} mm")).unwrap_or_default(),
        );
        d.set_text(
            0,
            "Mass",
            &mass
                .map(|g| format!("{:.3} kg", g / 1000.0))
                .unwrap_or_default(),
        );
        if let Some(s) = m.section() {
            let p = s.properties();
            d.set_text(0, "Area", &format!("{:.1} mm^2", p.area));
            d.set_text(
                0,
                "Moment of Inertia Ix",
                &format!("{:.4} cm^4", p.ix / 1e4),
            );
            d.set_text(
                0,
                "Moment of Inertia Iy",
                &format!("{:.4} cm^4", p.iy / 1e4),
            );
            d.set_text(0, "Section Modulus Wx", &format!("{:.4} cm^3", p.wx / 1e3));
            d.set_text(0, "Section Modulus Wy", &format!("{:.4} cm^3", p.wy / 1e3));
            d.set_text(0, "Radius of Gyration rx", &format!("{:.2} mm", p.rx()));
            d.set_text(0, "Radius of Gyration ry", &format!("{:.2} mm", p.ry()));
            d.set_text(
                0,
                "Centroid",
                &format!("x {:.2} mm, y {:.2} mm", p.centroid.x, p.centroid.y),
            );
        }
    }

    /// OK of Change.
    pub(super) fn change_ok(&mut self, d: &PartDialog) -> bool {
        let members = self.picked_members(d, "members");
        let Some(mut o) = super::frame::insert_options(d) else {
            self.file_status = Some(Err("Change: the section table is empty".into()));
            return false;
        };
        match self.frame_align(d) {
            Ok(a) => o.orientation.align = a,
            Err(e) => {
                self.file_status = Some(Err(format!("Change: {e}")));
                return false;
            }
        }
        let linked = self.frame_linked();
        let mut trial = self.project.clone();
        let doc = self.frame_doc();
        let lib = Library::current();
        let r = match &d.change_base {
            Some(base) => frame::change_keeping(&mut trial, &linked, doc, &members, &o, base, &lib),
            None => frame::change(&mut trial, &linked, doc, &members, &o, &lib),
        };
        match r {
            Ok(_) => {
                self.frame_commit("Change", trial);
                true
            }
            Err(e) => {
                self.file_status = Some(Err(format!("Change: {e}")));
                false
            }
        }
    }
}

impl CadCraftApp {
    /// OK of Author Frame Profile (spec 6.1 §3.11): the picked sketch's
    /// closed region under the click (or its only one) becomes a section of
    /// the user's library.
    pub(super) fn author_profile_ok(&mut self, d: &PartDialog) -> bool {
        let fail = |app: &mut Self, e: &str| {
            app.file_status = Some(Err(format!("Author Frame Profile: {e}")));
            false
        };
        let Some((super::select::SelItem::Sketch(k), at)) = d.items_of("section").first().cloned()
        else {
            return fail(self, "select the sketch of the section");
        };
        let Some(ps) = self.part().sketches.get(k) else {
            return fail(self, "the sketch no longer exists");
        };
        let regions = ps.sketch.regions();
        let here = at.map(|p| {
            ps.sketch
                .plane
                .project(&crate::kernel::Point3::new(p[0], p[1], p[2]))
        });
        // The region under the click, else the largest (a click on a
        // curve of the outline).
        let area = |r: &&crate::sketch::Region| r.area().abs();
        let region = here
            .and_then(|q| {
                regions
                    .iter()
                    .filter(|r| r.contains(q))
                    .min_by(|a, b| area(a).total_cmp(&area(b)))
            })
            .or_else(|| regions.iter().max_by(|a, b| area(a).total_cmp(&area(b))));
        let Some(region) = region.cloned() else {
            return fail(self, "the sketch has no closed region");
        };
        let section = match crate::part::frame::Section::custom(
            &d.text(0, "Standard"),
            &d.text(0, "Family"),
            &d.text(0, "Size"),
            &region,
        ) {
            Ok(s) => s,
            Err(e) => return fail(self, &e),
        };
        let Some(dir) = crate::part::frame::user_dir() else {
            return fail(self, "no user folder to save into");
        };
        match Library::save_custom(&dir, &section) {
            Ok(path) => {
                Library::reload();
                let p = section.properties();
                self.file_status = Some(Ok(format!(
                    "Author Frame Profile: {} {} saved (A = {:.1} mm²) as {}",
                    section.family,
                    section.size,
                    p.area,
                    path.file_name()
                        .map(|n| n.to_string_lossy())
                        .unwrap_or_default()
                )));
                true
            }
            Err(e) => fail(self, &e.to_string()),
        }
    }
}

/// The browser icon of an end treatment row (its command's icon).
fn treatment_icon(name: &str) -> Icon {
    if name.starts_with("Miter") {
        Icon::Miter
    } else if name.starts_with("Corner") {
        Icon::CornerJoint
    } else if name.starts_with("Trim") {
        Icon::TrimExtend
    } else if name.starts_with("Notch") {
        Icon::Notch
    } else {
        Icon::LengthenShorten
    }
}

/// The member commands, each started with `ids` as its first input.
fn member_menu(ui: &mut egui::Ui, ids: &[u32], cmds: &mut Vec<FrameCmd>) {
    if ui.button("Edit Member...").clicked() {
        cmds.push(FrameCmd::EditMembers(ids.to_vec()));
        ui.close();
    }
    // Each member's own placement at once (spec 6.1 §3.9).
    ui.menu_button("Position", |ui| {
        ui.menu_button("Anchor", |ui| {
            for (k, n) in ANCHOR_NAMES.iter().enumerate() {
                if let Some(&a) = frame::Anchor::ALL.get(k)
                    && ui.button(*n).clicked()
                {
                    cmds.push(FrameCmd::Orient(ids.to_vec(), OrientEdit::Anchor(a)));
                    ui.close();
                }
            }
        });
        for (label, e) in [
            ("Rotate 90°", OrientEdit::Rotate90),
            ("Mirror", OrientEdit::Mirror),
            ("Flip Direction", OrientEdit::Flip),
            ("Reset Placement", OrientEdit::Reset),
        ] {
            if ui.button(label).clicked() {
                cmds.push(FrameCmd::Orient(ids.to_vec(), e));
                ui.close();
            }
        }
        ui.separator();
        if ui.button("Edit Position...").clicked() {
            cmds.push(FrameCmd::EditMembers(ids.to_vec()));
            ui.close();
        }
    });
    for &k in MEMBER_COMMANDS {
        if ui.button(k.title()).clicked() {
            cmds.push(FrameCmd::Start(k, ids.to_vec()));
            ui.close();
        }
    }
    ui.separator();
    if ui.button("Delete").clicked() {
        cmds.push(FrameCmd::DeleteMembers(ids.to_vec()));
        ui.close();
    }
}

/// A member's placement in a few words (`Top Left · 90° · mirrored`).
fn placement_text(o: &frame::Orientation) -> String {
    let mut v: Vec<String> = Vec::new();
    if o.anchor != frame::Anchor::default() {
        let k = frame::Anchor::ALL
            .iter()
            .position(|a| *a == o.anchor)
            .unwrap_or(0);
        v.push(ANCHOR_NAMES[k].to_owned());
    }
    if o.h_offset != 0.0 || o.v_offset != 0.0 {
        v.push(format!("{:+.1}/{:+.1} mm", o.h_offset, o.v_offset));
    }
    if o.angle != 0.0 {
        v.push(format!("{:.0}°", o.angle.to_degrees()));
    }
    if o.mirror {
        v.push("mirrored".into());
    }
    if o.flip {
        v.push("flipped".into());
    }
    v.join(" · ")
}
