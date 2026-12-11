//! Clevis Pin, Secure Pin and Radial Pin (spec 6.2-design-calculators
//! §3.10): the generators' pages, the joint read from the panel
//! ([`crate::design::pin`]), its checks as the window's results and OK: the
//! pin built on a worker and placed in the picked hole (its axis Mate and
//! the start plane), else at the assembly's origin. A picked hole proposes
//! the pin's diameter, a picked termination its length. Checks only warn.

use super::part_planned::{Page, PartDialog, Planned};
use crate::command::flow::PickKind;
use crate::design::explain_cams as ec;
use crate::design::pin::{PinJoint, PinKind, clevis_proportions};
use crate::design::record::{ResultRow, Status};

use super::part_planned::Row::{Head, Num, Sel};

const PLANE: &[PickKind] = &[PickKind::PlanarFace, PickKind::Plane];
const HOLE: &[PickKind] = &[PickKind::Face, PickKind::Edge];

const ALLOWED: &[super::part_planned::Row] = &[
    Head("Material"),
    Num("Allowable Shear Stress (MPa)", 80.0, " MPa"),
    Num("Allowable Pressure (MPa)", 40.0, " MPa"),
    Num("Allowable Bending Stress (MPa)", 150.0, " MPa"),
];

macro_rules! placement {
    () => {
        [
            Sel(
                "hole",
                "Hole",
                "select the hole's cylindrical face or rim (optional: the pin's axis and diameter)",
                HOLE,
            ),
            Sel(
                "start",
                "Start Plane",
                "select the plane the pin starts at (optional)",
                PLANE,
            ),
            Sel(
                "end",
                "Termination",
                "select the face the pin ends at (optional: its length)",
                PLANE,
            ),
        ]
    };
}

const CLEVIS_DESIGN: &[super::part_planned::Row] = &{
    let p = placement!();
    [
        p[0],
        p[1],
        p[2],
        Head("Pin"),
        Num("Pin Diameter", 12.0, " mm"),
        Num("Pin Length", 40.0, " mm"),
        Head("Joint"),
        Num("Rod Width", 12.0, " mm"),
        Num("Fork Width", 8.0, " mm"),
    ]
};

const SECURE_DESIGN: &[super::part_planned::Row] = &{
    let p = placement!();
    [
        p[0],
        p[1],
        p[2],
        Head("Pin"),
        Num("Pin Diameter", 8.0, " mm"),
        Head("Joint"),
        Num("Shaft Diameter", 30.0, " mm"),
        Num("Hub Diameter", 50.0, " mm"),
    ]
};

const RADIAL_DESIGN: &[super::part_planned::Row] = &{
    let p = placement!();
    [
        p[0],
        p[1],
        p[2],
        Head("Pin"),
        Num("Pin Diameter", 8.0, " mm"),
        Head("Joint"),
        Num("Shaft Diameter", 30.0, " mm"),
        Num("Hub Diameter", 50.0, " mm"),
        Num("Depth in Shaft", 10.0, " mm"),
    ]
};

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
}

impl Values for PartDialog {
    fn num(&self, tab: usize, label: &str) -> Option<f64> {
        PartDialog::num(self, tab, label)
    }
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
    /// Once a frame while a pin panel is open: a new hole pick proposes the
    /// diameter, a new termination the length (along the hole's axis from
    /// the start plane).
    pub(super) fn pin_follow(&mut self) {
        let Some(d) = self.part_planned.as_ref() else {
            return;
        };
        let Some(kind) = which_of(d) else {
            return;
        };
        let key = format!(
            "{:?}|{:?}|{:?}",
            d.ref_of("hole"),
            d.ref_of("start"),
            d.ref_of("end")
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
        if d.ref_of("hole").is_some()
            && let Ok((frame, r)) = self.axis_placement(d, "hole", "start", false)
        {
            if let Some(r) = r {
                set.push(("Pin Diameter", 2.0 * r));
            }
            if d.ref_of("end").is_some()
                && let Ok((end, _)) = self.axis_placement(d, "hole", "end", false)
            {
                let len = (frame.inverse() * (end * crate::kernel::Point3::origin()))
                    .z
                    .abs();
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

    /// OK of the pin generators: the pin built on a worker, then placed in
    /// the picked hole (or at the origin) as one Undo step with its
    /// calculation. Returns false: the job finishes the OK.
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
                let asm_id = app.part_id;
                let mut trial = app.project.clone();
                let occ = if d.element_edit.is_empty() {
                    let (frame, _) = app.axis_placement(d, "hole", "start", false)?;
                    crate::assembly::cam_drive::place_seated(
                        &mut trial,
                        asm_id,
                        part,
                        title,
                        frame,
                        d.ref_of("hole").cloned(),
                        d.ref_of("start").cloned(),
                    )?
                } else {
                    for &(_, doc) in &d.element_edit {
                        if let Some(x) = trial.document_mut(doc) {
                            x.data = crate::document::DocumentData::Part(part.clone());
                        }
                    }
                    d.element_edit[0].0
                };
                app.history.break_coalescing();
                app.checkpoint(title);
                app.project = trial;
                app.history.break_coalescing();
                app.asm_solve(None);
                app.asm.sel = vec![occ];
                app.asm.sub.clear();
                app.scene_dirty = true;
                let (_, warn, _) = results(kind, d);
                let mut text = format!(
                    "{title}: Ø{:.1} × {:.1} mm placed",
                    j_d(d, kind),
                    j_len(d, kind)
                );
                if let Some(w) = warn.first() {
                    text.push_str(&format!(" (Warning: {w})"));
                }
                Ok(text)
            },
        );
        false
    }
}

fn j_d(d: &PartDialog, kind: PinKind) -> f64 {
    joint_of(kind, d).d
}

fn j_len(d: &PartDialog, kind: PinKind) -> f64 {
    joint_of(kind, d).length
}

#[cfg(test)]
mod tests {
    use super::super::cam_window::tests::Panel;
    use super::*;

    impl Values for Panel {
        fn num(&self, tab: usize, label: &str) -> Option<f64> {
            super::super::cam_window::Values::num(self, tab, label)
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
