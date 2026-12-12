//! Clevis Pin, Secure Pin and Radial Pin (spec 6.2-design-calculators
//! §3.10): the generators' pages, the joint read from the panel
//! ([`crate::design::pin`]), its checks as the window's results and OK: the
//! pin built on a worker and placed in the picked hole (its axis Mate and
//! the start plane), else at the assembly's origin. A picked hole proposes
//! the pin's diameter, a picked termination its length. Checks only warn.

use super::part_planned::{Page, PartDialog, Planned};
use crate::assembly::relation::{Geom, GeomRef};
use crate::command::flow::PickKind;
use crate::design::explain_cams as ec;
use crate::design::pin::{PinJoint, PinKind, clevis_proportions};
use crate::design::record::{ResultRow, Status};
use crate::document::DocumentData;
use crate::kernel::{Point3, Transform3, Vector3};

use super::part_planned::Row::{Check, Combo, Head, Num, Sel};

const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
const HOLE: &[PickKind] = &[PickKind::Face, PickKind::Edge];
const EDGE: &[PickKind] = &[PickKind::StraightEdge, PickKind::Edge];
const POINT: &[PickKind] = &[PickKind::Point];

/// Inventor's placements (spec 6.2-design-calculators §3.10).
pub(super) const PLACEMENTS: &[&str] = &["Linear", "Concentric", "On Point", "By Hole"];
/// The placement chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Placement {
    Linear,
    Concentric,
    OnPoint,
    ByHole,
}

/// The hole classes the Help names for pin holes (clevis pins H11, H10,
/// H8, D11, D9; cylindrical pins H7; grooved pins H11, H12).
pub(super) const FITS: &[&str] = &["H7", "H8", "H10", "H11", "D9", "D11", "H12"];

const ALLOWED: &[super::part_planned::Row] = &[
    Head("Material"),
    Num("Allowable Shear Stress (MPa)", 80.0, " MPa"),
    Num("Allowable Pressure (MPa)", 40.0, " MPa"),
    Num("Allowable Bending Stress (MPa)", 150.0, " MPa"),
];

/// The Design page: Placement and its selectors, the hole, then `$pin`.
macro_rules! design {
    ($fit:expr; $($pin:expr),* $(,)?) => {
        &[
            Combo("Placement", PLACEMENTS, 3),
            Sel(
                "hole",
                "Existing Hole",
                "select the hole's cylindrical face or rim (the pin's axis and diameter)",
                HOLE,
            ),
            Sel(
                "point",
                "Point",
                "select the point the pin's axis runs through",
                POINT,
            ),
            Sel(
                "start",
                "Start Plane",
                "select the face the pin enters by",
                PLANE,
            ),
            Sel(
                "ref1",
                "Reference 1",
                "select the first straight edge the pin is placed from",
                EDGE,
            ),
            Sel(
                "ref2",
                "Reference 2",
                "select the second straight edge the pin is placed from",
                EDGE,
            ),
            Num("Distance 1", 10.0, " mm"),
            Num("Distance 2", 10.0, " mm"),
            Sel(
                "circle",
                "Circular Reference",
                "select a circular edge or a cylindrical face the pin is concentric with",
                HOLE,
            ),
            Sel(
                "end",
                "Termination",
                "select the face the pin ends at (optional: its length)",
                PLANE,
            ),
            Head("Hole"),
            Check("Cut Holes in the Parts", true),
            Combo("Hole Fit", FITS, $fit),
            $($pin),*
        ]
    };
}

const CLEVIS_DESIGN: &[super::part_planned::Row] = design!(3;
    Head("Pin"),
    Num("Pin Diameter", 12.0, " mm"),
    Num("Pin Length", 40.0, " mm"),
    Head("Joint"),
    Num("Rod Width", 12.0, " mm"),
    Num("Fork Width", 8.0, " mm"),
);

const SECURE_DESIGN: &[super::part_planned::Row] = design!(0;
    Head("Pin"),
    Num("Pin Diameter", 8.0, " mm"),
    Head("Joint"),
    Num("Shaft Diameter", 30.0, " mm"),
    Num("Hub Diameter", 50.0, " mm"),
);

const RADIAL_DESIGN: &[super::part_planned::Row] = design!(0;
    Head("Pin"),
    Num("Pin Diameter", 8.0, " mm"),
    Head("Joint"),
    Num("Shaft Diameter", 30.0, " mm"),
    Num("Hub Diameter", 50.0, " mm"),
    Num("Depth in Shaft", 10.0, " mm"),
);

const CLEVIS_CALC: &[super::part_planned::Row] = &{
    let a = ALLOWED;
    [Num("Force (N)", 5000.0, " N"), a[0], a[1], a[2], a[3]]
};

const SECURE_CALC: &[super::part_planned::Row] = &{
    let a = ALLOWED;
    [Num("Torque (N·m)", 40.0, " N·m"), a[0], a[1], a[2]]
};

const RADIAL_CALC: &[super::part_planned::Row] = &{
    let a = ALLOWED;
    [
        Num("Torque (N·m)", 20.0, " N·m"),
        Num("Axial Force (N)", 0.0, " N"),
        a[0],
        a[1],
        a[2],
    ]
};

/// Clevis Pin's pages.
pub(super) const CLEVIS_PAGES: &[Page] = &[
    Page("Design", CLEVIS_DESIGN),
    Page("Calculation", CLEVIS_CALC),
];
/// Secure Pin's pages.
pub(super) const SECURE_PAGES: &[Page] = &[
    Page("Design", SECURE_DESIGN),
    Page("Calculation", SECURE_CALC),
];
/// Radial Pin's pages.
pub(super) const RADIAL_PAGES: &[Page] = &[
    Page("Design", RADIAL_DESIGN),
    Page("Calculation", RADIAL_CALC),
];

/// The panel's values (tab 0 Design, 1 Calculation).
pub(super) trait Values {
    /// A number row.
    fn num(&self, tab: usize, label: &str) -> Option<f64>;
    /// A drop-down's index.
    fn index(&self, tab: usize, label: &str) -> usize;
}

impl Values for PartDialog {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        PartDialog::num(self, tab, label)
    }
    fn index(&self, tab: usize, label: &str) -> usize {
        PartDialog::index(self, tab, label)
    }
}

/// The placement chosen.
pub(super) fn placement(v: &dyn Values) -> Placement {
    match v.index(0, "Placement") {
        0 => Placement::Linear,
        1 => Placement::Concentric,
        2 => Placement::OnPoint,
        _ => Placement::ByHole,
    }
}

/// The hole fit chosen (`H11`).
pub(super) fn fit(v: &dyn Values) -> &'static str {
    FITS.get(v.index(0, "Hole Fit")).copied().unwrap_or("H7")
}

/// The selectors the placement chosen has no use for (not shown, no picks).
pub(super) fn sel_hidden(d: &PartDialog, key: &str) -> bool {
    if which_of(d).is_none() {
        return false;
    }
    let p = placement(d);
    match key {
        "hole" => p != Placement::ByHole,
        "point" => p != Placement::OnPoint,
        "ref1" | "ref2" => p != Placement::Linear,
        "circle" => p != Placement::Concentric,
        _ => false,
    }
}

/// Distance 1 / 2 belong to Linear.
pub(super) fn row_hidden(d: &PartDialog, ti: usize, label: &str) -> bool {
    which_of(d).is_some()
        && ti == 0
        && matches!(label, "Distance 1" | "Distance 2")
        && placement(d) != Placement::Linear
}

/// Which pin panel `d` is.
pub(super) fn which_of(d: &PartDialog) -> Option<PinKind> {
    use super::asm_planned::AsmPlanned as A;
    match d.kind {
        Planned::Asm(A::ClevisPin) => Some(PinKind::Clevis),
        Planned::Asm(A::SecurePin) => Some(PinKind::Secure),
        Planned::Asm(A::RadialPin) => Some(PinKind::Radial),
        _ => None,
    }
}

/// The generator id of `kind`.
pub(super) fn generator(kind: PinKind) -> &'static str {
    match kind {
        PinKind::Clevis => ec::CLEVIS,
        PinKind::Secure => ec::SECURE,
        PinKind::Radial => ec::RADIAL,
    }
}

/// The joint the panel describes.
pub(super) fn joint_of(kind: PinKind, v: &dyn Values) -> PinJoint {
    let n = |t: usize, l: &str, d: f64| v.num(t, l).unwrap_or(d);
    let d = n(0, "Pin Diameter", 8.0);
    let shaft = n(0, "Shaft Diameter", 30.0);
    let hub = n(0, "Hub Diameter", 50.0);
    let depth = n(0, "Depth in Shaft", 10.0);
    let length = match kind {
        PinKind::Clevis => n(0, "Pin Length", 40.0),
        PinKind::Secure => hub,
        PinKind::Radial => (hub - shaft) / 2.0 + depth,
    };
    PinJoint {
        kind,
        d,
        length,
        force: n(1, "Force (N)", 0.0),
        rod: n(0, "Rod Width", 12.0),
        fork: n(0, "Fork Width", 8.0),
        shaft,
        hub,
        depth,
        torque: n(1, "Torque (N·m)", 0.0) * 1000.0,
        axial: n(1, "Axial Force (N)", 0.0),
    }
}

/// The allowables (shear, pressure, bending).
pub(super) fn allowed(v: &dyn Values) -> [f64; 3] {
    [
        v.num(1, "Allowable Shear Stress (MPa)").unwrap_or(80.0),
        v.num(1, "Allowable Pressure (MPa)").unwrap_or(40.0),
        v.num(1, "Allowable Bending Stress (MPa)").unwrap_or(150.0),
    ]
}

/// The results, warnings and the error that stopped them.
pub(super) fn results(
    kind: PinKind,
    v: &dyn Values,
) -> (Vec<ResultRow>, Vec<String>, Option<String>) {
    let j = joint_of(kind, v);
    if let Err(e) = j.validate() {
        return (Vec::new(), Vec::new(), Some(e));
    }
    let lim = allowed(v);
    let mut rows = Vec::new();
    let mut warn = Vec::new();
    rows.push(ResultRow::new("Pin Length", format!("{:.2} mm", j.length)));
    if let Some(n) = crate::design::fit_note::note(j.d, fit(v)) {
        rows.push(ResultRow::new("Hole Fit", n));
    }
    if kind == PinKind::Clevis {
        let (dk, k, dp, _) = clevis_proportions(j.d);
        rows.push(ResultRow::new(
            "Head",
            format!("Ø{dk:.1} × {k:.1} mm, split pin Ø{dp:.1}"),
        ));
    }
    if kind == PinKind::Radial {
        rows.push(ResultRow::new(
            "Force at the Shaft",
            format!("{:.0} N", j.radial_force()),
        ));
    }
    for c in j.checks() {
        let ok = c.value <= lim[c.allowed];
        rows.push(
            ResultRow::new(c.name, format!("{:.1} MPa", c.value))
                .formula(c.formula.clone())
                .status(if ok { Status::Ok } else { Status::Fail }),
        );
        if !ok {
            warn.push(format!(
                "{} {:.1} MPa exceeds {:.0} MPa",
                c.name.to_lowercase(),
                c.value,
                lim[c.allowed]
            ));
        }
    }
    match j.smallest(lim) {
        Some(d) => rows.push(ResultRow::new(
            "Smallest Pin Diameter",
            format!("{d:.1} mm"),
        )),
        None => warn.push("no pin up to Ø100 holds the load".into()),
    }
    (rows, warn, None)
}

/// The window's lines of a pin panel.
pub(super) fn lines_of(d: &PartDialog) -> Option<super::gear_key::Lines> {
    let kind = which_of(d)?;
    let (rows, warnings, error) = results(kind, d);
    Some(super::gear_key::Lines {
        rows,
        warnings,
        error,
        note: crate::design::explain::method(generator(kind)),
    })
}

impl super::CadCraftApp {
    /// Where the pin goes from the picks: its start, its direction into the
    /// material (assembly coordinates) and a picked hole's radius. Edit
    /// without new picks: where the pin stands. Nothing picked: the origin,
    /// along Z.
    pub(super) fn pin_axis(
        &self,
        d: &PartDialog,
    ) -> Result<(Point3, Vector3, Option<f64>), String> {
        // Edit: where the pin stands, unless the picks place it anew (Edit
        // keeps some picks, not every one a placement needs).
        let standing = d
            .element_edit
            .first()
            .and_then(|&(occ, _)| self.assembly()?.find(occ))
            .map(|o| {
                (
                    o.transform * Point3::origin(),
                    o.transform * Vector3::z(),
                    None,
                )
            });
        let picked = |k: &str| d.ref_of(k).is_some();
        let any = ["hole", "point", "start", "ref1", "ref2", "circle"]
            .iter()
            .any(|k| picked(k) && !sel_hidden(d, k));
        if !any {
            return Ok(standing.unwrap_or((Point3::origin(), Vector3::z(), None)));
        }
        match (self.pin_axis_picked(d), standing) {
            (Err(_), Some(s)) => Ok(s),
            (r, _) => r,
        }
    }

    /// [`Self::pin_axis`] from the picks of the placement chosen.
    fn pin_axis_picked(&self, d: &PartDialog) -> Result<(Point3, Vector3, Option<f64>), String> {
        use crate::assembly::bolted::{self, Reference};
        let geom = |k: &str| d.ref_of(k).and_then(|r| self.bolt_world(r));
        let need = |k: &str, what: &str| geom(k).ok_or_else(|| format!("pick the {what}"));
        let radius = |g: &Geom| match *g {
            Geom::Cylinder { r, .. } | Geom::Circle { r, .. } => Some(r),
            _ => None,
        };
        match placement(d) {
            Placement::ByHole => {
                let hole = need("hole", "existing hole")?;
                let r = radius(&hole);
                match geom("start") {
                    Some(start) => {
                        let a = bolted::entry(&start, &Reference::Through(hole))?;
                        Ok((a.at, a.dir, r))
                    }
                    None => {
                        let (f, r) =
                            crate::assembly::elements::axis_frame(Some(hole), None, false)?;
                        Ok((f * Point3::origin(), -(f * Vector3::z()), r))
                    }
                }
            }
            Placement::Concentric => {
                let start = need("start", "start plane")?;
                let c = need("circle", "circular reference")?;
                let a = bolted::entry(&start, &Reference::Through(c))?;
                Ok((a.at, a.dir, None))
            }
            Placement::OnPoint => {
                let p = need("point", "point")?;
                let start = need("start", "start plane (the pin goes square to it)")?;
                let a = bolted::entry(&start, &Reference::Through(p))?;
                Ok((a.at, a.dir, None))
            }
            Placement::Linear => {
                let start = need("start", "start plane")?;
                let Geom::Plane { p, .. } = start else {
                    return Err("the start plane must be a planar face or a plane".into());
                };
                let reference = Reference::Linear {
                    e1: need("ref1", "first reference edge")?,
                    e2: need("ref2", "second reference edge")?,
                    d1: d.num(0, "Distance 1").unwrap_or(10.0),
                    d2: d.num(0, "Distance 2").unwrap_or(10.0),
                    toward: d
                        .ref_of("start")
                        .and_then(|r| self.bolt_pick_point(r))
                        .unwrap_or(p),
                };
                let a = bolted::entry(&start, &reference)?;
                Ok((a.at, a.dir, None))
            }
        }
    }

    /// The pin's place: its Z along [`Self::pin_axis`], its origin at the
    /// start (a clevis pin's head outside the start face).
    pub(super) fn pin_frame(&self, d: &PartDialog) -> Result<Transform3, String> {
        let (at, dir, _) = self.pin_axis(d)?;
        Ok(crate::assembly::pin_holes::frame(at, dir))
    }

    /// Once a frame while a pin panel is open: a new hole pick proposes the
    /// diameter, a new termination the length (along the pin's axis from
    /// its start).
    pub(super) fn pin_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let Some(kind) = which_of(d) else {
            return;
        };
        let key = format!(
            "{}|{:?}|{:?}|{:?}|{:?}",
            d.index(0, "Placement"),
            d.ref_of("hole"),
            d.ref_of("start"),
            d.ref_of("end"),
            d.ref_of("point"),
        );
        static PICKS: std::sync::Mutex<String> = std::sync::Mutex::new(String::new());
        let Ok(mut last) = PICKS.lock() else {
            return;
        };
        if *last == key {
            return;
        }
        *last = key;
        drop(last);
        let mut set: Vec<(&'static str, f64)> = Vec::new();
        if let Ok((at, dir, r)) = self.pin_axis(d) {
            if let Some(r) = r {
                set.push(("Pin Diameter", 2.0 * r));
            }
            if let Some(Geom::Plane { p, n }) = d.ref_of("end").and_then(|r| self.bolt_world(r)) {
                let den = dir.dot(&n);
                let len = if den.abs() > 1e-9 {
                    ((p - at).dot(&n) / den).abs()
                } else {
                    0.0
                };
                if len > 1e-6 {
                    match kind {
                        PinKind::Clevis => set.push(("Pin Length", len)),
                        PinKind::Secure => set.push(("Hub Diameter", len)),
                        PinKind::Radial => {}
                    }
                }
            }
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        for (l, v) in set {
            d.set_num(0, l, v);
        }
    }

    /// OK of the pin generators: the pin built on a worker, then placed
    /// (into the material from its start), its holes cut into the parts it
    /// joins and the pin seated, with its calculation, as one Undo step.
    /// Returns false: the job finishes the OK.
    pub(super) fn pin_ok(&mut self, d: &PartDialog) -> bool {
        let Some(kind) = which_of(d) else {
            return false;
        };
        let title = d.kind.title();
        let j = joint_of(kind, d);
        if let Err(e) = j.validate() {
            self.file_status = Some(Err(format!("{title}: {e}")));
            return false;
        }
        let element = crate::design::Element {
            command: generator(kind).into(),
            values: d.values(),
            ..Default::default()
        };
        self.generator_job(
            title,
            d,
            move || {
                let mut part = crate::design::pin::pin_part(&j)?;
                part.element = Some(element);
                Ok(vec![super::background::regenerated(part)?])
            },
            move |app, d, built| {
                let part = built.into_iter().next().ok_or("the pin was not built")?;
                app.pin_place(d, kind, part)
            },
        );
        false
    }

    /// The rest of a pin's OK once the pin is built.
    fn pin_place(
        &mut self,
        d: &PartDialog,
        kind: PinKind,
        part: crate::part::PartDocument,
    ) -> Result<String, String> {
        use crate::assembly::pin_holes;
        let title = d.kind.title();
        let j = joint_of(kind, d);
        let asm_id = self.part_id;
        let (at, dir, _) = self.pin_axis(d)?;
        let mut trial = self.project.clone();
        let editing = d.element_edit.first().map(|e| e.0);
        let a = self.assembly().ok_or("no assembly is open")?;
        let had = editing.and_then(|o| pin_holes::of(a, o)).cloned();
        let mut skip = pin_holes::never_cut(a);
        skip.extend(d.element_edit.iter().map(|e| e.0));
        let m = pin_holes::Making {
            pin: editing.unwrap_or(0),
            at,
            dir,
            length: j.length,
            d: j.d,
            fit: fit(d).into(),
            skip,
        };
        let asked = d.check(0, "Cut Holes in the Parts");
        let linked = (*self.linked()).clone();
        // Its holes: a new pin when asked; an edited pin when it had holes
        // (one placed before pins cut holes stands the old way round).
        let (occ, cut) = match editing {
            None => {
                let axis = match placement(d) {
                    Placement::ByHole => d.ref_of("hole").cloned(),
                    Placement::Concentric => d.ref_of("circle").cloned(),
                    _ => None,
                };
                let (occ, _) = pin_holes::place(
                    &mut trial,
                    &linked,
                    asm_id,
                    part,
                    title,
                    &m,
                    asked,
                    axis,
                    d.ref_of("start").cloned(),
                )?;
                (occ, asked)
            }
            Some(occ) => {
                for &(_, doc) in &d.element_edit {
                    if let Some(x) = trial.document_mut(doc) {
                        x.data = DocumentData::Part(part.clone());
                    }
                    crate::design::fit_note::write_as(
                        &mut trial,
                        doc,
                        j.d,
                        fit(d),
                        pin_holes::PIN_HOLE_FIT,
                    );
                }
                let cut = asked && had.is_some();
                if cut {
                    let (_, wall) = pin_holes::make(&mut trial, &linked, asm_id, &m)?;
                    // The Mate on a hole made again follows it to its new name.
                    if let (Some(old), Some(new)) = (&had, &wall) {
                        let Some(DocumentData::Assembly(a)) =
                            trial.document_mut(asm_id).map(|x| &mut x.data)
                        else {
                            return Err("no assembly is open".into());
                        };
                        for c in a.constraints.iter_mut() {
                            if c.a.occurrence() != occ && c.b.occurrence() != occ {
                                continue;
                            }
                            for g in [&mut c.a, &mut c.b] {
                                let ours = matches!(&*g, GeomRef::Face { name, .. }
                                    if old.holes.iter().any(|h| name.starts_with(&format!("{}:", h.hole))));
                                if ours {
                                    *g = new.clone();
                                }
                            }
                        }
                    }
                } else if had.is_some() {
                    pin_holes::remove(&mut trial, &linked, asm_id, occ)?;
                }
                (occ, cut)
            }
        };
        let cut_count = pin_holes_count(&trial, asm_id, occ);
        self.history.break_coalescing();
        self.checkpoint(title);
        self.project = trial;
        self.asm.libs.forget_linked();
        self.note_linked_bases();
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = vec![occ];
        self.asm.sub.clear();
        self.scene_dirty = true;
        let (_, warn, _) = results(kind, d);
        let mut text = format!("{title}: Ø{:.1} × {:.1} mm placed", j.d, j.length);
        if cut {
            text.push_str(&match cut_count {
                0 => ", no part to cut along it".to_owned(),
                1 => format!(", its {} hole cut in 1 part", fit(d)),
                n => format!(", its {} holes cut in {n} parts", fit(d)),
            });
        }
        if let Some(w) = warn.first() {
            text.push_str(&format!(" (Warning: {w})"));
        }
        Ok(text)
    }

    /// Delete of pins that cut holes: their holes go with them (no Undo
    /// step: the caller's). On failure nothing changes.
    pub(super) fn pin_holes_remove(&mut self, occs: &[u32]) -> Result<(), String> {
        let asm_id = self.part_id;
        let Some(a) = self.assembly() else {
            return Ok(());
        };
        let pins: Vec<u32> = occs
            .iter()
            .copied()
            .filter(|o| crate::assembly::pin_holes::of(a, *o).is_some())
            .collect();
        if pins.is_empty() {
            return Ok(());
        }
        let mut trial = self.project.clone();
        let mut lk = (*self.linked()).clone();
        for p in pins {
            lk = crate::assembly::pin_holes::remove(&mut trial, &lk, asm_id, p)?;
        }
        self.project = trial;
        self.asm.libs.forget_linked();
        self.scene_dirty = true;
        Ok(())
    }
}

/// How many holes pin `occ` cut.
fn pin_holes_count(
    p: &crate::document::Project,
    asm: crate::document::DocumentId,
    occ: u32,
) -> usize {
    match p.document(asm).map(|x| &x.data) {
        Some(DocumentData::Assembly(a)) => {
            crate::assembly::pin_holes::of(a, occ).map_or(0, |r| r.holes.len())
        }
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::super::cam_window::tests::Panel;
    use super::*;

    impl Values for Panel {
        fn num(&self, tab: usize, label: &str) -> Option<f64> {
            super::super::cam_window::Values::num(self, tab, label)
        }
        fn index(&self, tab: usize, label: &str) -> usize {
            super::super::cam_window::Values::index(self, tab, label)
        }
    }

    /// Every pin works from its defaults (no picks), its checks hold, its
    /// results are explained and its part builds.
    #[test]
    fn defaults_make_a_pin() {
        for (kind, pages) in [
            (PinKind::Clevis, CLEVIS_PAGES),
            (PinKind::Secure, SECURE_PAGES),
            (PinKind::Radial, RADIAL_PAGES),
        ] {
            let p = Panel::of(pages);
            let (rows, warn, err) = results(kind, &p);
            assert!(
                err.is_none() && warn.is_empty(),
                "{kind:?}: {err:?} {warn:?}"
            );
            for r in &rows {
                assert!(
                    crate::design::explain::result(generator(kind), &r.label).is_some(),
                    "{kind:?}: no explanation of {}",
                    r.label
                );
            }
            let part = crate::design::pin::pin_part(&joint_of(kind, &p)).unwrap();
            super::super::background::regenerated(part).unwrap();
        }
    }
}
