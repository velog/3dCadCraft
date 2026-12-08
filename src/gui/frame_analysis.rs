//! The Frame Analysis environment (`docs/spec/7.1a-frame-analysis.md`):
//! its ribbon commands, browser, panels, picks on the beams and the results
//! in the view. The model and the runs are `assembly::frame_analysis`; here
//! is only what the user sees. A simulation lives in the frame's assembly
//! document with its last results; its model is converted again whenever its
//! inputs change, and saved results are shown (marked out of date when they
//! no longer match) without solving again.

use super::CadCraftApp;
use super::icons::Icon;
use super::valuefield::ExprValue;
use crate::analysis::beam::{BeamSection, Station};
use crate::assembly::frame_analysis::{
    At, BeamLine, BeamOverride, Converted, FaConstraint, FaLink, FaLoad, FaLoadKind, FaRelease,
    FaSettings, Hold, Outcome, Quantity, SimKind, SimResults, Simulation, Stale, StaticResult,
    UserDiagram, convert, diagram_line, largest, modes_of, now_seconds, report, static_of,
};
use crate::command::flow::{Flow, PickKind, colors};
use crate::design::record;
use crate::document::DocumentData;
use crate::kernel::{Point3, Real, Vector3};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use std::sync::mpsc;

/// What the view colours (the core's quantities).
type Show = Quantity;

/// A command of the environment.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FaCmd {
    /// Environments › Frame Analysis.
    Begin,
    /// Create Simulation.
    Create,
    /// Frame Analysis Settings.
    Settings,
    /// Simulate.
    Simulate,
    /// Beam Properties.
    Beam,
    /// Beam Materials.
    Material,
    /// A constraint.
    Fixed,
    /// A pin.
    Pinned,
    /// A floating pin.
    Floating,
    /// Chosen degrees of freedom.
    Custom,
    /// A force.
    Force,
    /// A uniform load.
    Continuous,
    /// A moment.
    Moment,
    /// A torque about the beam.
    Axial,
    /// A moment in a plane of the beam.
    Bending,
    /// Weight.
    Gravity,
    /// A custom node.
    Node,
    /// A release.
    Release,
    /// A rigid link.
    Link,
    /// Beam Detail.
    Detail,
    /// A user diagram.
    Diagram,
    /// Animate.
    Animate,
    /// Color Bar.
    ColorBar,
    /// Report: the saved results as a calculation record.
    Report,
    /// Finish Frame Analysis.
    Finish,
}

/// What a panel defines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Hold(HoldKind),
    Force,
    Continuous,
    Moment,
    Axial,
    Bending,
    Gravity,
    Node,
    Release,
    Link,
    Section,
    Material,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoldKind {
    Fixed,
    Pinned,
    Floating,
    Custom,
}

/// An open panel.
#[derive(Clone, Debug)]
struct Tool {
    kind: Kind,
    at: Option<At>,
    /// The item it edits (index in the simulation's list of its kind).
    edit: Option<usize>,
    /// Magnitude or value.
    value: Real,
    /// Angle of plane, degrees (or the bending plane).
    plane: Real,
    /// Angle in plane, degrees.
    in_plane: Real,
    /// By components.
    components: bool,
    /// In the beam's axes (Force components, Floating Pinned).
    beam_axes: bool,
    /// X, Y, Z.
    v: [Real; 3],
    /// Continuous load: only a stretch.
    custom_size: bool,
    /// The stretch's offset.
    from: Real,
    /// The stretch's length.
    length: Real,
    /// An axis (0 X, 1 Y, 2 Z).
    axis: usize,
    /// Against the axis (Gravity).
    negative: bool,
    /// Custom constraint or start release.
    a: [bool; 6],
    /// End release.
    b: [bool; 6],
    /// Rigid link's children.
    children: Vec<At>,
    /// Section numbers (A, Ix, Iy, J).
    numbers: [Real; 4],
    /// Beam Properties / Materials: Customize.
    customize: bool,
    /// Beam Materials: the library material.
    material: String,
    /// The offset is a fraction of the beam.
    relative: bool,
    /// That fraction.
    rel: Real,
    /// More Options is open.
    more: bool,
    /// Rigid Link: Back to the parent, the next click replaces it.
    repick: bool,
}

impl Tool {
    fn new(kind: Kind) -> Self {
        Self {
            kind,
            at: None,
            edit: None,
            value: 1000.0,
            plane: 0.0,
            in_plane: 180.0,
            components: false,
            beam_axes: false,
            v: [0.0; 3],
            custom_size: false,
            from: 0.0,
            length: 0.0,
            axis: 2,
            negative: true,
            a: [false; 6],
            b: [false; 6],
            children: Vec::new(),
            numbers: [0.0; 4],
            customize: false,
            material: String::new(),
            relative: false,
            rel: 0.5,
            more: false,
            repick: false,
        }
    }

    /// The panel of constraint `i`, to edit it.
    fn of_constraint(i: usize, c: &FaConstraint) -> Self {
        let mut t = match c.hold {
            Hold::Fixed => Tool::new(Kind::Hold(HoldKind::Fixed)),
            Hold::Pinned => Tool::new(Kind::Hold(HoldKind::Pinned)),
            Hold::Floating { axis, beam } => {
                let mut t = Tool::new(Kind::Hold(HoldKind::Floating));
                t.axis = usize::from(axis.min(2));
                t.beam_axes = beam;
                t.more = beam;
                t
            }
            Hold::Custom { dofs } => {
                let mut t = Tool::new(Kind::Hold(HoldKind::Custom));
                t.a = dofs;
                t
            }
        };
        t.set_at(c.at);
        t.edit = Some(i);
        t
    }

    /// The panel of load `i`, to edit it.
    fn of_load(i: usize, l: &FaLoad) -> Self {
        let mut t = match &l.kind {
            FaLoadKind::Force { at, f, local } => {
                let mut t = Tool::new(Kind::Force);
                t.set_at(*at);
                t.components = true;
                t.more = true;
                t.beam_axes = local.is_some();
                t.v = local.unwrap_or(*f);
                t
            }
            FaLoadKind::Moment { at, m } => {
                let mut t = Tool::new(Kind::Moment);
                t.set_at(*at);
                t.v = m.map(|x| x / 1000.0);
                t
            }
            FaLoadKind::AxialMoment { at, m } => {
                let mut t = Tool::new(Kind::Axial);
                t.set_at(*at);
                t.value = m / 1000.0;
                t
            }
            FaLoadKind::BendingMoment { at, m, angle } => {
                let mut t = Tool::new(Kind::Bending);
                t.set_at(*at);
                t.value = m / 1000.0;
                t.plane = angle.to_degrees();
                t
            }
            FaLoadKind::Continuous {
                member,
                from,
                to,
                q,
            } => {
                let mut t = Tool::new(Kind::Continuous);
                t.at = Some(At::new(*member, 0.0));
                t.v = *q;
                t.custom_size = *to < Real::MAX / 2.0;
                t.more = t.custom_size;
                t.from = *from;
                t.length = if t.custom_size { to - from } else { 0.0 };
                t
            }
            FaLoadKind::Gravity { g } => {
                let mut t = Tool::new(Kind::Gravity);
                let k = (0..3)
                    .max_by(|a, b| g[*a].abs().total_cmp(&g[*b].abs()))
                    .unwrap_or(2);
                t.axis = k;
                t.negative = g[k] < 0.0;
                t.value = g[k].abs();
                t
            }
        };
        t.edit = Some(i);
        t
    }

    fn set_at(&mut self, a: At) {
        self.relative = a.rel.is_some();
        if let Some(r) = a.rel {
            self.rel = r;
        }
        self.at = Some(a);
    }

    /// The place as the simulation stores it (a beam `len` long).
    fn place(&self, len: Option<Real>) -> Option<At> {
        let a = self.at?;
        Some(match (self.relative, len) {
            (true, Some(l)) => At {
                member: a.member,
                s: self.rel.clamp(0.0, 1.0) * l,
                rel: Some(self.rel.clamp(0.0, 1.0)),
            },
            _ => At::new(a.member, a.s),
        })
    }

    /// Does the panel take a beam rather than a place on it?
    fn takes_beam(&self) -> bool {
        matches!(
            self.kind,
            Kind::Section | Kind::Material | Kind::Release | Kind::Continuous
        )
    }

    /// The panel's selectors for Next and Back (rule 21); its values follow
    /// them in the editor next to the cursor.
    fn flow(&self) -> Flow {
        const PLACE: &[PickKind] = &[PickKind::Edge, PickKind::Point];
        let held = usize::from(self.at.is_some());
        let (mut selectors, mut active) = (Vec::new(), None);
        match self.kind {
            Kind::Gravity => {}
            Kind::Link => {
                selectors.push(super::steps::input(
                    "parent",
                    "Parent",
                    PLACE,
                    true,
                    true,
                    held,
                    colors::DIRECTION,
                ));
                selectors.push(super::steps::input(
                    "children",
                    "Children",
                    PLACE,
                    false,
                    true,
                    self.children.len(),
                    colors::GUIDES,
                ));
                active = Some(if held == 1 && !self.repick {
                    "children"
                } else {
                    "parent"
                });
            }
            _ if self.takes_beam() => selectors.push(super::steps::input(
                "place",
                "Beam",
                PLACE,
                true,
                true,
                held,
                colors::EDGES,
            )),
            _ => selectors.push(super::steps::input(
                "place",
                "Location",
                PLACE,
                true,
                true,
                held,
                colors::EDGES,
            )),
        }
        Flow::new(selectors, active)
    }

    fn title(&self) -> &'static str {
        match self.kind {
            Kind::Hold(HoldKind::Fixed) => "Fixed Constraint",
            Kind::Hold(HoldKind::Pinned) => "Pinned Constraint",
            Kind::Hold(HoldKind::Floating) => "Floating Pinned Constraint",
            Kind::Hold(HoldKind::Custom) => "Custom Constraint",
            Kind::Force => "Force",
            Kind::Continuous => "Continuous Load",
            Kind::Moment => "Moment",
            Kind::Axial => "Axial Moment",
            Kind::Bending => "Bending Moment",
            Kind::Gravity => "Gravity",
            Kind::Node => "Custom Node",
            Kind::Release => "Release",
            Kind::Link => "Rigid Link",
            Kind::Section => "Beam Properties",
            Kind::Material => "Beam Materials",
        }
    }

    fn icon(&self) -> Icon {
        match self.kind {
            Kind::Hold(HoldKind::Fixed) => Icon::FaFixed,
            Kind::Hold(HoldKind::Pinned) => Icon::FaPinned,
            Kind::Hold(HoldKind::Floating) => Icon::FaFloating,
            Kind::Hold(HoldKind::Custom) => Icon::FaCustom,
            Kind::Force => Icon::FaForce,
            Kind::Continuous => Icon::FaContinuous,
            Kind::Moment => Icon::FaMoment,
            Kind::Axial => Icon::FaAxial,
            Kind::Bending => Icon::FaBending,
            Kind::Gravity => Icon::FaGravity,
            Kind::Node => Icon::FaNode,
            Kind::Release => Icon::FaRelease,
            Kind::Link => Icon::FaLink,
            Kind::Section => Icon::FaBeam,
            Kind::Material => Icon::FaMaterial,
        }
    }

    /// The direction of Force from its two angles, or its components'.
    fn force(&self) -> [Real; 3] {
        if self.components {
            return self.v;
        }
        let (p, a) = (self.plane.to_radians(), self.in_plane.to_radians());
        [
            self.value * a.sin() * p.cos(),
            self.value * a.sin() * p.sin(),
            self.value * a.cos(),
        ]
    }

    /// What this panel still needs, for its prompt.
    fn prompt(&self) -> &'static str {
        match self.kind {
            Kind::Gravity => "Gravity: set the direction and press OK",
            Kind::Link if self.at.is_some() && !self.repick => {
                "Rigid Link: click the child points, then OK"
            }
            Kind::Link => "Rigid Link: click the parent point",
            _ if self.takes_beam() => "Click a beam",
            _ if self.at.is_some() => "Drag the point along the beam, or set the values and OK",
            _ => "Click a node, or a beam at the place wanted",
        }
    }

    fn ready(&self) -> bool {
        match self.kind {
            Kind::Gravity => true,
            Kind::Link => self.at.is_some() && !self.children.is_empty(),
            Kind::Material => self.at.is_some() && (!self.customize || !self.material.is_empty()),
            _ => self.at.is_some(),
        }
    }
}

/// A run on its worker thread: dropped when the simulation changes, and the
/// thread's answer goes nowhere.
struct Job {
    of: Simulation,
    answer: mpsc::Receiver<Result<Outcome, String>>,
}

/// Create Simulation and Edit Simulation.
#[derive(Clone, Debug)]
struct SimDialog {
    /// The simulation edited; `None` = a new one.
    edit: Option<usize>,
    name: String,
    modal: bool,
    count: usize,
    position: Option<u32>,
    points: usize,
    /// Tolerance, %.
    tolerance: Real,
    links: bool,
}

/// Frame Analysis Settings.
#[derive(Clone, Debug)]
struct SettingsDialog {
    tab: usize,
    s: FaSettings,
    /// Tolerance, %.
    tolerance: Real,
    points: usize,
}

/// Result › Diagram.
#[derive(Clone, Debug)]
struct DiagramDialog {
    quantity: Quantity,
    /// Only the selected beam (else every beam).
    selected: bool,
    scale: Real,
}

/// The Color Bar's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
struct ColorBar {
    /// The range follows the results.
    automatic: bool,
    min: Real,
    max: Real,
    /// Bands (0 = smooth).
    steps: usize,
    /// On the view's right side.
    right: bool,
}

impl Default for ColorBar {
    fn default() -> Self {
        Self {
            automatic: true,
            min: 0.0,
            max: 1.0,
            steps: 0,
            right: false,
        }
    }
}

/// The environment's state (never saved; the simulations and their results
/// are).
pub(super) struct FaUi {
    /// The environment is open.
    pub active: bool,
    sim: usize,
    tool: Option<Tool>,
    /// The model of the active simulation, and the inputs it is of.
    model: Option<Converted>,
    model_of: Option<Simulation>,
    /// The saved results shown, and their run as the view reads it.
    shown: Option<Box<SimResults>>,
    run: Option<Outcome>,
    /// What changed since those results.
    stale: Stale,
    /// The run being solved.
    job: Option<Job>,
    show: Show,
    mode: usize,
    /// Deformation scale.
    scale: Real,
    animate: bool,
    /// Animation cycles per second.
    speed: Real,
    /// The member Beam Detail shows and Properties speaks about.
    selected: Option<u32>,
    detail: bool,
    /// A constraint whose reaction Properties shows first.
    reaction: Option<usize>,
    /// Why the last conversion or run failed.
    status: Option<String>,
    sim_dialog: Option<SimDialog>,
    settings: Option<SettingsDialog>,
    diagram: Option<DiagramDialog>,
    /// Diagram Scales: a copy of the scales being edited.
    scales: Option<Vec<Real>>,
    bar: ColorBar,
    bar_open: bool,
    animate_open: bool,
    /// The panel's point is being dragged along its beam.
    drag: bool,
}

impl Default for FaUi {
    fn default() -> Self {
        Self {
            active: false,
            sim: 0,
            tool: None,
            model: None,
            model_of: None,
            shown: None,
            run: None,
            stale: Stale::default(),
            job: None,
            show: Show::Displacement,
            mode: 0,
            scale: 0.0,
            animate: false,
            speed: 0.5,
            selected: None,
            detail: false,
            reaction: None,
            status: None,
            sim_dialog: None,
            settings: None,
            diagram: None,
            scales: None,
            bar: ColorBar::default(),
            bar_open: false,
            animate_open: false,
            drag: false,
        }
    }
}

/// The unit of the Gravity load's acceleration field (the value is kept in mm/s²).
const GRAVITY_UNIT: &str = "mm/s²";
const BEAM: Color32 = Color32::from_rgb(60, 110, 200);
const NODE: Color32 = Color32::from_rgb(20, 30, 60);
const HOLD: Color32 = Color32::from_rgb(30, 150, 70);
const LOAD: Color32 = Color32::from_rgb(220, 60, 40);
const LINK: Color32 = Color32::from_rgb(170, 90, 200);
const HOVER: Color32 = Color32::from_rgb(255, 150, 0);
const STALE: Color32 = Color32::from_rgb(230, 170, 0);
const PLUS: Color32 = Color32::from_rgb(210, 50, 50);
const MINUS: Color32 = Color32::from_rgb(40, 90, 210);

/// Blue → green → red.
fn colour(t: Real) -> Color32 {
    let t = t.clamp(0.0, 1.0) as f32;
    let (r, g, b) = if t < 0.25 {
        (0.0, t * 4.0, 1.0)
    } else if t < 0.5 {
        (0.0, 1.0, 1.0 - (t - 0.25) * 4.0)
    } else if t < 0.75 {
        ((t - 0.5) * 4.0, 1.0, 0.0)
    } else {
        (1.0, 1.0 - (t - 0.75) * 4.0, 0.0)
    };
    Color32::from_rgb((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8)
}

/// A moment in the time of the user's computer.
fn local_time(secs: u64) -> String {
    chrono::DateTime::from_timestamp(secs as i64, 0).map_or_else(String::new, |t| {
        t.with_timezone(&chrono::Local)
            .format("%Y-%m-%d %H:%M")
            .to_string()
    })
}

/// The lightning mark of what is out of date, before a browser row.
fn stale_mark(ui: &mut egui::Ui, stale: bool) {
    let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::hover());
    if stale {
        super::icons::paint(
            ui.painter(),
            r,
            Icon::FaStale,
            &super::icons::Palette::enabled(),
        );
        resp.on_hover_text("Out of date: the assembly or the simulation changed since the results");
    }
}

/// The lightning mark in the margin left of a folder's header.
fn header_mark(ui: &egui::Ui, header: &egui::Response, stale: bool) {
    if !stale {
        return;
    }
    let r = header.rect;
    let at = Rect::from_center_size(
        Pos2::new(r.left() - 9.0, r.center().y),
        egui::vec2(13.0, 13.0),
    );
    super::icons::paint(
        ui.painter(),
        at,
        Icon::FaStale,
        &super::icons::Palette::enabled(),
    );
}

/// A free name like `Simulation:3`.
fn free_name(names: &[String]) -> String {
    (1..)
        .map(|n| format!("Simulation:{n}"))
        .find(|n| !names.contains(n))
        .unwrap_or_default()
}

impl CadCraftApp {
    /// The active simulation of the frame's document.
    fn fa_sim(&self) -> Option<&Simulation> {
        self.frame_asm()?.simulations.get(self.fa.sim)
    }

    /// Changes the frame's assembly document as one Undo step.
    fn fa_doc_edit(&mut self, label: &str, f: impl FnOnce(&mut crate::document::AssemblyDocument)) {
        self.checkpoint(label);
        let doc = self.frame_doc();
        if let Some(DocumentData::Assembly(a)) = self.project.document_mut(doc).map(|d| &mut d.data)
        {
            f(a);
        }
        self.fa_refresh();
    }

    /// Changes the active simulation as one Undo step.
    fn fa_edit(&mut self, label: &str, f: impl FnOnce(&mut Simulation)) {
        let i = self.fa.sim;
        self.fa_doc_edit(label, |a| {
            if let Some(s) = a.simulations.get_mut(i) {
                f(s);
            }
        });
    }

    /// Converts the model again when the simulation's inputs changed (after
    /// an Undo too), shows its saved results again when they changed, and
    /// marks what changed since them.
    fn fa_refresh(&mut self) {
        let Some(sim) = self.fa_sim() else {
            self.fa.model = None;
            self.fa.model_of = None;
            self.fa.shown = None;
            self.fa.run = None;
            self.fa.stale = Stale::default();
            return;
        };
        let inputs = sim.inputs();
        let new_inputs = self.fa.model_of.as_ref() != Some(&inputs);
        let new_results = sim.results.as_deref() != self.fa.shown.as_deref();
        if !new_inputs && !new_results {
            return;
        }
        let results = if new_results {
            sim.results.clone()
        } else {
            None
        };
        if new_inputs {
            self.fa.model = None;
            let linked = self.frame_linked();
            let converted = self
                .frame_asm()
                .map(|a| convert(&self.project, &linked, a, &inputs));
            match converted {
                Some(Ok(m)) => {
                    self.fa.status = None;
                    self.fa.model = Some(m);
                }
                Some(Err(e)) => self.fa.status = Some(e),
                None => {}
            }
            self.fa.model_of = Some(inputs);
        }
        if new_results {
            self.fa.run = results.as_deref().map(SimResults::restore);
            self.fa.shown = results;
            if self
                .fa
                .run
                .as_ref()
                .is_none_or(|r| matches!(r, Outcome::Static(_)))
            {
                self.fa.mode = 0;
            }
        }
        let stale = match (self.fa.shown.as_deref(), self.fa_sim()) {
            (Some(r), Some(s)) => r.stale(s, self.fa.model.as_ref()),
            _ => Stale::default(),
        };
        self.fa.stale = stale;
    }

    /// A ribbon command of the environment.
    pub(super) fn fa_command(&mut self, k: FaCmd) {
        match k {
            FaCmd::Begin => return self.fa_begin(),
            FaCmd::Finish => {
                self.fa = FaUi::default();
                self.scene_dirty = true;
                self.tab = super::ribbon::Tab::Environments;
                return;
            }
            FaCmd::Create => return self.fa_open_sim_dialog(None),
            FaCmd::Settings => {
                let s = self.frame_asm().map(|a| a.fa_settings).unwrap_or_default();
                self.fa.settings = Some(SettingsDialog {
                    tab: 0,
                    s,
                    tolerance: s.tolerance * 100.0,
                    points: s.beam_points as usize,
                });
                return;
            }
            FaCmd::Simulate => return self.fa_simulate(),
            FaCmd::Detail => {
                self.fa.detail = true;
                return;
            }
            FaCmd::Diagram => {
                self.fa.diagram = Some(DiagramDialog {
                    quantity: self.fa.show,
                    selected: self.fa.selected.is_some(),
                    scale: 1.0,
                });
                return;
            }
            FaCmd::Animate => {
                self.fa.animate_open = true;
                self.fa.animate = true;
                return;
            }
            FaCmd::Report => return self.fa_report(),
            FaCmd::ColorBar => {
                self.fa.bar_open = true;
                return;
            }
            _ => {}
        }
        let kind = match k {
            FaCmd::Fixed => Kind::Hold(HoldKind::Fixed),
            FaCmd::Pinned => Kind::Hold(HoldKind::Pinned),
            FaCmd::Floating => Kind::Hold(HoldKind::Floating),
            FaCmd::Custom => Kind::Hold(HoldKind::Custom),
            FaCmd::Force => Kind::Force,
            FaCmd::Continuous => Kind::Continuous,
            FaCmd::Moment => Kind::Moment,
            FaCmd::Axial => Kind::Axial,
            FaCmd::Bending => Kind::Bending,
            FaCmd::Gravity => Kind::Gravity,
            FaCmd::Node => Kind::Node,
            FaCmd::Release => Kind::Release,
            FaCmd::Link => Kind::Link,
            FaCmd::Material => Kind::Material,
            _ => Kind::Section,
        };
        let mut t = Tool::new(kind);
        if kind == Kind::Moment || kind == Kind::Axial || kind == Kind::Bending {
            t.value = 100.0;
        }
        if kind == Kind::Gravity {
            t.value = 9806.65;
        }
        if kind == Kind::Continuous {
            t.v = [0.0, 0.0, -1.0];
        }
        // A beam selected in the browser or the view is the first input.
        if matches!(kind, Kind::Section | Kind::Material | Kind::Release)
            && let Some(m) = self.fa.selected
        {
            t.at = Some(At::new(m, 0.0));
            self.fa_fill_beam(&mut t);
        }
        self.fa.tool = Some(t);
    }

    /// Beam Properties / Materials: the beam's current numbers and override.
    fn fa_fill_beam(&self, t: &mut Tool) {
        let Some(a) = t.at else {
            return;
        };
        let line = self.fa_line(a.member).cloned();
        let over = self
            .fa_sim()
            .and_then(|s| s.overrides.iter().find(|o| o.member == a.member).cloned());
        if let Some(l) = &line {
            let c = l.section;
            // Shown to 0.1 (a customized value is the user's anyway).
            t.numbers = [c.area, c.iu, c.iv, c.j].map(|v| (v * 10.0).round() / 10.0);
            t.material = l.material_name.clone().unwrap_or_default();
        }
        match t.kind {
            Kind::Section => t.customize = over.as_ref().is_some_and(BeamOverride::has_section),
            Kind::Material => {
                t.customize = over.as_ref().is_some_and(|o| o.material.is_some());
            }
            Kind::Release => {
                if let Some(r) = self
                    .fa_sim()
                    .and_then(|s| s.releases.iter().find(|r| r.member == a.member))
                {
                    t.a = r.start;
                    t.b = r.end;
                }
            }
            _ => {}
        }
    }

    /// Create Simulation (`None`) or Edit Simulation of simulation `edit`.
    fn fa_open_sim_dialog(&mut self, edit: Option<usize>) {
        let Some(a) = self.frame_asm() else {
            return;
        };
        let d = a.fa_settings;
        let names: Vec<String> = a.simulations.iter().map(|s| s.name.clone()).collect();
        let dialog = match edit.and_then(|i| a.simulations.get(i)) {
            Some(s) => SimDialog {
                edit,
                name: s.name.clone(),
                modal: matches!(s.kind, SimKind::Modal { .. }),
                count: match s.kind {
                    SimKind::Modal { count } => count as usize,
                    SimKind::Static => 8,
                },
                position: s.position,
                points: s.beam_points as usize,
                tolerance: s.tolerance * 100.0,
                links: s.auto_links,
            },
            None => SimDialog {
                edit: None,
                name: free_name(&names),
                modal: false,
                count: 8,
                position: None,
                points: d.beam_points as usize,
                tolerance: d.tolerance * 100.0,
                links: d.auto_links,
            },
        };
        self.fa.sim_dialog = Some(dialog);
    }

    /// Opens the environment: one simulation at least.
    fn fa_begin(&mut self) {
        if self.frame_ctx().is_none() {
            self.file_status = Some(Err("Frame Analysis: the assembly has no frame".into()));
            return;
        }
        let empty = self.frame_asm().is_some_and(|a| a.simulations.is_empty());
        if empty {
            let doc = self.frame_doc();
            self.checkpoint("Create Simulation");
            if let Some(DocumentData::Assembly(a)) =
                self.project.document_mut(doc).map(|d| &mut d.data)
            {
                let s = Simulation::with_settings("Simulation:1", SimKind::Static, &a.fa_settings);
                a.simulations.push(s);
            }
        }
        self.fa = FaUi {
            active: true,
            ..Default::default()
        };
        self.fa_refresh();
        self.tab = super::ribbon::Tab::FrameAnalysis;
        self.scene_dirty = true;
        if let Some(e) = self.fa.status.clone() {
            self.file_status = Some(Err(format!("Frame Analysis: {e}")));
        }
    }

    /// Simulate: refused without constraints, loads or when it can move;
    /// the model is never changed. The results are saved in the simulation.
    fn fa_simulate(&mut self) {
        if self.fa.job.is_some() {
            return;
        }
        self.fa_refresh();
        let Some(sim) = self.fa.model_of.clone() else {
            return;
        };
        let Some(model) = self.fa.model.clone() else {
            let e = self.fa.status.clone().unwrap_or_default();
            self.file_status = Some(Err(format!("Simulate: {e}")));
            return;
        };
        // A large modal run takes seconds (rule 20): the frame goes on.
        let (send, answer) = mpsc::channel();
        let of = sim.clone();
        std::thread::spawn(move || {
            let r = match sim.kind {
                SimKind::Static => static_of(model, &sim).map(|r| Outcome::Static(Box::new(r))),
                SimKind::Modal { count } => {
                    modes_of(model, count.max(1) as usize).map(|r| Outcome::Modal(Box::new(r)))
                }
            };
            let _ = send.send(r);
        });
        self.fa.job = Some(Job { of, answer });
    }

    /// Takes the answer of the run being solved, if it has come, and keeps it
    /// in the simulation.
    fn fa_poll(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.fa.job else {
            return;
        };
        if self.fa.model_of.as_ref() != Some(&job.of) {
            self.fa.job = None;
            return;
        }
        let r = match job.answer.try_recv() {
            Ok(r) => r,
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
                return;
            }
            Err(mpsc::TryRecvError::Disconnected) => Err("the solver stopped".to_owned()),
        };
        let of = job.of.clone();
        self.fa.job = None;
        match r {
            Ok(run) => {
                let saved = SimResults::of(&of, &run, now_seconds());
                self.fa.scale = 0.0;
                self.fa.mode = 0;
                self.fa.status = None;
                self.fa_edit("Simulate", |s| s.results = Some(Box::new(saved)));
                self.file_status = Some(Ok(
                    "Simulate: done, the results are kept in the simulation".into(),
                ));
            }
            Err(e) => {
                self.fa.status = Some(e.clone());
                self.file_status = Some(Err(format!("Simulate: {e}")));
            }
        }
    }

    fn fa_project(&self, p: &Point3, rect: Rect) -> Option<Pos2> {
        self.camera
            .project(&self.frame_place().transform_point(p), rect)
    }

    /// The place under the cursor: a node within the snap distance, else
    /// the beam's nearest point.
    fn fa_pick(&self, p: Pos2, rect: Rect) -> Option<At> {
        let m = self.fa.model.as_ref()?;
        let mut best: Option<(f32, At)> = None;
        for l in &m.lines {
            let (Some(a), Some(b)) = (
                self.fa_project(&l.start, rect),
                self.fa_project(&l.end, rect),
            ) else {
                continue;
            };
            let d = b - a;
            let t = ((p - a).dot(d) / d.length_sq().max(1e-6)).clamp(0.0, 1.0);
            let dist = (a + d * t).distance(p);
            if dist > super::overlay::CURVE_SNAP_PX * 1.5 {
                continue;
            }
            if best.as_ref().is_none_or(|x| dist < x.0) {
                let mut s = t as Real * l.length();
                // Snap to a node of this beam.
                let mut near = NODE_SNAP_PX;
                for n in &m.model.nodes {
                    let q = Point3::from(*n);
                    let on = (q - l.start).dot(&(l.end - l.start).normalize());
                    let foot = l.start + (l.end - l.start).normalize() * on;
                    if (foot - q).norm() > 1e-3 || on < -1e-3 || on > l.length() + 1e-3 {
                        continue;
                    }
                    if let Some(w) = self.fa_project(&q, rect)
                        && w.distance(p) < near
                    {
                        near = w.distance(p);
                        s = on.clamp(0.0, l.length());
                    }
                }
                best = Some((dist, At::new(l.member, s)));
            }
        }
        best.map(|b| b.1)
    }

    /// The nearest place on one member's beam (the grip's drag).
    fn fa_pick_on(&self, p: Pos2, rect: Rect, member: u32) -> Option<Real> {
        let l = self.fa_line(member)?;
        let (a, b) = (
            self.fa_project(&l.start, rect)?,
            self.fa_project(&l.end, rect)?,
        );
        let d = b - a;
        let t = ((p - a).dot(d) / d.length_sq().max(1e-6)).clamp(0.0, 1.0);
        Some(t as Real * l.length())
    }

    fn fa_line(&self, member: u32) -> Option<&BeamLine> {
        let m = self.fa.model.as_ref()?;
        m.lines.get(m.line_of(member)?)
    }

    /// The view while the environment is open.
    pub(super) fn fa_viewport(
        &mut self,
        ui: &mut egui::Ui,
        frame: &eframe::Frame,
        rect: Rect,
        response: &egui::Response,
        pointer: Option<Pos2>,
        on_cube: bool,
    ) {
        self.fa_refresh();
        self.fa_poll(ui.ctx());
        let painter = ui.painter_at(rect);
        self.render_view(ui, frame, rect, &painter);
        let hover = pointer
            .filter(|_| !on_cube)
            .and_then(|p| self.fa_pick(p, rect));
        self.fa_grip(ui, rect, response, on_cube);
        if response.clicked_by(egui::PointerButton::Primary) && !on_cube && !self.fa.drag {
            self.fa_click(hover);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Escape)) && self.fa.tool.is_some() {
            self.fa.tool = None;
        }
        if self.fa.tool.is_some() {
            response.context_menu(|ui| {
                self.step_menu(ui);
                ui.separator();
                self.ok_cancel_menu(ui);
            });
        }
        self.fa_draw(&painter, rect, hover);
        if self.fa.shown.is_some() && !self.fa.stale.is_current() {
            painter.text(
                Pos2::new(rect.center().x, rect.top() + 14.0),
                egui::Align2::CENTER_CENTER,
                "Results out of date: Simulate again",
                egui::FontId::proportional(14.0),
                STALE,
            );
        }
        self.draw_cursor_value(ui.ctx(), &painter, rect, pointer);
        if self.fa.animate {
            ui.ctx().request_repaint();
        }
        self.fa_windows(ui.ctx());
    }

    /// The grip of an open panel's place: dragged along its beam, it moves
    /// the offset (the same value as the panel's Offset).
    fn fa_grip(&mut self, ui: &egui::Ui, rect: Rect, response: &egui::Response, on_cube: bool) {
        let Some(t) = self.fa.tool.as_ref() else {
            self.fa.drag = false;
            return;
        };
        let Some(a) = t.at.filter(|_| !t.takes_beam() && t.kind != Kind::Link) else {
            return;
        };
        if response.drag_started_by(egui::PointerButton::Primary) && !on_cube {
            let origin = ui.input(|i| i.pointer.press_origin());
            let grip = self
                .fa_line(a.member)
                .map(|l| l.at(a.s))
                .and_then(|p| self.fa_project(&p, rect));
            if let (Some(o), Some(g)) = (origin, grip) {
                self.fa.drag = o.distance(g) <= GRIP_PX;
            }
        }
        if self.fa.drag {
            if let Some(p) = response.interact_pointer_pos()
                && let Some(s) = self.fa_pick_on(p, rect, a.member)
            {
                let len = self.fa_line(a.member).map_or(1.0, BeamLine::length);
                if let Some(t) = self.fa.tool.as_mut()
                    && let Some(at) = t.at.as_mut()
                {
                    // Whole millimetres, as the grip moves.
                    at.s = s.round().min(len);
                    t.rel = at.s / len.max(1e-9);
                }
            }
            if !response.dragged() {
                self.fa.drag = false;
            }
        }
    }

    /// The status bar's prompt.
    pub(super) fn fa_prompt(&self) -> String {
        if self.fa.job.is_some() && self.fa.tool.is_none() {
            return "Simulate: solving...".to_owned();
        }
        self.fa.tool.as_ref().map_or_else(
            || "Frame Analysis: add constraints and loads, then Simulate".to_owned(),
            |t| t.prompt().to_owned(),
        )
    }

    /// Is a panel of the environment open?
    pub(super) fn fa_tool_open(&self) -> bool {
        self.fa.tool.is_some()
    }

    /// The open panel's inputs, for Next and Back.
    pub(super) fn fa_flow(&self) -> Option<Flow> {
        self.fa.tool.as_ref().map(Tool::flow)
    }

    /// Makes an input of the open panel active; false when none is open.
    pub(super) fn fa_step_activate(&mut self, key: &str) -> bool {
        let Some(t) = self.fa.tool.as_mut() else {
            return false;
        };
        t.repick = key == "parent";
        true
    }

    fn fa_click(&mut self, hit: Option<At>) {
        let len = hit
            .and_then(|a| self.fa_line(a.member))
            .map_or(0.0, BeamLine::length);
        let Some(t) = self.fa.tool.as_mut() else {
            self.fa.selected = hit.map(|a| a.member);
            return;
        };
        let Some(at) = hit else {
            return;
        };
        if t.kind == Kind::Link && t.at.is_some() && !t.repick {
            if t.at != Some(at) && !t.children.contains(&at) {
                t.children.push(at);
            }
            return;
        }
        if t.kind == Kind::Continuous && t.length == 0.0 {
            t.length = len;
        }
        t.at = Some(at);
        t.rel = at.s / len.max(1e-9);
        t.repick = false;
        if t.takes_beam() {
            let mut t = t.clone();
            self.fa_fill_beam(&mut t);
            self.fa.tool = Some(t);
        }
    }

    fn fa_draw(&self, painter: &egui::Painter, rect: Rect, hover: Option<At>) {
        let shown = self.fa.run.as_ref().map(Outcome::model);
        let Some(m) = self.fa.model.as_ref().or(shown) else {
            return;
        };
        let at = |a: &At| -> Option<Point3> { m.line_of(a.member).map(|l| m.lines[l].point(a)) };
        if let Some(run) = self.fa.run.as_ref() {
            self.fa_draw_results(painter, rect, run);
        } else {
            for l in &m.lines {
                if let (Some(a), Some(b)) = (
                    self.fa_project(&l.start, rect),
                    self.fa_project(&l.end, rect),
                ) {
                    let w = if self.fa.selected == Some(l.member) {
                        4.0
                    } else {
                        2.5
                    };
                    painter.line_segment([a, b], Stroke::new(w, BEAM));
                }
            }
        }
        for n in &m.model.nodes {
            if let Some(q) = self.fa_project(&Point3::from(*n), rect) {
                painter.circle_filled(q, 2.5, NODE);
            }
        }
        for l in &m.model.links {
            let (a, b) = (m.model.nodes[l.parent], m.model.nodes[l.child]);
            if let (Some(a), Some(b)) = (
                self.fa_project(&Point3::from(a), rect),
                self.fa_project(&Point3::from(b), rect),
            ) {
                painter.line_segment([a, b], Stroke::new(2.0, LINK));
            }
        }
        // Out-of-date beams in the mark's colour.
        for member in &self.fa.stale.beams {
            if let Some(l) = m.line_of(*member).map(|i| &m.lines[i])
                && let (Some(a), Some(b)) = (
                    self.fa_project(&l.start, rect),
                    self.fa_project(&l.end, rect),
                )
            {
                painter.line_segment([a, b], Stroke::new(1.5, STALE));
            }
        }
        let Some(sim) = self.fa_sim() else {
            return;
        };
        for c in sim.constraints.iter().filter(|c| !c.suppressed) {
            if let Some(q) = at(&c.at).and_then(|p| self.fa_project(&p, rect)) {
                self.fa_hold_glyph(painter, q, c.hold);
            }
        }
        for l in sim.loads.iter().filter(|l| !l.suppressed) {
            self.fa_load_glyph(painter, rect, m, &l.kind);
        }
        if let Some(a) = hover
            && let Some(q) = at(&a).and_then(|p| self.fa_project(&p, rect))
        {
            painter.circle_stroke(q, 6.0, Stroke::new(2.0, HOVER));
        }
        if let Some(t) = &self.fa.tool {
            if t.takes_beam()
                && let Some(l) = t.at.and_then(|a| m.line_of(a.member)).map(|i| &m.lines[i])
                && let (Some(a), Some(b)) = (
                    self.fa_project(&l.start, rect),
                    self.fa_project(&l.end, rect),
                )
            {
                painter.line_segment([a, b], Stroke::new(5.0, HOVER));
            }
            let len = |a: &At| m.line_of(a.member).map(|l| m.lines[l].length());
            let place = t.place(t.at.as_ref().and_then(len));
            for a in place.iter().chain(&t.children) {
                if let Some(q) = at(a).and_then(|p| self.fa_project(&p, rect)) {
                    painter.circle_filled(q, 5.0, HOVER);
                    if Some(a) == place.as_ref() && !t.takes_beam() && t.kind != Kind::Link {
                        // The grip.
                        painter.circle_stroke(q, GRIP_PX, Stroke::new(1.5, HOVER));
                    }
                }
            }
        }
    }

    fn fa_hold_glyph(&self, painter: &egui::Painter, q: Pos2, h: Hold) {
        let s = 9.0;
        let stroke = Stroke::new(2.0, HOLD);
        match h {
            Hold::Fixed => {
                painter.rect_stroke(
                    Rect::from_center_size(q, egui::vec2(s * 1.6, s * 1.6)),
                    0.0,
                    stroke,
                    egui::StrokeKind::Middle,
                );
                painter.line_segment([q + egui::vec2(-s, s), q + egui::vec2(s, -s)], stroke);
            }
            Hold::Pinned => {
                painter.add(egui::Shape::closed_line(
                    vec![q, q + egui::vec2(-s, s * 1.6), q + egui::vec2(s, s * 1.6)],
                    stroke,
                ));
            }
            Hold::Floating { .. } => {
                painter.add(egui::Shape::closed_line(
                    vec![q, q + egui::vec2(-s, s * 1.3), q + egui::vec2(s, s * 1.3)],
                    stroke,
                ));
                painter.line_segment(
                    [q + egui::vec2(-s, s * 1.9), q + egui::vec2(s, s * 1.9)],
                    stroke,
                );
            }
            Hold::Custom { .. } => {
                painter.circle_stroke(q, s * 0.8, stroke);
            }
        }
    }

    fn fa_arrow(&self, painter: &egui::Painter, rect: Rect, tip: Point3, dir: Vector3, size: Real) {
        let Some(d) = dir.try_normalize(1e-12) else {
            return;
        };
        let tail = tip - d * size;
        if let (Some(a), Some(b)) = (self.fa_project(&tail, rect), self.fa_project(&tip, rect)) {
            let stroke = Stroke::new(2.0, LOAD);
            painter.line_segment([a, b], stroke);
            let n = (b - a).normalized();
            if (b - a).length() > 1.0 {
                let w = n.rot90() * 4.0;
                painter.line_segment([b, b - n * 9.0 + w], stroke);
                painter.line_segment([b, b - n * 9.0 - w], stroke);
            }
        }
    }

    fn fa_load_glyph(&self, painter: &egui::Painter, rect: Rect, m: &Converted, k: &FaLoadKind) {
        let size = model_size(m) * 0.1;
        let line = |a: &At| m.line_of(a.member).map(|l| &m.lines[l]);
        let v = |a: &[Real; 3]| Vector3::new(a[0], a[1], a[2]);
        match k {
            FaLoadKind::Force { at: a, f, local } => {
                if let Some(l) = line(a) {
                    let dir = local.map_or_else(|| v(f), |x| l.to_global(&x));
                    self.fa_arrow(painter, rect, l.point(a), dir, size);
                }
            }
            FaLoadKind::Moment { at: a, .. }
            | FaLoadKind::AxialMoment { at: a, .. }
            | FaLoadKind::BendingMoment { at: a, .. } => {
                if let Some(q) = line(a)
                    .map(|l| l.point(a))
                    .and_then(|p| self.fa_project(&p, rect))
                {
                    painter.add(egui::Shape::circle_stroke(q, 10.0, Stroke::new(2.0, LOAD)));
                    painter.circle_filled(q + egui::vec2(10.0, 0.0), 3.0, LOAD);
                }
            }
            FaLoadKind::Continuous {
                member,
                from,
                to,
                q,
            } => {
                let Some(l) = m.line_of(*member).map(|i| &m.lines[i]) else {
                    return;
                };
                let (a, b) = (from.max(0.0), to.min(l.length()));
                let n = 6;
                for i in 0..=n {
                    let s = a + (b - a) * i as Real / n as Real;
                    self.fa_arrow(painter, rect, l.at(s), v(q), size * 0.7);
                }
            }
            FaLoadKind::Gravity { g } => {
                if let Some(l) = m.lines.first() {
                    self.fa_arrow(painter, rect, l.at(l.length() / 2.0), v(g), size * 1.5);
                }
            }
        }
    }

    fn fa_draw_results(&self, painter: &egui::Painter, rect: Rect, run: &Outcome) {
        let wave = if self.fa.animate {
            let t = painter.ctx().input(|i| i.time);
            (t * self.fa.speed.max(0.01) * std::f64::consts::TAU).sin()
        } else {
            1.0
        };
        let m = run.model();
        let size = model_size(m);
        match run {
            Outcome::Static(r) => {
                let big = largest(&r.members, |_, s| Show::Displacement.of(s, &BLANK));
                let scale = self.deform_scale(size, big) * wave;
                let c = self.bar_range(r);
                for mem in &r.members {
                    let l = &m.lines[mem.line];
                    let pts: Vec<(Option<Pos2>, Real)> = mem
                        .stations
                        .iter()
                        .map(|s| {
                            let d = s.displacement;
                            let p = l.at(s.s) + Vector3::new(d[0], d[1], d[2]) * scale;
                            (self.fa_project(&p, rect), self.fa.show.of(s, &l.section))
                        })
                        .collect();
                    for w in pts.windows(2) {
                        if let (Some(a), Some(b)) = (w[0].0, w[1].0) {
                            let t = (w[0].1 + w[1].1) / 2.0;
                            let width = if self.fa.selected == Some(l.member) {
                                7.0
                            } else {
                                5.0
                            };
                            let k = self.bar_colour((t - c.0) / (c.1 - c.0).max(1e-12));
                            painter.line_segment([a, b], Stroke::new(width, k));
                        }
                    }
                }
                self.fa_diagrams(painter, rect, r, size);
                self.fa_legend(painter, rect, c, self.fa.show.unit());
            }
            Outcome::Modal(r) => {
                let Some(mode) = r.modes.get(self.fa.mode) else {
                    return;
                };
                let scale = size * 0.1 * wave;
                // Each beam along its own curve (the elements' cubics).
                for p in &m.pieces {
                    let l = &m.lines[p.line];
                    let pts: Vec<Pos2> = mode
                        .along
                        .get(p.beam)
                        .into_iter()
                        .flatten()
                        .filter_map(|(s, d)| {
                            let q = l.at(p.from + s) + Vector3::new(d[0], d[1], d[2]) * scale;
                            self.fa_project(&q, rect)
                        })
                        .collect();
                    painter.add(egui::Shape::line(pts, Stroke::new(4.0, HOVER)));
                }
                painter.text(
                    Pos2::new(rect.left() + 18.0, rect.top() + 26.0),
                    egui::Align2::LEFT_CENTER,
                    format!("Mode {}: {:.3} Hz", self.fa.mode + 1, mode.hz),
                    egui::FontId::proportional(14.0),
                    super::theme::canvas().dimension,
                );
            }
        }
    }

    /// The user diagrams on the beams.
    fn fa_diagrams(&self, painter: &egui::Painter, rect: Rect, r: &StaticResult, size: Real) {
        let Some(sim) = self.fa_sim() else {
            return;
        };
        let settings = self.frame_asm().map(|a| a.fa_settings).unwrap_or_default();
        for d in &sim.diagrams {
            let big = largest(&r.members, |m, s| {
                d.quantity.of(s, &r.model.lines[m.line].section)
            });
            if big <= 1e-12 {
                continue;
            }
            let per = d.scale * 0.1 * size / big;
            let ink = |v: Real| {
                if !settings.differentiated {
                    LOAD
                } else if v >= 0.0 {
                    PLUS
                } else {
                    MINUS
                }
            };
            for mem in &r.members {
                if !d.members.is_empty() && !d.members.contains(&mem.member) {
                    continue;
                }
                let l = &r.model.lines[mem.line];
                let pts = diagram_line(l, &mem.stations, d.quantity, per);
                let screen: Vec<(Option<Pos2>, Option<Pos2>, Real)> = pts
                    .iter()
                    .map(|(b, t, v)| (self.fa_project(b, rect), self.fa_project(t, rect), *v))
                    .collect();
                for w in screen.windows(2) {
                    if let ((Some(b0), Some(t0), v0), (Some(b1), Some(t1), v1)) = (w[0], w[1]) {
                        let k = ink((v0 + v1) / 2.0);
                        if settings.filled {
                            let fill = Color32::from_rgba_unmultiplied(k.r(), k.g(), k.b(), 70);
                            painter.add(egui::Shape::convex_polygon(
                                vec![b0, t0, t1, b1],
                                fill,
                                Stroke::NONE,
                            ));
                        } else {
                            painter.line_segment([b0, t0], Stroke::new(1.0, k));
                        }
                        painter.line_segment([t0, t1], Stroke::new(2.0, k));
                    }
                }
                // The beam's extreme value at its place.
                if let Some((_, t, v)) = pts
                    .iter()
                    .max_by(|a, b| a.2.abs().total_cmp(&b.2.abs()))
                    .copied()
                    && v.abs() >= 0.01 * big
                    && let Some(q) = self.fa_project(&t, rect)
                {
                    painter.text(
                        q + egui::vec2(4.0, -4.0),
                        egui::Align2::LEFT_BOTTOM,
                        format!("{} {v:.2} {}", d.quantity.label(), d.quantity.unit()),
                        egui::FontId::proportional(11.0),
                        ink(v),
                    );
                }
            }
        }
    }

    /// The colour bar's range: the results' or the user's.
    fn bar_range(&self, r: &StaticResult) -> (Real, Real) {
        if !self.fa.bar.automatic {
            return (
                self.fa.bar.min,
                self.fa.bar.max.max(self.fa.bar.min + 1e-12),
            );
        }
        self.show_range(r)
    }

    /// A colour of the bar, in bands when it has steps.
    fn bar_colour(&self, t: Real) -> Color32 {
        let n = self.fa.bar.steps;
        if n == 0 {
            return colour(t);
        }
        let k = (t.clamp(0.0, 1.0) * n as Real).floor().min(n as Real - 1.0);
        colour((k + 0.5) / n as Real)
    }

    /// The range of the shown value over all members.
    fn show_range(&self, r: &StaticResult) -> (Real, Real) {
        let mut lo = Real::INFINITY;
        let mut hi = Real::NEG_INFINITY;
        for m in &r.members {
            let c = r.model.lines[m.line].section;
            for s in &m.stations {
                let v = self.fa.show.of(s, &c);
                lo = lo.min(v);
                hi = hi.max(v);
            }
        }
        (lo.min(hi), hi)
    }

    /// Screen scale of the deformation: the user's, else 5 % of the model.
    fn deform_scale(&self, size: Real, big: Real) -> Real {
        if self.fa.scale > 0.0 {
            self.fa.scale
        } else if big > 1e-12 {
            0.05 * size / big
        } else {
            1.0
        }
    }

    fn fa_legend(&self, painter: &egui::Painter, rect: Rect, c: (Real, Real), unit: &str) {
        let w = 16.0;
        let x = if self.fa.bar.right {
            rect.right() - 110.0
        } else {
            rect.left() + 18.0
        };
        // On the right it stands below the View Cube.
        let top = rect.top() + if self.fa.bar.right { 190.0 } else { 40.0 };
        let h = 200.0;
        let n = 40;
        for i in 0..n {
            let t = 1.0 - (i as Real + 0.5) / n as Real;
            let y = top + h * i as f32 / n as f32;
            painter.rect_filled(
                Rect::from_min_size(Pos2::new(x, y), egui::vec2(w, h / n as f32 + 1.0)),
                0.0,
                self.bar_colour(t),
            );
        }
        let font = egui::FontId::proportional(12.0);
        let ink = super::theme::canvas().dimension;
        for (k, v) in [(0.0, c.1), (0.5, (c.0 + c.1) / 2.0), (1.0, c.0)] {
            painter.text(
                Pos2::new(x + w + 6.0, top + h * k),
                egui::Align2::LEFT_CENTER,
                format!("{v:.3} {unit}"),
                font.clone(),
                ink,
            );
        }
        painter.text(
            Pos2::new(x, top - 14.0),
            egui::Align2::LEFT_CENTER,
            self.fa.show.label(),
            egui::FontId::proportional(13.0),
            ink,
        );
    }

    /// The Properties panel of the environment.
    pub(super) fn fa_properties(&mut self, ui: &mut egui::Ui) {
        if self.fa.tool.is_some() {
            self.fa_panel(ui);
            return;
        }
        ui.label(RichText::new("Frame Analysis").heading());
        ui.separator();
        if let Some(e) = &self.fa.status {
            ui.colored_label(super::theme::tokens().error, e);
        }
        if self.fa.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Solving...");
            });
        }
        if let Some(m) = &self.fa.model {
            ui.label(format!(
                "{} beams, {} nodes, {} rigid links",
                m.lines.len(),
                m.model.nodes.len(),
                m.model.links.len()
            ));
            for w in &m.warnings {
                ui.add(
                    egui::Label::new(RichText::new(w).color(super::theme::tokens().warning)).wrap(),
                );
            }
        }
        if let Some(r) = &self.fa.shown {
            ui.separator();
            ui.label(format!("Results of {}", local_time(r.ran_at)));
            if !self.fa.stale.is_current() {
                ui.add(
                    egui::Label::new(
                        RichText::new(
                            "Out of date: the assembly or the simulation changed. Simulate again.",
                        )
                        .color(super::theme::tokens().warning),
                    )
                    .wrap(),
                );
            }
            // 0 alone read as "no deformation" while one was drawn: name the
            // factor the view uses.
            let auto = match &self.fa.run {
                Some(Outcome::Static(r)) if self.fa.scale <= 0.0 => {
                    let big = largest(&r.members, |_, s| Show::Displacement.of(s, &BLANK));
                    Some(self.deform_scale(model_size(&r.model), big))
                }
                _ => None,
            };
            ui.horizontal_wrapped(|ui| {
                ui.label("Display scale");
                ui.add(ExprValue::new(&mut self.fa.scale).range(0.0..=1.0e9))
                    .on_hover_text("0 = automatic (5 % of the model)");
                if let Some(a) = auto {
                    ui.label(format!("auto × {a:.0}"));
                }
            });
            ui.checkbox(&mut self.fa.animate, "Animate");
        }
        let Some(Outcome::Static(r)) = &self.fa.run else {
            return;
        };
        let c = self.show_range(r);
        ui.label(format!(
            "{}: {:.3} … {:.3} {}",
            self.fa.show.label(),
            c.0,
            c.1,
            self.fa.show.unit()
        ));
        let stress = largest(&r.members, |m, s| {
            let c = r.model.lines[m.line].section;
            s.s_max(&c).abs().max(s.s_min(&c).abs())
        });
        ui.label(format!("Largest normal stress: {stress:.2} MPa"));
        if let Some(y) = r
            .model
            .lines
            .iter()
            .filter_map(|l| l.yield_strength)
            .reduce(Real::min)
            && stress > 0.0
        {
            ui.label(format!("Safety factor to yield: {:.2}", y / stress));
        }
        let Some(sim) = self.fa_sim() else {
            return;
        };
        if r.solution.reactions.is_empty() && r.solution.skew_reactions.is_empty() {
            return;
        }
        ui.separator();
        ui.label(RichText::new("Reactions").strong());
        let focus = self.fa.reaction;
        for ((k, _), v) in r.model.held.iter().zip(&r.solution.reactions) {
            let name = sim.constraints.get(*k).map_or("", |c| c.hold.label());
            let text = format!(
                "{name}:{} F {:.1} {:.1} {:.1} N, M {:.1} {:.1} {:.1} N m",
                k + 1,
                v[0],
                v[1],
                v[2],
                v[3] / 1000.0,
                v[4] / 1000.0,
                v[5] / 1000.0
            );
            let t = if focus == Some(*k) {
                RichText::new(text).strong()
            } else {
                RichText::new(text)
            };
            ui.add(egui::Label::new(t).wrap());
        }
        for (k, v) in r.model.held_skew.iter().zip(&r.solution.skew_reactions) {
            let text = format!("Floating:{} F {v:.1} N along its beam axis", k + 1);
            let t = if focus == Some(*k) {
                RichText::new(text).strong()
            } else {
                RichText::new(text)
            };
            ui.add(egui::Label::new(t).wrap());
        }
    }

    fn fa_panel(&mut self, ui: &mut egui::Ui) {
        let Some(mut t) = self.fa.tool.take() else {
            return;
        };
        let title = t.title();
        self.panel_header(ui, t.icon(), title);
        let line = t.at.and_then(|a| self.fa_line(a.member).cloned());
        let length = line.as_ref().map(BeamLine::length);
        let lib = crate::materials::with_user();
        egui::Grid::new("fa_panel")
            .num_columns(2)
            .spacing([8.0, 6.0])
            .min_col_width(super::panels::label_width(ui.ctx()))
            .show(ui, |ui| {
                let row = |ui: &mut egui::Ui, label: &str, v: &mut Real, suffix: &str| {
                    super::panels::plabel(ui, label);
                    ui.add(ExprValue::new(v).suffix(suffix.to_owned()).cursor(label));
                    ui.end_row();
                };
                let shown = |ui: &mut egui::Ui, label: &str, v: String| {
                    super::panels::plabel(ui, label);
                    ui.label(v);
                    ui.end_row();
                };
                if t.kind != Kind::Gravity {
                    ui.label(if t.takes_beam() { "Beam" } else { "Location" });
                    ui.label(line.as_ref().map_or("Select".to_owned(), |l| l.name.clone()));
                    ui.end_row();
                }
                if let (Some(len), false) = (length, t.takes_beam()) {
                    if t.relative {
                        row(ui, "Offset (relative)", &mut t.rel, "");
                        t.rel = t.rel.clamp(0.0, 1.0);
                        if let Some(a) = t.at.as_mut() {
                            a.s = t.rel * len;
                        }
                    } else if let Some(a) = t.at.as_mut() {
                        row(ui, "Offset", &mut a.s, " mm");
                        a.s = a.s.clamp(0.0, len);
                        t.rel = a.s / len.max(1e-9);
                    }
                    super::panels::plabel(ui, "Relative");
                    ui.checkbox(&mut t.relative, "").on_hover_text(
                        "The offset is a fraction of the beam's length (0 start, 1 end) and follows the beam when it changes",
                    );
                    ui.end_row();
                }
                match t.kind {
                    Kind::Hold(HoldKind::Floating) => {
                        super::panels::plabel(ui, "Direction held");
                        let names = if t.beam_axes {
                            ["Beam X", "Beam Y", "Beam Z"]
                        } else {
                            ["X", "Y", "Z"]
                        };
                        egui::ComboBox::from_id_salt("fa_axis")
                            .selected_text(names[t.axis.min(2)])
                            .show_ui(ui, |ui| {
                                for (i, n) in names.iter().enumerate() {
                                    ui.selectable_value(&mut t.axis, i, *n);
                                }
                            });
                        ui.end_row();
                    }
                    Kind::Hold(HoldKind::Custom) => {
                        for (i, n) in ["X", "Y", "Z", "Rx", "Ry", "Rz"].iter().enumerate() {
                            super::panels::plabel(ui, &format!("Hold {n}"));
                            ui.checkbox(&mut t.a[i], "");
                            ui.end_row();
                        }
                    }
                    Kind::Force => {
                        if t.components {
                            let (x, y, z) = if t.beam_axes {
                                ("Fx beam (N)", "Fy beam (N)", "Fz beam (N)")
                            } else {
                                ("Fx (N)", "Fy (N)", "Fz (N)")
                            };
                            row(ui, x, &mut t.v[0], "");
                            row(ui, y, &mut t.v[1], "");
                            row(ui, z, &mut t.v[2], "");
                        } else {
                            row(ui, "Magnitude (N)", &mut t.value, "");
                            row(ui, "Angle of Plane", &mut t.plane, "°");
                            row(ui, "Angle in Plane", &mut t.in_plane, "°");
                        }
                    }
                    Kind::Continuous => {
                        row(ui, "Qx (N/mm)", &mut t.v[0], "");
                        row(ui, "Qy (N/mm)", &mut t.v[1], "");
                        row(ui, "Qz (N/mm)", &mut t.v[2], "");
                    }
                    Kind::Moment => {
                        row(ui, "Mx (N m)", &mut t.v[0], "");
                        row(ui, "My (N m)", &mut t.v[1], "");
                        row(ui, "Mz (N m)", &mut t.v[2], "");
                    }
                    Kind::Axial => row(ui, "Moment (N m)", &mut t.value, ""),
                    Kind::Bending => {
                        row(ui, "Moment (N m)", &mut t.value, "");
                        row(ui, "Plane angle", &mut t.plane, "°");
                    }
                    Kind::Gravity => {
                        super::panels::plabel(ui, "Direction");
                        egui::ComboBox::from_id_salt("fa_grav")
                            .selected_text(["X", "Y", "Z"][t.axis.min(2)])
                            .show_ui(ui, |ui| {
                                for (i, n) in ["X", "Y", "Z"].iter().enumerate() {
                                    ui.selectable_value(&mut t.axis, i, *n);
                                }
                            });
                        ui.end_row();
                        super::panels::plabel(ui, "Opposite");
                        ui.checkbox(&mut t.negative, "");
                        ui.end_row();
                        // A quantity (rule 13): shown in mm/s², `9.81 m/s^2` typed is
                        // converted.
                        super::panels::plabel(ui, "Acceleration");
                        ui.add(
                            ExprValue::new(&mut t.value)
                                .unit(GRAVITY_UNIT)
                                .cursor("Acceleration"),
                        );
                        ui.end_row();
                    }
                    Kind::Release => {
                        for (end, flags) in [("Start", &mut t.a), ("End", &mut t.b)] {
                            for (i, n) in ["Fz", "Fx", "Fy", "Mz", "Mx", "My"].iter().enumerate() {
                                super::panels::plabel(ui, &format!("{end} {n} released"));
                                ui.checkbox(&mut flags[i], "");
                                ui.end_row();
                            }
                        }
                    }
                    Kind::Link => {
                        super::panels::plabel(ui, "Children");
                        ui.label(format!("{}", t.children.len()));
                        ui.end_row();
                    }
                    Kind::Section => {
                        if let Some(l) = &line {
                            shown(ui, "Section", l.section_name.clone());
                        }
                        super::panels::plabel(ui, "Customize");
                        ui.checkbox(&mut t.customize, "").on_hover_text(
                            "Overrides the section's numbers in this simulation (the Sections folder lists them)",
                        );
                        ui.end_row();
                        let names = ["A (mm²)", "Ix (mm⁴)", "Iy (mm⁴)", "J (mm⁴)"];
                        for (i, n) in names.iter().enumerate() {
                            super::panels::plabel(ui, n);
                            ui.add_enabled(t.customize, ExprValue::new(&mut t.numbers[i]).cursor(n));
                            ui.end_row();
                        }
                        if let Some(l) = &line {
                            let c = l.section;
                            shown(ui, "Wx (mm³)", format!("{:.1}", c.wu));
                            shown(ui, "Wy (mm³)", format!("{:.1}", c.wv));
                            shown(ui, "Wz (mm³)", format!("{:.1}", c.wt));
                        }
                    }
                    Kind::Material => {
                        if let Some(l) = &line {
                            shown(
                                ui,
                                "Material",
                                l.material_name.clone().unwrap_or_else(|| "(none)".into()),
                            );
                        }
                        super::panels::plabel(ui, "Customize");
                        ui.checkbox(&mut t.customize, "").on_hover_text(
                            "Takes another material of the library in this simulation (the Materials folder lists them)",
                        );
                        ui.end_row();
                        super::panels::plabel(ui, "New material");
                        ui.add_enabled_ui(t.customize, |ui| {
                            egui::ComboBox::from_id_salt("fa_material")
                                .selected_text(if t.material.is_empty() {
                                    "Select"
                                } else {
                                    t.material.as_str()
                                })
                                .show_ui(ui, |ui| {
                                    for m in lib.materials.iter().filter(|m| m.youngs_modulus.is_some()) {
                                        ui.selectable_value(&mut t.material, m.name.clone(), &m.name);
                                    }
                                });
                        });
                        ui.end_row();
                        let pick = lib.material(&t.material);
                        let e = if t.customize {
                            pick.and_then(|m| m.youngs_modulus).map(|g| g * 1000.0)
                        } else {
                            line.as_ref().map(|l| l.material.e)
                        };
                        // g/cm³, as the material library keeps it.
                        let rho = if t.customize {
                            pick.map(|m| m.density)
                        } else {
                            line.as_ref().map(|l| l.material.rho * 1e9)
                        };
                        let y = if t.customize {
                            pick.and_then(|m| m.yield_strength)
                        } else {
                            line.as_ref().and_then(|l| l.yield_strength)
                        };
                        let f = |v: Option<Real>, unit: &str| {
                            v.map_or("-".into(), |v| format!("{v:.0} {unit}"))
                        };
                        shown(ui, "Young's modulus", f(e, "MPa"));
                        shown(
                            ui,
                            "Density",
                            rho.map_or("-".into(), |v| format!("{v:.2} g/cm³")),
                        );
                        shown(ui, "Yield strength", f(y, "MPa"));
                    }
                    _ => {}
                }
            });
        // More Options: what Inventor's HUD keeps out of sight.
        if matches!(
            t.kind,
            Kind::Force | Kind::Continuous | Kind::Hold(HoldKind::Floating)
        ) {
            let r = egui::CollapsingHeader::new("More Options")
                .open(Some(t.more))
                .show(ui, |ui| match t.kind {
                    Kind::Force => {
                        ui.checkbox(&mut t.components, "Vector Components");
                        ui.add_enabled(
                            t.components,
                            egui::Checkbox::new(&mut t.beam_axes, "In the beam's axes"),
                        )
                        .on_hover_text(
                            "X and Y of the section, Z along the beam: the force turns with the beam",
                        );
                    }
                    Kind::Continuous => {
                        ui.checkbox(&mut t.custom_size, "Custom size");
                        if t.custom_size {
                            ui.horizontal(|ui| {
                                ui.label("Offset");
                                ui.add(ExprValue::new(&mut t.from).suffix(" mm").cursor("Offset"));
                            });
                            ui.horizontal(|ui| {
                                ui.label("Length");
                                ui.add(ExprValue::new(&mut t.length).suffix(" mm").cursor("Length"));
                            });
                        }
                    }
                    _ => {
                        ui.checkbox(&mut t.beam_axes, "In the beam's axes").on_hover_text(
                            "The held direction is an axis of the beam, not of the assembly",
                        );
                    }
                });
            if r.header_response.clicked() {
                t.more = !t.more;
            }
        }
        let ready = t.ready();
        let mut ok = false;
        let mut cancel = false;
        super::theme::panel_footer(ui, |ui| {
            ok = ui
                .add_enabled(ready, super::theme::ok_button("OK"))
                .clicked();
            cancel = ui.button("Cancel").clicked();
        });
        ok |= super::keys::panel_ok_key(ui, ready);
        if cancel {
            return;
        }
        if ok {
            self.fa_apply(&t, length);
            return;
        }
        self.fa.tool = Some(t);
    }

    fn fa_apply(&mut self, t: &Tool, length: Option<Real>) {
        let k = |v: Real| v * 1000.0;
        let place = t.place(length);
        let load = |kind| FaLoad {
            kind,
            suppressed: false,
        };
        let title = t.title();
        let t = t.clone();
        let global = t.at.and_then(|a| self.fa_line(a.member).cloned());
        // A place on no member (Gravity) needs none below.
        self.fa_edit(title, |s| {
            let a = place.unwrap_or(At::new(0, 0.0));
            let put_load = |s: &mut Simulation, l: FaLoad| match t.edit {
                Some(i) if i < s.loads.len() => {
                    let suppressed = s.loads[i].suppressed;
                    s.loads[i] = FaLoad { suppressed, ..l };
                }
                _ => s.loads.push(l),
            };
            match t.kind {
                Kind::Hold(h) => {
                    let hold = match h {
                        HoldKind::Fixed => Hold::Fixed,
                        HoldKind::Pinned => Hold::Pinned,
                        HoldKind::Floating => Hold::Floating {
                            axis: t.axis.min(2) as u8,
                            beam: t.beam_axes,
                        },
                        HoldKind::Custom => Hold::Custom { dofs: t.a },
                    };
                    let c = FaConstraint {
                        at: a,
                        hold,
                        suppressed: false,
                    };
                    match t.edit {
                        Some(i) if i < s.constraints.len() => {
                            s.constraints[i] = FaConstraint {
                                suppressed: s.constraints[i].suppressed,
                                ..c
                            };
                        }
                        _ => s.constraints.push(c),
                    }
                }
                Kind::Force => {
                    let local = (t.components && t.beam_axes).then_some(t.v);
                    let f = match (&local, &global) {
                        (Some(v), Some(l)) => {
                            let g = l.to_global(v);
                            [g.x, g.y, g.z]
                        }
                        _ => t.force(),
                    };
                    put_load(s, load(FaLoadKind::Force { at: a, f, local }));
                }
                Kind::Moment => put_load(
                    s,
                    load(FaLoadKind::Moment {
                        at: a,
                        m: t.v.map(k),
                    }),
                ),
                Kind::Axial => put_load(
                    s,
                    load(FaLoadKind::AxialMoment {
                        at: a,
                        m: k(t.value),
                    }),
                ),
                Kind::Bending => put_load(
                    s,
                    load(FaLoadKind::BendingMoment {
                        at: a,
                        m: k(t.value),
                        angle: t.plane.to_radians(),
                    }),
                ),
                Kind::Continuous => {
                    let (from, to) = if t.custom_size {
                        (t.from, t.from + t.length)
                    } else {
                        (0.0, Real::MAX)
                    };
                    put_load(
                        s,
                        load(FaLoadKind::Continuous {
                            member: a.member,
                            from,
                            to,
                            q: t.v,
                        }),
                    );
                }
                Kind::Gravity => {
                    let mut g = [0.0; 3];
                    g[t.axis.min(2)] = if t.negative { -t.value } else { t.value };
                    put_load(s, load(FaLoadKind::Gravity { g }));
                }
                Kind::Node => s.nodes.push(a),
                Kind::Release => {
                    s.releases.retain(|r| r.member != a.member);
                    s.releases.push(FaRelease {
                        member: a.member,
                        start: t.a,
                        end: t.b,
                    });
                }
                Kind::Link => s.links.push(FaLink {
                    parent: a,
                    children: t.children.clone(),
                }),
                Kind::Section | Kind::Material => {
                    let mut o = s
                        .overrides
                        .iter()
                        .find(|o| o.member == a.member)
                        .cloned()
                        .unwrap_or(BeamOverride {
                            member: a.member,
                            ..Default::default()
                        });
                    if t.kind == Kind::Section {
                        let v =
                            |i: usize| (t.customize && t.numbers[i] > 0.0).then_some(t.numbers[i]);
                        (o.area, o.ix, o.iy, o.j) = (v(0), v(1), v(2), v(3));
                    } else {
                        o.material =
                            (t.customize && !t.material.is_empty()).then(|| t.material.clone());
                        (o.e, o.g, o.rho) = (None, None, None);
                    }
                    s.overrides.retain(|x| x.member != a.member);
                    if !o.is_empty() {
                        s.overrides.push(o);
                    }
                }
            }
        });
    }

    /// The browser of the environment: the simulations, and the active one's
    /// folders with its saved results.
    pub(super) fn fa_tree(&mut self, ui: &mut egui::Ui) {
        let sims: Vec<(String, bool)> = self
            .frame_asm()
            .map(|a| {
                a.simulations
                    .iter()
                    .map(|s| (s.name.clone(), matches!(s.kind, SimKind::Modal { .. })))
                    .collect()
            })
            .unwrap_or_default();
        let mut act: Option<TreeAct> = None;
        let root = ui.label(RichText::new("Frame Analysis").strong());
        root.context_menu(|ui| {
            if ui.button("Create Simulation...").clicked() {
                act = Some(TreeAct::Create);
                ui.close();
            }
            if ui.button("Frame Analysis Settings...").clicked() {
                act = Some(TreeAct::Settings);
                ui.close();
            }
        });
        for (i, (name, modal)) in sims.iter().enumerate() {
            let kind = if *modal { "Modal" } else { "Static" };
            let r = ui.selectable_label(
                i == self.fa.sim,
                RichText::new(format!("{name} ({kind})")).strong(),
            );
            if r.clicked() && i != self.fa.sim {
                act = Some(TreeAct::Activate(i));
            }
            r.context_menu(|ui| {
                for (label, a) in [
                    ("Activate", TreeAct::Activate(i)),
                    ("Edit Simulation...", TreeAct::EditSim(i)),
                    ("Simulate", TreeAct::Simulate(i)),
                    ("Copy Simulation", TreeAct::CopySim(i)),
                    ("Delete", TreeAct::DeleteSim(i)),
                ] {
                    if ui.button(label).clicked() {
                        act = Some(a);
                        ui.close();
                    }
                }
            });
        }
        if let Some(sim) = self.fa_sim().cloned() {
            ui.separator();
            self.fa_sim_tree(ui, &sim, &mut act);
        }
        if let Some(a) = act {
            self.fa_tree_act(a);
        }
    }

    /// The active simulation's folders.
    fn fa_sim_tree(&mut self, ui: &mut egui::Ui, sim: &Simulation, act: &mut Option<TreeAct>) {
        let warn = super::theme::tokens().warning;
        let stale = self.fa.stale.clone();
        let marks = self.fa.shown.is_some();
        let names: Vec<(u32, String)> = self
            .fa
            .model
            .as_ref()
            .map(|m| m.lines.iter().map(|l| (l.member, l.name.clone())).collect())
            .unwrap_or_default();
        let asm_names: Vec<(u32, String)> = self
            .frame_asm()
            .map(|a| {
                a.occurrences
                    .iter()
                    .map(|o| (o.id, o.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let name_of = |m: u32| -> String {
            names
                .iter()
                .chain(&asm_names)
                .find(|x| x.0 == m)
                .map_or_else(|| format!("Member {m}"), |x| x.1.clone())
        };
        // Status: what the conversion and the last run warned about.
        let mut status: Vec<String> = self.fa.status.iter().cloned().collect();
        if let Some(m) = &self.fa.model {
            status.extend(m.warnings.iter().cloned());
        }
        if let Some(r) = &self.fa.shown {
            for w in &r.warnings {
                if !status.contains(w) {
                    status.push(w.clone());
                }
            }
        }
        egui::CollapsingHeader::new(format!("Status ({})", status.len()))
            .id_salt("fa_status")
            .default_open(!status.is_empty())
            .show(ui, |ui| {
                if status.is_empty() {
                    ui.weak("No warnings");
                }
                for w in &status {
                    ui.add(egui::Label::new(RichText::new(w).color(warn)).wrap());
                }
            });
        {
            let h = egui::CollapsingHeader::new("Beams")
                .id_salt("fa_beams")
                .default_open(false)
                .show(ui, |ui| {
                    for (m, n) in &names {
                        ui.horizontal(|ui| {
                            stale_mark(ui, marks && stale.beams.contains(m));
                            let r = ui.selectable_label(self.fa.selected == Some(*m), n);
                            if r.clicked() {
                                self.fa.selected = Some(*m);
                            }
                            r.context_menu(|ui| {
                                for (label, a) in [
                                    ("Beam Properties...", TreeAct::Beam(*m, Kind::Section)),
                                    ("Beam Materials...", TreeAct::Beam(*m, Kind::Material)),
                                    ("Release...", TreeAct::Beam(*m, Kind::Release)),
                                    ("Exclude", TreeAct::Exclude(*m, true)),
                                ] {
                                    if ui.button(label).clicked() {
                                        *act = Some(a);
                                        ui.close();
                                    }
                                }
                            });
                        });
                    }
                    for m in &sim.excluded {
                        ui.horizontal(|ui| {
                            stale_mark(ui, false);
                            ui.label(RichText::new(format!("{} (excluded)", name_of(*m))).weak())
                                .context_menu(|ui| {
                                    if ui.button("Include").clicked() {
                                        *act = Some(TreeAct::Exclude(*m, false));
                                        ui.close();
                                    }
                                });
                        });
                    }
                });
            header_mark(ui, &h.header_response, marks && !stale.beams.is_empty());
        }
        let nodes = self.fa.model.as_ref().map_or(0, |m| m.model.nodes.len());
        {
            let h = egui::CollapsingHeader::new(format!("Nodes ({nodes})"))
                .id_salt("fa_nodes")
                .default_open(false)
                .show(ui, |ui| {
                    for k in 0..nodes {
                        ui.horizontal(|ui| {
                            stale_mark(ui, marks && stale.nodes.contains(&k));
                            ui.label(format!("Node:{}", k + 1));
                        });
                    }
                    for (k, a) in sim.nodes.iter().enumerate() {
                        ui.label(format!("Custom Node:{} ({})", k + 1, name_of(a.member)))
                            .context_menu(|ui| {
                                if ui.button("Delete").clicked() {
                                    *act = Some(TreeAct::DeleteNode(k));
                                    ui.close();
                                }
                            });
                    }
                });
            header_mark(ui, &h.header_response, marks && !stale.nodes.is_empty());
        }
        let materials: Vec<&BeamOverride> =
            sim.overrides.iter().filter(|o| o.has_material()).collect();
        if !materials.is_empty() {
            egui::CollapsingHeader::new("Materials")
                .id_salt("fa_materials")
                .show(ui, |ui| {
                    for o in &materials {
                        let text = format!(
                            "{}: {}",
                            name_of(o.member),
                            o.material
                                .clone()
                                .unwrap_or_else(|| "custom numbers".into())
                        );
                        ui.label(text).context_menu(|ui| {
                            if ui.button("Edit...").clicked() {
                                *act = Some(TreeAct::Beam(o.member, Kind::Material));
                                ui.close();
                            }
                            if ui.button("Delete").clicked() {
                                *act = Some(TreeAct::ClearOverride(o.member, Kind::Material));
                                ui.close();
                            }
                        });
                    }
                });
        }
        let sections: Vec<&BeamOverride> =
            sim.overrides.iter().filter(|o| o.has_section()).collect();
        if !sections.is_empty() {
            egui::CollapsingHeader::new("Sections")
                .id_salt("fa_sections")
                .show(ui, |ui| {
                    for o in &sections {
                        ui.label(format!("{}: customized", name_of(o.member)))
                            .context_menu(|ui| {
                                if ui.button("Edit...").clicked() {
                                    *act = Some(TreeAct::Beam(o.member, Kind::Section));
                                    ui.close();
                                }
                                if ui.button("Delete").clicked() {
                                    *act = Some(TreeAct::ClearOverride(o.member, Kind::Section));
                                    ui.close();
                                }
                            });
                    }
                });
        }
        if !sim.releases.is_empty() {
            egui::CollapsingHeader::new("Releases")
                .id_salt("fa_releases")
                .show(ui, |ui| {
                    for (k, r) in sim.releases.iter().enumerate() {
                        ui.label(format!("Release:{} ({})", k + 1, name_of(r.member)))
                            .context_menu(|ui| {
                                if ui.button("Edit...").clicked() {
                                    *act = Some(TreeAct::Beam(r.member, Kind::Release));
                                    ui.close();
                                }
                                if ui.button("Delete").clicked() {
                                    *act = Some(TreeAct::DeleteRelease(k));
                                    ui.close();
                                }
                            });
                    }
                });
        }
        if !sim.links.is_empty() {
            egui::CollapsingHeader::new("Rigid Links")
                .id_salt("fa_links")
                .show(ui, |ui| {
                    for k in 0..sim.links.len() {
                        ui.label(format!("Rigid Link:{}", k + 1))
                            .context_menu(|ui| {
                                if ui.button("Delete").clicked() {
                                    *act = Some(TreeAct::DeleteLink(k));
                                    ui.close();
                                }
                            });
                    }
                });
        }
        egui::CollapsingHeader::new("Constraints")
            .id_salt("fa_constraints")
            .default_open(true)
            .show(ui, |ui| {
                for (i, c) in sim.constraints.iter().enumerate() {
                    let text = format!("{}:{}", c.hold.label(), i + 1);
                    let text = if c.suppressed {
                        RichText::new(text).weak()
                    } else {
                        RichText::new(text)
                    };
                    ui.label(text).context_menu(|ui| {
                        for (label, a) in [
                            ("Edit...", TreeAct::EditHold(i)),
                            ("Reactions", TreeAct::Reactions(i)),
                            (
                                if c.suppressed {
                                    "Unsuppress"
                                } else {
                                    "Suppress"
                                },
                                TreeAct::SuppressHold(i),
                            ),
                            ("Delete", TreeAct::DeleteHold(i)),
                        ] {
                            if ui.button(label).clicked() {
                                *act = Some(a);
                                ui.close();
                            }
                        }
                    });
                }
            });
        egui::CollapsingHeader::new("Loads")
            .id_salt("fa_loads")
            .default_open(true)
            .show(ui, |ui| {
                for (i, l) in sim.loads.iter().enumerate() {
                    let text = format!("{}:{}", l.kind.label(), i + 1);
                    let text = if l.suppressed {
                        RichText::new(text).weak()
                    } else {
                        RichText::new(text)
                    };
                    ui.label(text).context_menu(|ui| {
                        for (label, a) in [
                            ("Edit...", TreeAct::EditLoad(i)),
                            (
                                if l.suppressed {
                                    "Unsuppress"
                                } else {
                                    "Suppress"
                                },
                                TreeAct::SuppressLoad(i),
                            ),
                            ("Delete", TreeAct::DeleteLoad(i)),
                        ] {
                            if ui.button(label).clicked() {
                                *act = Some(a);
                                ui.close();
                            }
                        }
                    });
                }
            });
        self.fa_results_tree(ui, sim, act);
        self.fa_reports_tree(ui, sim, act);
    }

    /// Reports: the simulation's saved reports (calculation records).
    fn fa_reports_tree(&mut self, ui: &mut egui::Ui, sim: &Simulation, act: &mut Option<TreeAct>) {
        let owner = report_owner(&sim.name);
        let doc = self.frame_doc();
        let rows: Vec<(u32, String, String, usize)> = self
            .calcs(doc)
            .map(|c| {
                c.records
                    .iter()
                    .filter(|r| {
                        r.kind == record::FRAME_ANALYSIS
                            && r.owners
                                .iter()
                                .any(|o| o.item.as_deref() == Some(owner.as_str()))
                    })
                    .map(|r| {
                        (
                            r.id,
                            r.name.clone(),
                            r.current().map(|v| v.date.clone()).unwrap_or_default(),
                            r.revisions.len(),
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let h = egui::CollapsingHeader::new(format!("Reports ({})", rows.len()))
            .id_salt("fa_reports")
            .default_open(true)
            .show(ui, |ui| {
                if rows.is_empty() {
                    ui.weak("Publish › Report keeps the results as a report");
                }
                for (id, name, date, revs) in &rows {
                    ui.horizontal(|ui| {
                        super::panels::tree_icon(ui, Icon::FaReport);
                        let r = ui.selectable_label(false, name).on_hover_text(format!(
                            "{date}, {revs} revision(s). Click: the report"
                        ));
                        if r.clicked() {
                            *act = Some(TreeAct::OpenReport(*id));
                        }
                    });
                }
            });
        h.header_response.context_menu(|ui| {
            if ui.button("Report").clicked() {
                *act = Some(TreeAct::NewReport);
                ui.close();
            }
        });
    }

    /// Report: the active simulation's saved results as a calculation
    /// record of the frame's document (a new revision of its report when
    /// there is one), in the same Undo step, and the report opens.
    fn fa_report(&mut self) {
        let Some(sim) = self.fa_sim().cloned() else {
            return;
        };
        let Some(results) = sim.results.as_deref() else {
            self.file_status = Some(Err("Report: Simulate first, then make the report".into()));
            return;
        };
        let quantities: Vec<Quantity> = sim.diagrams.iter().map(|d| d.quantity).collect();
        let mut rev = report(&sim.name, results, &quantities);
        if !self.fa.stale.is_current() {
            rev.message(
                "The results are out of date: the assembly or the simulation changed after they were solved",
                record::Status::Warning,
            );
        }
        let rec =
            record::CalcRecord::new(record::FRAME_ANALYSIS, &format!("{} Report", sim.name), rev)
                .owned_by(record::Owner::item(report_owner(&sim.name)));
        let doc = self.frame_doc();
        self.checkpoint("Report");
        let id = self.calc_save(doc, rec);
        self.history.break_coalescing();
        if let Some(id) = id {
            self.calc_open(doc, id);
            self.file_status = Some(Ok(format!(
                "Report: kept in the browser's Reports of {}",
                sim.name
            )));
        }
    }

    /// Results and Diagrams: what the saved results show.
    fn fa_results_tree(&mut self, ui: &mut egui::Ui, sim: &Simulation, act: &mut Option<TreeAct>) {
        let Some(saved) = self.fa.shown.as_deref() else {
            ui.weak("Results: Simulate to make them");
            return;
        };
        let stale = !self.fa.stale.is_current();
        let when = local_time(saved.ran_at);
        let freq: Vec<Real> = match &self.fa.run {
            Some(Outcome::Modal(m)) => m.modes.iter().map(|x| x.hz).collect(),
            _ => Vec::new(),
        };
        let modal = !freq.is_empty();
        let current = self.fa.sim;
        {
            let h = egui::CollapsingHeader::new("Results")
                .id_salt("fa_results")
                .default_open(true)
                .show(ui, |ui| {
                    ui.weak(format!("Solved {when}"));
                    if modal {
                        ui.label("Modal Frequency");
                        for (i, hz) in freq.iter().enumerate() {
                            if ui
                                .selectable_label(
                                    self.fa.mode == i,
                                    format!("F{} {hz:.2} Hz", i + 1),
                                )
                                .clicked()
                            {
                                self.fa.mode = i;
                            }
                        }
                        return;
                    }
                    let pick = |ui: &mut egui::Ui, s: Show, n: &str, cur: &mut Show| {
                        if ui.selectable_label(*cur == s, n).clicked() {
                            *cur = s;
                        }
                    };
                    let cur = &mut self.fa.show;
                    pick(ui, Show::Displacement, "Displacement", cur);
                    ui.collapsing("Loads", |ui| {
                        for (s, n) in Show::LOADS {
                            pick(ui, s, n, cur);
                        }
                    });
                    ui.collapsing("Moments", |ui| {
                        for (s, n) in Show::MOMENTS {
                            pick(ui, s, n, cur);
                        }
                    });
                    ui.collapsing("Normal Stresses", |ui| {
                        for (s, n) in Show::NORMAL {
                            pick(ui, s, n, cur);
                        }
                    });
                    ui.collapsing("Shear Stresses", |ui| {
                        for (s, n) in Show::SHEAR {
                            pick(ui, s, n, cur);
                        }
                    });
                    ui.collapsing("Torsional Stresses", |ui| {
                        pick(ui, Show::T, "T", cur);
                    });
                });
            h.header_response.context_menu(|ui| {
                if ui.button("Simulate").clicked() {
                    *act = Some(TreeAct::Simulate(current));
                    ui.close();
                }
            });
            header_mark(ui, &h.header_response, stale);
        }
        if modal {
            return;
        }
        let h = egui::CollapsingHeader::new(format!("Diagrams ({})", sim.diagrams.len()))
            .id_salt("fa_diagrams")
            .default_open(true)
            .show(ui, |ui| {
                for (k, d) in sim.diagrams.iter().enumerate() {
                    let on = if d.members.is_empty() {
                        "all beams".to_owned()
                    } else {
                        format!("{} beams", d.members.len())
                    };
                    ui.label(format!("{}:{} ({on})", d.quantity.label(), k + 1))
                        .context_menu(|ui| {
                            if ui.button("Diagram Scales...").clicked() {
                                *act = Some(TreeAct::Scales);
                                ui.close();
                            }
                            if ui.button("Delete").clicked() {
                                *act = Some(TreeAct::DeleteDiagram(k));
                                ui.close();
                            }
                        });
                }
            });
        h.header_response.context_menu(|ui| {
            if ui.button("Diagram...").clicked() {
                *act = Some(TreeAct::NewDiagram);
                ui.close();
            }
            if ui.button("Diagram Scales...").clicked() {
                *act = Some(TreeAct::Scales);
                ui.close();
            }
        });
    }

    /// What a browser menu asked for.
    fn fa_tree_act(&mut self, a: TreeAct) {
        match a {
            TreeAct::Create => self.fa_command(FaCmd::Create),
            TreeAct::Settings => self.fa_command(FaCmd::Settings),
            TreeAct::NewDiagram => self.fa_command(FaCmd::Diagram),
            TreeAct::Activate(i) => {
                self.fa.sim = i;
                self.fa.tool = None;
                self.fa_refresh();
            }
            TreeAct::EditSim(i) => self.fa_open_sim_dialog(Some(i)),
            TreeAct::Simulate(i) => {
                if i != self.fa.sim {
                    self.fa.sim = i;
                    self.fa_refresh();
                }
                self.fa_simulate();
            }
            TreeAct::CopySim(i) => {
                let mut to = i;
                self.fa_doc_edit("Copy Simulation", |a| {
                    let Some(mut s) = a.simulations.get(i).cloned() else {
                        return;
                    };
                    let names: Vec<String> = a.simulations.iter().map(|s| s.name.clone()).collect();
                    s.name = free_name(&names);
                    a.simulations.insert(i + 1, s);
                    to = i + 1;
                });
                self.fa.sim = to;
                self.fa_refresh();
            }
            TreeAct::DeleteSim(i) => {
                self.fa_doc_edit("Delete Simulation", |a| {
                    if i < a.simulations.len() {
                        a.simulations.remove(i);
                    }
                });
                if self.fa.sim >= i && self.fa.sim > 0 {
                    self.fa.sim -= 1;
                }
                self.fa.tool = None;
                self.fa_refresh();
            }
            TreeAct::Beam(m, kind) => {
                self.fa.selected = Some(m);
                let mut t = Tool::new(kind);
                t.at = Some(At::new(m, 0.0));
                self.fa_fill_beam(&mut t);
                self.fa.tool = Some(t);
            }
            TreeAct::Exclude(m, on) => {
                let label = if on { "Exclude Beam" } else { "Include Beam" };
                self.fa_edit(label, |s| {
                    s.excluded.retain(|x| *x != m);
                    if on {
                        s.excluded.push(m);
                    }
                });
            }
            TreeAct::ClearOverride(m, kind) => self.fa_edit("Delete Override", |s| {
                for o in s.overrides.iter_mut().filter(|o| o.member == m) {
                    if kind == Kind::Section {
                        (o.area, o.ix, o.iy, o.j) = (None, None, None, None);
                    } else {
                        (o.material, o.e, o.g, o.rho) = (None, None, None, None);
                    }
                }
                s.overrides.retain(|o| !o.is_empty());
            }),
            TreeAct::DeleteNode(k) => self.fa_edit("Delete Node", |s| {
                if k < s.nodes.len() {
                    s.nodes.remove(k);
                }
            }),
            TreeAct::DeleteRelease(k) => self.fa_edit("Delete Release", |s| {
                if k < s.releases.len() {
                    s.releases.remove(k);
                }
            }),
            TreeAct::DeleteLink(k) => self.fa_edit("Delete Rigid Link", |s| {
                if k < s.links.len() {
                    s.links.remove(k);
                }
            }),
            TreeAct::EditHold(i) => {
                if let Some(c) = self.fa_sim().and_then(|s| s.constraints.get(i)).copied() {
                    self.fa.tool = Some(Tool::of_constraint(i, &c));
                }
            }
            TreeAct::EditLoad(i) => {
                if let Some(l) = self.fa_sim().and_then(|s| s.loads.get(i)).copied() {
                    self.fa.tool = Some(Tool::of_load(i, &l));
                }
            }
            TreeAct::Reactions(i) => self.fa.reaction = Some(i),
            TreeAct::SuppressHold(i) => self.fa_edit("Suppress Constraint", |s| {
                if let Some(c) = s.constraints.get_mut(i) {
                    c.suppressed ^= true;
                }
            }),
            TreeAct::DeleteHold(i) => self.fa_edit("Delete Constraint", |s| {
                if i < s.constraints.len() {
                    s.constraints.remove(i);
                }
            }),
            TreeAct::SuppressLoad(i) => self.fa_edit("Suppress Load", |s| {
                if let Some(l) = s.loads.get_mut(i) {
                    l.suppressed ^= true;
                }
            }),
            TreeAct::DeleteLoad(i) => self.fa_edit("Delete Load", |s| {
                if i < s.loads.len() {
                    s.loads.remove(i);
                }
            }),
            TreeAct::DeleteDiagram(k) => self.fa_edit("Delete Diagram", |s| {
                if k < s.diagrams.len() {
                    s.diagrams.remove(k);
                }
            }),
            TreeAct::NewReport => self.fa_report(),
            TreeAct::OpenReport(id) => {
                let doc = self.frame_doc();
                self.calc_open(doc, id);
            }
            TreeAct::Scales => {
                self.fa.scales = self
                    .fa_sim()
                    .map(|s| s.diagrams.iter().map(|d| d.scale).collect());
            }
        }
    }

    /// The environment's dialogs.
    fn fa_windows(&mut self, ctx: &egui::Context) {
        self.fa_sim_window(ctx);
        self.fa_settings_window(ctx);
        self.fa_diagram_window(ctx);
        self.fa_scales_window(ctx);
        self.fa_bar_window(ctx);
        self.fa_animate_window(ctx);
        if self.fa.detail {
            self.fa_detail_window(ctx);
        }
    }

    /// Create Simulation / Edit Simulation.
    fn fa_sim_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.fa.sim_dialog.take() else {
            return;
        };
        let positions: Vec<(u32, String)> = self
            .frame_asm()
            .map(|a| {
                a.reps
                    .positions
                    .iter()
                    .map(|p| (p.id, p.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let (mut ok, mut cancel) = (false, false);
        let title = if d.edit.is_some() {
            "Edit Simulation Properties"
        } else {
            "Create New Simulation"
        };
        egui::Window::new(title)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(180.0, 120.0))
            .show(ctx, |ui| {
                egui::Grid::new("fa_sim_grid")
                    .num_columns(2)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("Name");
                        ui.text_edit_singleline(&mut d.name);
                        ui.end_row();
                        ui.label("Simulation Type");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut d.modal, false, "Static Analysis");
                            ui.radio_value(&mut d.modal, true, "Modal Analysis");
                        });
                        ui.end_row();
                        if d.modal {
                            ui.label("Number of Frequencies");
                            ui.add(ExprValue::new(&mut d.count).range(1..=64));
                            ui.end_row();
                        }
                        ui.label("Positional");
                        let current = d
                            .position
                            .and_then(|p| positions.iter().find(|x| x.0 == p))
                            .map_or("[Primary]".to_owned(), |x| x.1.clone());
                        egui::ComboBox::from_id_salt("fa_position")
                            .selected_text(current)
                            .show_ui(ui, |ui| {
                                ui.selectable_value(&mut d.position, None, "[Primary]");
                                for (id, n) in &positions {
                                    ui.selectable_value(&mut d.position, Some(*id), n);
                                }
                            })
                            .response
                            .on_hover_text(
                                "The positional representation the frame is analysed in",
                            );
                        ui.end_row();
                        ui.label("Beam Points");
                        ui.add(ExprValue::new(&mut d.points).range(2..=201));
                        ui.end_row();
                        ui.label("Create Rigid Links");
                        ui.checkbox(&mut d.links, "");
                        ui.end_row();
                        ui.label("Tolerance (%)");
                        ui.add_enabled(
                            d.links,
                            ExprValue::new(&mut d.tolerance)
                                .range(-100.0..=500.0)
                                .suffix(" %"),
                        )
                        .on_hover_text(
                            "Beams nearer than this share of their section sizes are joined by rigid links",
                        );
                        ui.end_row();
                    });
                if d.edit.is_some() {
                    ui.weak("A change of type, position or model numbers puts the saved results out of date");
                }
                ui.horizontal(|ui| {
                    ok = ui.add(super::theme::ok_button("OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel {
            return;
        }
        if !ok {
            self.fa.sim_dialog = Some(d);
            return;
        }
        let kind = if d.modal {
            SimKind::Modal {
                count: d.count.max(1) as u32,
            }
        } else {
            SimKind::Static
        };
        let edit = d.edit;
        let apply = move |s: &mut Simulation| {
            if !d.name.trim().is_empty() {
                s.name = d.name.trim().to_owned();
            }
            s.kind = kind;
            s.position = d.position;
            s.beam_points = d.points.max(2) as u32;
            s.tolerance = d.tolerance / 100.0;
            s.auto_links = d.links;
        };
        match edit {
            Some(i) => {
                self.fa.sim = i;
                self.fa_edit("Edit Simulation", apply);
            }
            None => {
                let mut at = 0;
                self.fa_doc_edit("Create Simulation", |a| {
                    let mut s = Simulation::with_settings("", kind, &a.fa_settings);
                    apply(&mut s);
                    a.simulations.push(s);
                    at = a.simulations.len() - 1;
                });
                self.fa.sim = at;
                self.fa_refresh();
            }
        }
    }

    /// Frame Analysis Settings: the defaults of new simulations.
    fn fa_settings_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.fa.settings.take() else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Frame Analysis Settings")
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(180.0, 120.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    for (i, n) in ["Solver", "Beam Model", "Diagrams"].iter().enumerate() {
                        ui.selectable_value(&mut d.tab, i, *n);
                    }
                });
                ui.separator();
                match d.tab {
                    0 => {
                        ui.horizontal(|ui| {
                            ui.label("Beam Points");
                            ui.add(ExprValue::new(&mut d.points).range(2..=201))
                                .on_hover_text("Result stations along each beam");
                        });
                        let mut dsc = false;
                        ui.add_enabled(
                            false,
                            egui::Checkbox::new(&mut dsc, "DSC Algorithm (Beam Releases)"),
                        )
                        .on_disabled_hover_text(
                            "Spec 7.1a §3.1: releases are condensed out of each beam exactly; no choice is needed",
                        );
                        ui.horizontal(|ui| {
                            ui.label("Solving Method");
                            ui.add_enabled(false, egui::Button::new("Automatic (skyline)"))
                                .on_disabled_hover_text(
                                    "Spec 7.1a §6: one direct solver (skyline L·D·Lᵀ)",
                                );
                        });
                    }
                    1 => {
                        ui.checkbox(&mut d.s.auto_links, "Create Rigid Links")
                            .on_hover_text(
                                "Beams near each other are joined by rigid links at conversion",
                            );
                        ui.horizontal(|ui| {
                            ui.label("Tolerance (%)");
                            ui.add_enabled(
                                d.s.auto_links,
                                ExprValue::new(&mut d.tolerance)
                                    .range(-100.0..=500.0)
                                    .suffix(" %"),
                            );
                        });
                    }
                    _ => {
                        ui.label("Positive and Negative Values");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut d.s.differentiated, false, "Undifferentiated");
                            ui.radio_value(&mut d.s.differentiated, true, "Differentiated");
                        });
                        ui.label("Filling");
                        ui.horizontal(|ui| {
                            ui.radio_value(&mut d.s.filled, false, "Fence");
                            ui.radio_value(&mut d.s.filled, true, "Filled");
                        });
                    }
                }
                ui.weak("New simulations start with these values; Edit Simulation changes one simulation's");
                ui.horizontal(|ui| {
                    ok = ui.add(super::theme::ok_button("OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel {
            return;
        }
        if !ok {
            self.fa.settings = Some(d);
            return;
        }
        let mut s = d.s;
        s.tolerance = d.tolerance / 100.0;
        s.beam_points = d.points.max(2) as u32;
        self.fa_doc_edit("Frame Analysis Settings", |a| a.fa_settings = s);
    }

    /// Result › Diagram.
    fn fa_diagram_window(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.fa.diagram.take() else {
            return;
        };
        let (mut ok, mut cancel) = (false, false);
        let selected = self.fa.selected;
        let static_run = matches!(self.fa.run, Some(Outcome::Static(_)));
        egui::Window::new("Diagram")
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(160.0, 100.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Result");
                    egui::ComboBox::from_id_salt("fa_diagram_q")
                        .selected_text(d.quantity.label())
                        .show_ui(ui, |ui| {
                            for q in Quantity::all() {
                                ui.selectable_value(&mut d.quantity, q, q.label());
                            }
                        });
                });
                ui.horizontal(|ui| {
                    ui.radio_value(&mut d.selected, false, "All beams");
                    ui.add_enabled_ui(selected.is_some(), |ui| {
                        ui.radio_value(&mut d.selected, true, "Selected beam");
                    });
                });
                ui.horizontal(|ui| {
                    ui.label("Scale");
                    ui.add(ExprValue::new(&mut d.scale).range(0.0..=1000.0));
                });
                if !static_run {
                    ui.colored_label(
                        super::theme::tokens().warning,
                        "Diagrams show the results of a static simulation",
                    );
                }
                ui.horizontal(|ui| {
                    ok = ui.add(super::theme::ok_button("OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel {
            return;
        }
        if !ok {
            self.fa.diagram = Some(d);
            return;
        }
        let members = match (d.selected, selected) {
            (true, Some(m)) => vec![m],
            _ => Vec::new(),
        };
        self.fa_edit("Diagram", |s| {
            s.diagrams.push(UserDiagram {
                quantity: d.quantity,
                members,
                scale: d.scale,
            });
        });
    }

    /// Diagram Scales: one scale per diagram.
    fn fa_scales_window(&mut self, ctx: &egui::Context) {
        let Some(mut v) = self.fa.scales.take() else {
            return;
        };
        let labels: Vec<String> = self
            .fa_sim()
            .map(|s| {
                s.diagrams
                    .iter()
                    .enumerate()
                    .map(|(k, d)| format!("{}:{}", d.quantity.label(), k + 1))
                    .collect()
            })
            .unwrap_or_default();
        let (mut ok, mut cancel) = (false, false);
        egui::Window::new("Diagram Scales")
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(140.0, 100.0))
            .show(ctx, |ui| {
                if labels.is_empty() {
                    ui.weak("No diagrams yet: Result › Diagram adds one");
                }
                egui::Grid::new("fa_scales").num_columns(2).show(ui, |ui| {
                    for (l, s) in labels.iter().zip(v.iter_mut()) {
                        ui.label(l);
                        ui.add(ExprValue::new(s).range(0.0..=1000.0).cursor(l));
                        ui.end_row();
                    }
                });
                ui.weak(
                    "1 draws a diagram's largest value a tenth of the frame's size from its beam",
                );
                ui.horizontal(|ui| {
                    ok = ui.add(super::theme::ok_button("OK")).clicked();
                    cancel = ui.button("Cancel").clicked();
                });
            });
        if cancel {
            return;
        }
        if !ok {
            self.fa.scales = Some(v);
            return;
        }
        self.fa_edit("Diagram Scales", |s| {
            for (d, x) in s.diagrams.iter_mut().zip(&v) {
                d.scale = *x;
            }
        });
    }

    /// Color Bar: the range, bands and place of the legend.
    fn fa_bar_window(&mut self, ctx: &egui::Context) {
        if !self.fa.bar_open {
            return;
        }
        let range = match &self.fa.run {
            Some(Outcome::Static(r)) => Some(self.show_range(r)),
            _ => None,
        };
        let mut open = true;
        let mut b = self.fa.bar;
        egui::Window::new("Color Bar Settings")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(140.0, 100.0))
            .show(ctx, |ui| {
                ui.checkbox(&mut b.automatic, "Automatic");
                ui.add_enabled_ui(!b.automatic, |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Maximum");
                        ui.add(ExprValue::new(&mut b.max).cursor("Maximum"));
                    });
                    ui.horizontal(|ui| {
                        ui.label("Minimum");
                        ui.add(ExprValue::new(&mut b.min).cursor("Minimum"));
                    });
                });
                if b.automatic
                    && let Some((lo, hi)) = range
                {
                    (b.min, b.max) = (lo, hi);
                }
                ui.horizontal(|ui| {
                    ui.label("Color steps");
                    ui.add(ExprValue::new(&mut b.steps).range(0..=12))
                        .on_hover_text("0 = smooth");
                });
                ui.horizontal(|ui| {
                    ui.label("Position");
                    ui.radio_value(&mut b.right, false, "Left");
                    ui.radio_value(&mut b.right, true, "Right");
                });
            });
        self.fa.bar = b;
        self.fa.bar_open = open;
    }

    /// Animate: the deformed shape (or the mode) back and forth.
    fn fa_animate_window(&mut self, ctx: &egui::Context) {
        if !self.fa.animate_open {
            return;
        }
        let mut open = true;
        let (mut play, mut speed) = (self.fa.animate, self.fa.speed);
        egui::Window::new("Animate Results")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .default_pos(ctx.content_rect().center() - egui::vec2(120.0, 60.0))
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if ui.button(if play { "Pause" } else { "Play" }).clicked() {
                        play = !play;
                    }
                    ui.label("Speed");
                    ui.add(ExprValue::new(&mut speed).range(0.05..=5.0).suffix(" /s"));
                });
            });
        self.fa.animate = play && open;
        self.fa.speed = speed;
        self.fa.animate_open = open;
    }

    /// Beam Detail: the diagrams of the selected member.
    fn fa_detail_window(&mut self, ctx: &egui::Context) {
        let mut open = self.fa.detail;
        let member = self.fa.selected;
        let win = egui::Window::new("Beam Detail")
            .open(&mut open)
            .default_size([520.0, 560.0]);
        let run = self.fa.run.clone();
        self.layout
            .place("fa_detail", ctx.content_rect(), true, win)
            .show(ctx, |ui| {
                let Some(Outcome::Static(r)) = &run else {
                    ui.label("Run a static simulation first");
                    return;
                };
                let Some(mem) = member
                    .and_then(|id| r.members.iter().find(|m| m.member == id))
                    .or(r.members.first())
                else {
                    ui.label("Click a beam in the view");
                    return;
                };
                let l = &r.model.lines[mem.line];
                ui.label(format!("{}   L = {:.1} mm", l.name, l.length()));
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for (name, unit, f) in DIAGRAMS {
                        diagram(ui, name, unit, l.length(), &mem.stations, &l.section, *f);
                    }
                });
            });
        self.fa.detail = open;
    }
}

/// What a browser menu asks for (done after the browser is drawn).
#[derive(Clone, Copy, Debug)]
enum TreeAct {
    Create,
    Settings,
    NewDiagram,
    Activate(usize),
    EditSim(usize),
    Simulate(usize),
    CopySim(usize),
    DeleteSim(usize),
    Beam(u32, Kind),
    Exclude(u32, bool),
    ClearOverride(u32, Kind),
    DeleteNode(usize),
    DeleteRelease(usize),
    DeleteLink(usize),
    EditHold(usize),
    EditLoad(usize),
    Reactions(usize),
    SuppressHold(usize),
    DeleteHold(usize),
    SuppressLoad(usize),
    DeleteLoad(usize),
    DeleteDiagram(usize),
    Scales,
    NewReport,
    OpenReport(u32),
}

/// The owner item of a simulation's reports.
pub(super) fn report_owner(name: &str) -> String {
    format!("simulation:{name}")
}

/// The model's size: its longest beam.
fn model_size(m: &Converted) -> Real {
    m.lines
        .iter()
        .map(BeamLine::length)
        .fold(0.0, Real::max)
        .max(10.0)
}

/// Snap radius onto a node, pixels.
const NODE_SNAP_PX: f32 = 12.0;

/// The grip's radius, pixels.
const GRIP_PX: f32 = 9.0;

/// A section of unit numbers, for values that do not read it.
const BLANK: BeamSection = BeamSection {
    area: 1.0,
    iu: 1.0,
    iv: 1.0,
    j: 1.0,
    wu: 1.0,
    wv: 1.0,
    wt: 1.0,
    au: 1.0,
    av: 1.0,
};

type Reader = fn(&Station, &BeamSection) -> Real;

const DIAGRAMS: &[(&str, &str, Reader)] = &[
    ("Displacement", "mm", |s, c| Show::Displacement.of(s, c)),
    ("Fz (axial)", "N", |s, c| Show::Fz.of(s, c)),
    ("Fx", "N", |s, c| Show::Fx.of(s, c)),
    ("Fy", "N", |s, c| Show::Fy.of(s, c)),
    ("Mx", "N m", |s, c| Show::Mx.of(s, c)),
    ("My", "N m", |s, c| Show::My.of(s, c)),
    ("Mz (torsion)", "N m", |s, c| Show::Mz.of(s, c)),
    ("Smax", "MPa", |s, c| Show::Smax.of(s, c)),
    ("Smin", "MPa", |s, c| Show::Smin.of(s, c)),
];

/// One diagram: value along the beam with its extremes.
fn diagram(
    ui: &mut egui::Ui,
    name: &str,
    unit: &str,
    length: Real,
    st: &[Station],
    c: &BeamSection,
    f: Reader,
) {
    let values: Vec<(Real, Real)> = st.iter().map(|s| (s.s, f(s, c))).collect();
    let lo = values.iter().map(|v| v.1).fold(0.0, Real::min);
    let hi = values.iter().map(|v| v.1).fold(0.0, Real::max);
    ui.label(format!("{name}   {lo:.3} … {hi:.3} {unit}"));
    let (r, _) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 70.0), egui::Sense::hover());
    let p = ui.painter_at(r);
    let tokens = super::theme::tokens();
    p.rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, tokens.line),
        egui::StrokeKind::Inside,
    );
    let span = (hi - lo).max(1e-9);
    let to = |(s, v): (Real, Real)| {
        Pos2::new(
            r.left() + (s / length.max(1e-9)) as f32 * r.width(),
            r.bottom() - ((v - lo) / span) as f32 * r.height(),
        )
    };
    let zero = to((0.0, 0.0)).y;
    p.line_segment(
        [Pos2::new(r.left(), zero), Pos2::new(r.right(), zero)],
        Stroke::new(1.0, tokens.line),
    );
    let pts: Vec<Pos2> = values.iter().copied().map(to).collect();
    p.add(egui::Shape::line(pts, Stroke::new(2.0, tokens.accent)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Gravity load's acceleration field is a quantity (rule 13): its
    /// unit parses, values typed in m/s² come back in mm/s².
    #[test]
    fn gravity_field_has_a_unit() {
        let def = crate::part::units::parse_spec(GRAVITY_UNIT).expect("mm/s² is a unit");
        let (_, v, _) = crate::part::params::eval_field_in(&[], "9.81 m/s^2", def, None)
            .expect("m/s^2 converts");
        assert!(
            (def.to_display(v) - 9810.0).abs() < 1e-6,
            "{}",
            def.to_display(v)
        );
        assert!(crate::part::params::eval_field_in(&[], "2 N", def, None).is_err());
    }

    /// Editing a load fills the panel with its values, and the panel gives
    /// the same place back.
    #[test]
    fn a_load_reopens_with_its_values() {
        let l = FaLoad {
            kind: FaLoadKind::Force {
                at: At {
                    member: 4,
                    s: 250.0,
                    rel: Some(0.25),
                },
                f: [1.0, 2.0, 3.0],
                local: Some([0.0, 0.0, 9.0]),
            },
            suppressed: false,
        };
        let t = Tool::of_load(2, &l);
        assert_eq!(t.edit, Some(2));
        assert!(t.components && t.beam_axes && t.relative);
        assert_eq!(t.v, [0.0, 0.0, 9.0]);
        assert_eq!(t.place(Some(1000.0)).map(|a| a.rel), Some(Some(0.25)));
        let g = FaLoad {
            kind: FaLoadKind::Gravity {
                g: [0.0, 0.0, -9806.65],
            },
            suppressed: false,
        };
        let t = Tool::of_load(0, &g);
        assert_eq!((t.axis, t.negative), (2, true));
        let c = FaConstraint {
            at: At::new(1, 0.0),
            hold: Hold::Floating {
                axis: 1,
                beam: true,
            },
            suppressed: false,
        };
        let t = Tool::of_constraint(0, &c);
        assert_eq!((t.axis, t.beam_axes), (1, true));
    }

    #[test]
    fn simulation_names_are_free() {
        let names = vec!["Simulation:1".to_owned(), "Simulation:2".to_owned()];
        assert_eq!(free_name(&names), "Simulation:3");
    }
}
