//! Bevel Gears and Worm Gear (spec 6.2-design-calculators §3.4c, §3.4d):
//! the panels' values through `design::bevel` / `design::worm`, the results
//! in the generator window, where OK puts the parts (gear 1 / the worm on its
//! picked axis or at the origin, its partner meshing with it), a live preview
//! built on a worker, the picks proposing values (two axes: the shaft angle
//! of a bevel pair, the diameter factor of a worm drive), and OK: the parts
//! as mesh bodies (`design::gear_mesh`) seated by relationships and turned
//! together by a motion link.

use std::f64::consts::{PI, TAU};
use std::sync::Arc;

use eframe::egui;

use super::CadCraftApp;
use super::asm_planned::AsmPlanned;
use super::background::{Recipe, build_all, regenerated};
use super::gear_key::Lines;
use super::gear_window::{Built, GEAR_KEYS};
use super::part_planned::{PartDialog, Planned};
use crate::assembly::elements;
use crate::design::bevel::{self, BevelGeometry, BevelPair};
use crate::design::gear::{self, BendingFactors, GEAR_WEIBULL};
use crate::design::gear_mesh;
use crate::design::record::Status;
use crate::design::worm::{self, WormGeometry, WormPair};
use crate::kernel::{Point3, Transform3, Vector3};
use crate::part::PartDocument;

/// The element ids parts made by these generators store.
pub(super) const BEVEL_ID: &str = "design.bevel_gear";
/// The worm drive's.
pub(super) const WORM_ID: &str = "design.worm_gear";

/// Whether `d` is the Bevel Gears panel.
pub(super) fn is_bevel(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(AsmPlanned::BevelGear)
}

/// Whether `d` is the Worm Gear panel.
pub(super) fn is_worm(d: &PartDialog) -> bool {
    d.kind == Planned::Asm(AsmPlanned::WormGear)
}

/// Either of them.
pub(super) fn is_more(d: &PartDialog) -> bool {
    is_bevel(d) || is_worm(d)
}

fn teeth(d: &PartDialog, l: &str, def: f64) -> u32 {
    d.num(0, l).unwrap_or(def).round().max(1.0) as u32
}

/// The bevel pair of the Design page.
pub(super) fn bevel_of(d: &PartDialog) -> BevelPair {
    let n = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    BevelPair {
        module: n("Module", 3.0),
        teeth: [
            teeth(d, "Number of Teeth 1", 20.0),
            teeth(d, "Number of Teeth 2", 40.0),
        ],
        shaft_angle: n("Shaft Angle", 90.0).to_radians(),
        pressure_angle: n("Pressure Angle", 20.0).to_radians(),
        face: n("Facewidth", 20.0),
    }
}

/// The worm drive of the panel (friction from the Calculation page).
pub(super) fn worm_of(d: &PartDialog) -> WormPair {
    let n = |l: &str, def: f64| d.num(0, l).unwrap_or(def);
    WormPair {
        module: n("Module", 3.0),
        starts: teeth(d, "Number of Starts", 1.0),
        teeth: teeth(d, "Number of Teeth 2", 30.0),
        diameter_factor: n("Diameter Factor", 10.0),
        pressure_angle: n("Pressure Angle", 20.0).to_radians(),
        face: n("Facewidth 2", 24.0),
        length: n("Worm Length", 0.0).max(0.0),
        friction: d.num(1, "Friction Coefficient").unwrap_or(0.05),
        right_hand: d.index(0, "Hand") == 0,
    }
}

fn f2(a: [f64; 2]) -> String {
    format!("{:.3} / {:.3} mm", a[0], a[1])
}

/// The safety row of a bending stress.
fn safety_row(
    l: &mut Lines,
    label: String,
    j: f64,
    sb: f64,
    allowed: f64,
    need: f64,
    formula: String,
) {
    let fs = allowed / sb;
    let r = l.row(
        label,
        format!(
            "J {j:.3}, {sb:.1} MPa, safety {fs:.2} {} {need:.2}",
            if fs >= need { "≥" } else { "< (too weak)" }
        ),
    );
    r.status = if fs >= need { Status::Ok } else { Status::Fail };
    r.formula = formula;
}

/// Bevel Gears' results.
pub(super) fn bevel_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "Tredgold's virtual spur gear at the middle of the face (Kimball and Barr); \
               bending eq. 53 and life eq. 65–70 of NASA RP-1152 on it",
        ..Lines::default()
    };
    let p = bevel_of(d);
    let g = match p.geometry() {
        Ok(g) => g,
        Err(e) => {
            l.error = Some(format!("Bevel Gears: {e}"));
            return l;
        }
    };
    let deg = |a: [f64; 2]| format!("{:.3}° / {:.3}°", a[0].to_degrees(), a[1].to_degrees());
    l.row("Pitch Cone Angle", deg(g.cone)).formula = format!(
        "tan γ1 = sin Σ / (z2/z1 + cos Σ) = sin {:.1}° / ({}/{} + cos {:.1}°); γ1 = {:.3}°",
        p.shaft_angle.to_degrees(),
        p.teeth[1],
        p.teeth[0],
        p.shaft_angle.to_degrees(),
        g.cone[0].to_degrees()
    );
    l.row(
        "Ratio",
        format!("{:.4}", f64::from(p.teeth[1]) / f64::from(p.teeth[0])),
    );
    l.row("Pitch Diameter", f2(g.pitch));
    l.row("Outside Diameter", f2(g.tip));
    l.row("Root Diameter", f2(g.root));
    l.row("Cone Distance", format!("{:.3} mm", g.cone_distance))
        .formula = format!(
        "R = d1 / (2 sin γ1) = {:.3} / (2 sin {:.3}°) = {:.3} mm",
        g.pitch[0],
        g.cone[0].to_degrees(),
        g.cone_distance
    );
    l.row(
        "Virtual Teeth",
        format!("{:.2} / {:.2}", g.virtual_teeth[0], g.virtual_teeth[1]),
    )
    .formula = format!(
        "zv = z / cos γ = {} / cos {:.3}° = {:.2}",
        p.teeth[0],
        g.cone[0].to_degrees(),
        g.virtual_teeth[0]
    );
    l.row("Mean Module", format!("{:.4} mm", g.mean_module))
        .formula = format!(
        "mm = m·(R − b/2) / R = {}·({:.3} − {}/2) / {:.3} = {:.4} mm",
        p.module, g.cone_distance, p.face, g.cone_distance, g.mean_module
    );
    l.row(
        "Contact Ratio",
        format!("{:.3}", g.virtual_geometry.contact_ratio),
    );
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let power = n("Power (kW)", 5.0) * 1000.0;
    let rpm = n("Speed (rpm)", 1500.0);
    if power > 0.0 && rpm > 0.0 {
        let t = gear::torque_from_power(power, rpm);
        let f = bevel::loads(&p, &g, t);
        l.row("Torque (gear 1)", format!("{:.2} N·m", t / 1000.0));
        l.row("Tangential Force", format!("{:.1} N", f.tangential))
            .formula = format!(
            "Wt = 2·T / dm1 = 2·{t:.0} / {:.3} = {:.1} N",
            g.mean_pitch[0], f.tangential
        );
        l.row(
            "Radial / Axial Force (gear 1)",
            format!("{:.1} / {:.1} N", f.radial, f.axial),
        )
        .formula = format!(
            "Wr = Wt·tan α·cos γ1 = {:.1} N; Wa = Wt·tan α·sin γ1 = {:.1} N",
            f.radial, f.axial
        );
        let level = n("Accuracy Level (AGMA)", 8.0).round().clamp(3.0, 11.0) as u32;
        let v = gear::pitch_line_velocity(g.mean_pitch[0], rpm);
        let kv = gear::dynamic_factor(level, v);
        l.row(
            "Pitch-Line Velocity",
            format!("{v:.2} m/s, Kv {kv:.3} (level {level}, Fig. 25)"),
        );
        let factors = BendingFactors {
            j: 0.0,
            ka: n("Application Factor Ka", 1.0),
            km: n("Load Distribution Factor Km", 1.3),
            kv,
        };
        let allowed = n("Allowable Bending Stress (MPa)", 250.0);
        let need = n("Minimal Safety Factor (bending)", 1.5);
        let tip = d.check(1, "Load at the Tip");
        for k in 0..2 {
            match bevel::bending(&g, k, f.tangential, &factors, tip) {
                Ok((sb, j)) => {
                    let formula = format!(
                        "σb = Wt·Ka·Ks·Km / (Kv·b·mm·J) = {:.1}·{}·{:.3}·{} / ({kv:.3}·{}·{:.4}·{j:.3}) = {sb:.1} MPa",
                        f.tangential,
                        factors.ka,
                        gear::size_factor(g.mean_module),
                        factors.km,
                        p.face,
                        g.mean_module
                    );
                    safety_row(
                        &mut l,
                        format!("Gear {} Bending Stress (eq. 53)", k + 1),
                        j,
                        sb,
                        allowed,
                        need,
                        formula,
                    );
                }
                Err(e) => {
                    l.row(format!("Gear {} Bending Stress", k + 1), e);
                }
            }
        }
        let vg = &g.virtual_geometry;
        match gear::tooth_life(vg, &g.virtual_pair, f.normal, p.face, false) {
            Ok(life) => {
                let t10 = life.t10 * n("Life Factor (material)", 1.0);
                let g10 = gear::gear_life(t10, p.teeth[0]);
                let rel = (n("Reliability (%)", 90.0) / 100.0).clamp(0.01, 0.99999);
                let life_h = gear::life_at(g10, rel, GEAR_WEIBULL) * 1e6 / rpm / 60.0;
                let need_h = n("Required Life (h)", 10000.0);
                let r = l.row(
                    "Gear 1 Life (eq. 67, 70)",
                    format!(
                        "{life_h:.0} h at {:.2} % {} {need_h:.0} h required",
                        rel * 100.0,
                        if life_h >= need_h {
                            "≥"
                        } else {
                            "< (too short)"
                        }
                    ),
                );
                r.status = if life_h >= need_h {
                    Status::Ok
                } else {
                    Status::Fail
                };
            }
            Err(e) => {
                l.row("Surface Life", e);
            }
        }
    }
    l.warnings = g.warnings.iter().map(|w| format!("Warning: {w}")).collect();
    l
}

/// Worm Gear's results.
pub(super) fn worm_lines(d: &PartDialog) -> Lines {
    let mut l = Lines {
        note: "The worm as a screw (Kimball and Barr); the gear's teeth in bending by eq. 53 of \
               NASA RP-1152 against the worm's axial section; wear and heat are not checked",
        ..Lines::default()
    };
    let p = worm_of(d);
    let g = match p.geometry() {
        Ok(g) => g,
        Err(e) => {
            l.error = Some(format!("Worm Gear: {e}"));
            return l;
        }
    };
    l.row("Ratio", format!("{:.3}", g.ratio)).formula =
        format!("i = z2 / z1 = {} / {} = {:.3}", p.teeth, p.starts, g.ratio);
    l.row("Pitch Diameter", f2(g.pitch)).formula = format!(
        "d1 = q·m = {}·{}; d2 = z2·m = {}·{}",
        p.diameter_factor, p.module, p.teeth, p.module
    );
    l.row("Outside Diameter", f2(g.tip));
    l.row("Root Diameter", f2(g.root));
    l.row("Center Distance", format!("{:.3} mm", g.center_distance))
        .formula = format!(
        "a = (d1 + d2) / 2 = ({:.3} + {:.3}) / 2 = {:.3} mm",
        g.pitch[0], g.pitch[1], g.center_distance
    );
    l.row("Lead", format!("{:.3} mm", g.lead)).formula = format!(
        "pz = z1·π·m = {}·π·{} = {:.3} mm",
        p.starts, p.module, g.lead
    );
    l.row("Lead Angle", format!("{:.3}°", g.lead_angle.to_degrees()))
        .formula = format!(
        "tan γ = z1 / q = {} / {} ; γ = {:.3}°",
        p.starts,
        p.diameter_factor,
        g.lead_angle.to_degrees()
    );
    l.row("Worm Length", format!("{:.3} mm", g.length));
    l.row("Efficiency", format!("{:.1} %", g.efficiency * 100.0))
        .formula = format!(
        "η = tan γ / tan(γ + ρ') = tan {:.3}° / tan({:.3}° + {:.3}°) = {:.4}; tan ρ' = μ / cos αn",
        g.lead_angle.to_degrees(),
        g.lead_angle.to_degrees(),
        g.friction_angle.to_degrees(),
        g.efficiency
    );
    let back = l.row(
        "Back-Driving",
        if g.back_efficiency > 0.0 {
            format!(
                "efficiency {:.1} %, not self-locking",
                g.back_efficiency * 100.0
            )
        } else {
            "self-locking (the gear cannot turn the worm)".into()
        },
    );
    back.formula = format!(
        "η' = tan(γ − ρ') / tan γ = tan({:.3}° − {:.3}°) / tan {:.3}° = {:.4}",
        g.lead_angle.to_degrees(),
        g.friction_angle.to_degrees(),
        g.lead_angle.to_degrees(),
        g.back_efficiency
    );
    let n = |lb: &str, def: f64| d.num(1, lb).unwrap_or(def);
    let power = n("Power (kW)", 0.5) * 1000.0;
    let rpm = n("Speed (rpm)", 1450.0);
    if power > 0.0 && rpm > 0.0 {
        let t1 = gear::torque_from_power(power, rpm);
        let (t2, wt2, wt1) = worm::loads(&g, t1);
        l.row(
            "Torque",
            format!("{:.2} / {:.2} N·m", t1 / 1000.0, t2 / 1000.0),
        )
        .formula = format!(
            "T2 = T1·i·η = {:.3}·{:.3}·{:.4} = {:.2} N·m",
            t1 / 1000.0,
            g.ratio,
            g.efficiency,
            t2 / 1000.0
        );
        l.row("Gear Speed", format!("{:.2} rpm", rpm / g.ratio));
        l.row("Tangential Force (gear)", format!("{wt2:.1} N"))
            .formula = format!(
            "Wt2 = 2·T2 / d2 = 2·{t2:.0} / {:.3} = {wt2:.1} N (the worm's axial force)",
            g.pitch[1]
        );
        l.row("Tangential Force (worm)", format!("{wt1:.1} N"))
            .formula = format!(
            "Wt1 = 2·T1 / d1 = 2·{t1:.0} / {:.3} = {wt1:.1} N (the gear's axial force)",
            g.pitch[0]
        );
        l.row(
            "Sliding Velocity",
            format!("{:.2} m/s", worm::sliding_speed(&g, rpm)),
        );
        let level = n("Accuracy Level (AGMA)", 8.0).round().clamp(3.0, 11.0) as u32;
        let v2 = gear::pitch_line_velocity(g.pitch[1], rpm / g.ratio);
        let kv = gear::dynamic_factor(level, v2);
        match gear::geometry_factor(&g.wheel_pair, &g.wheel_geometry, 0, false) {
            Ok(jf) => {
                let f = BendingFactors {
                    j: jf.j,
                    ka: n("Application Factor Ka", 1.0),
                    km: n("Load Distribution Factor Km", 1.3),
                    kv,
                };
                let sb = gear::bending_stress(wt2, p.face, p.module, &f);
                let formula = format!(
                    "σb = Wt2·Ka·Ks·Km / (Kv·b2·m·J) = {wt2:.1}·{}·{:.3}·{} / ({kv:.3}·{}·{}·{:.3}) = {sb:.1} MPa",
                    f.ka,
                    gear::size_factor(p.module),
                    f.km,
                    p.face,
                    p.module,
                    f.j
                );
                safety_row(
                    &mut l,
                    "Gear Bending Stress (eq. 53)".into(),
                    f.j,
                    sb,
                    n("Allowable Bending Stress (MPa)", 70.0),
                    n("Minimal Safety Factor (bending)", 1.5),
                    formula,
                );
            }
            Err(e) => {
                l.row("Gear Bending Stress", e);
            }
        }
    }
    l.warnings = g.warnings.iter().map(|w| format!("Warning: {w}")).collect();
    l
}

/// What OK builds and where.
#[derive(Clone, Debug)]
pub(super) enum Drive {
    Bevel(BevelPair, BevelGeometry),
    Worm(WormPair, WormGeometry),
}

/// Where OK puts the parts: (index, place, bore), the selector gear 2's
/// axis Mate takes (empty: a coordinate system where it stands), gear 2's
/// turns per turn of gear 1 about their axes, the axes.
#[derive(Clone, Debug)]
pub(super) struct MoreLayout {
    pub drive: Drive,
    pub items: Vec<(usize, Transform3, f64)>,
    pub seat2: &'static str,
    pub ratio: f64,
    pub axes: [Vector3; 2],
    pub warning: Option<String>,
}

impl MoreLayout {
    fn key(&self) -> String {
        let parts: Vec<String> = self
            .items
            .iter()
            .map(|(k, _, b)| format!("{k}:{b:.6}"))
            .collect();
        let drive = match &self.drive {
            Drive::Bevel(p, _) => format!("{p:?}"),
            Drive::Worm(p, g) => format!("{p:?}{:.6}", g.length),
        };
        format!("{drive}|{}", parts.join(";"))
    }
}

/// Builds part `k` of `l`.
fn build(l: &MoreLayout, k: usize, bore: f64) -> Result<PartDocument, String> {
    match &l.drive {
        Drive::Bevel(p, g) => gear_mesh::bevel_part(p, g, k, bore),
        Drive::Worm(p, g) if k == 0 => gear_mesh::worm_part(p, g, bore),
        Drive::Worm(p, g) => gear_mesh::wheel_part(p, g, bore),
    }
}

/// `v` turned by `t` about unit axis `a` (Rodrigues).
fn turn(v: Vector3, a: Vector3, t: f64) -> Vector3 {
    v * t.cos() + a.cross(&v) * t.sin() + a * a.dot(&v) * (1.0 - t.cos())
}

/// A frame at `o` with axes `x` and `z` (square to each other).
fn frame(o: Point3, x: Vector3, z: Vector3) -> Transform3 {
    let z = z.normalize();
    let x = (x - z * z.dot(&x)).normalize();
    let y = z.cross(&x);
    let r = nalgebra::Rotation3::from_basis_unchecked(&[x, y, z]);
    Transform3::from_parts(
        o.coords.into(),
        nalgebra::UnitQuaternion::from_rotation_matrix(&r),
    )
}

/// Gear 2's turn per turn of gear 1, from gear 2's place.
type RatioOf = Box<dyn Fn(&Transform3) -> f64>;

impl CadCraftApp {
    /// The parts' places: gear 1 (the worm) on its picked axis and start
    /// plane (else at the origin), gear 2 where it meshes with it. Gear 2's
    /// picked axis seats it when it is the line the layout puts it on.
    pub(super) fn more_layout(&self, d: &PartDialog) -> Result<MoreLayout, String> {
        let (base, r1) =
            self.axis_placement(d, GEAR_KEYS[0].0, GEAR_KEYS[0].1, d.check(0, "Flip 1"))?;
        let bore = |r: Option<f64>| r.map_or(0.0, |r| 2.0 * r);
        let (drive, local2, ratio_of): (Drive, Transform3, RatioOf) = if is_bevel(d) {
            let p = bevel_of(d);
            let g = p.geometry()?;
            let s = p.shaft_angle;
            let apex = Point3::new(0.0, 0.0, g.apex[0]);
            let a2 = Vector3::new(-s.sin(), 0.0, s.cos());
            let o2 = apex - a2 * g.apex[1];
            let pp = Point3::new(g.pitch[0] / 2.0, 0.0, 0.0);
            let x2 = turn((pp - o2).normalize(), a2, PI / f64::from(p.teeth[1]));
            let local2 = frame(o2, x2, a2);
            let pw = base * pp;
            let ratio: RatioOf = Box::new(move |t2: &Transform3| {
                let (a1, a2) = (base * Vector3::z(), t2 * Vector3::z());
                let c1 = a1.cross(&(pw - base * Point3::origin()));
                let c2 = a2.cross(&(pw - t2 * Point3::origin()));
                c1.dot(&c2) / c2.norm_squared()
            });
            (Drive::Bevel(p, g), local2, ratio)
        } else {
            let p = worm_of(d);
            let g = p.geometry()?;
            let zc = g.length / 2.0;
            let o2 = Point3::new(g.center_distance, -p.face / 2.0, zc);
            let x2 = turn(-Vector3::x(), Vector3::y(), PI / f64::from(p.teeth));
            let local2 = frame(o2, x2, Vector3::y());
            let pw = base * Point3::new(g.pitch[0] / 2.0, 0.0, zc);
            let hand = if p.right_hand { 1.0 } else { -1.0 };
            let lead = g.lead;
            let ratio: RatioOf = Box::new(move |t2: &Transform3| {
                let (a1, a2) = (base * Vector3::z(), t2 * Vector3::z());
                let c2 = a2.cross(&(pw - t2 * Point3::origin()));
                -hand * lead / TAU * a1.dot(&c2) / c2.norm_squared()
            });
            (Drive::Worm(p, g), local2, ratio)
        };
        let place2 = base * local2;
        let mut items = Vec::new();
        let models = if is_bevel(d) {
            ["Gear 1", "Gear 2"]
        } else {
            ["Worm", "Worm Gear"]
        };
        if d.index(0, models[0]) == 0 {
            items.push((0, base, bore(r1)));
        }
        // Gear 2's own pick: its bore, and its seat when the layout's axis
        // is that line.
        let mut seat2 = "";
        let mut warning = None;
        let mut r2 = None;
        if d.refs.get("cyl2").is_some_and(|v| !v.is_empty()) {
            let (t, r) = self.axis_placement(d, "cyl2", "", false)?;
            r2 = r;
            let (n, q) = (t * Vector3::z(), t * Point3::origin());
            let (m, o) = (place2 * Vector3::z(), place2 * Point3::origin());
            let off = (o - q) - n * n.dot(&(o - q));
            if n.cross(&m).norm() < 1e-4 && off.norm() < 1e-3 {
                seat2 = "cyl2";
            } else {
                warning = Some(
                    "gear 2's picked axis is not where it meshes with gear 1; it is placed where it \
                     meshes"
                        .to_owned(),
                );
            }
        }
        if d.index(0, models[1]) == 0 {
            items.push((1, place2, bore(r2)));
        }
        Ok(MoreLayout {
            ratio: ratio_of(&place2),
            axes: [base * Vector3::z(), place2 * Vector3::z()],
            drive,
            items,
            seat2,
            warning,
        })
    }

    /// The angle between the two picked axes (bevel) or the diameter factor
    /// their distance asks for (worm), with the note.
    fn more_proposal(&self, d: &PartDialog) -> Result<(&'static str, f64, String), String> {
        let (t1, _) = self.axis_placement(d, "cyl1", "", d.check(0, "Flip 1"))?;
        let (t2, _) = self.axis_placement(d, "cyl2", "", false)?;
        let (n1, n2) = (t1 * Vector3::z(), t2 * Vector3::z());
        let (p1, p2) = (t1 * Point3::origin(), t2 * Point3::origin());
        let c = n1.cross(&n2);
        let gap = if c.norm() < 1e-9 {
            ((p2 - p1) - n1 * n1.dot(&(p2 - p1))).norm()
        } else {
            (p2 - p1).dot(&c.normalize()).abs()
        };
        if is_bevel(d) {
            if c.norm() < 1e-6 {
                return Err(
                    "the picked axes are parallel (bevel gears need intersecting axes)".into(),
                );
            }
            if gap > 1e-3 {
                return Err(format!(
                    "the picked axes do not meet ({gap:.3} mm apart): bevel gears need intersecting axes"
                ));
            }
            // The angle between the axes as picked (Flip 1 turns gear 1's
            // the other way: Σ becomes 180° − Σ).
            let s = n1
                .dot(&n2)
                .clamp(-1.0, 1.0)
                .acos()
                .to_degrees()
                .clamp(5.0, 175.0);
            Ok((
                "Shaft Angle",
                s,
                format!("Shaft angle {s:.3}° taken from the picked axes"),
            ))
        } else {
            if n1.dot(&n2).abs() > 1e-4 {
                return Err(
                    "the picked axes are not square to each other (a worm drive needs 90°)".into(),
                );
            }
            let p = worm_of(d);
            let q = 2.0 * gap / p.module - f64::from(p.teeth);
            if q < 4.0 {
                return Err(format!(
                    "the picked axes are {gap:.3} mm apart: with module {} and {} teeth the worm would \
                     need q = {q:.3} (at least 4)",
                    p.module, p.teeth
                ));
            }
            Ok((
                "Diameter Factor",
                q,
                format!("Diameter factor q = {q:.4} from the axes' distance {gap:.3} mm"),
            ))
        }
    }

    /// Once a frame while Bevel Gears or Worm Gear is open: the values the
    /// picks propose, the preview built on a worker and shown where OK puts
    /// the parts. The preview goes when the panel closes.
    pub(super) fn more_follow(&mut self, ctx: &egui::Context) {
        let shown_key = egui::Id::new("gear_more_preview_shown");
        let Some(d) = self.part_planned.as_ref().filter(|d| is_more(d)) else {
            if ctx.data(|m| m.get_temp(shown_key)).unwrap_or(false) {
                ctx.data_mut(|m| m.insert_temp(shown_key, false));
                self.scene_dirty = true;
            }
            return;
        };
        ctx.data_mut(|m| m.insert_temp(shown_key, true));
        let picks = format!(
            "{:?}{:?}{:?}",
            d.refs.get("cyl1"),
            d.refs.get("cyl2"),
            d.check(0, "Flip 1")
        );
        let mut proposal = None;
        if picks != d.gear.picks
            && ["cyl1", "cyl2"]
                .iter()
                .all(|k| d.refs.get(*k).is_some_and(|v| !v.is_empty()))
        {
            proposal = Some(self.more_proposal(d));
        }
        let Some(d) = self.part_planned.as_mut() else {
            return;
        };
        d.gear.picks = picks;
        let title = d.kind.title();
        match proposal {
            Some(Ok((label, v, note))) => {
                d.set_num(0, label, v);
                d.gear.note = Some(note);
            }
            Some(Err(e)) => d.gear.note = Some(format!("{title}: {e}")),
            None => {}
        }
        let d = d.clone();
        let Ok(layout) = self.more_layout(&d) else {
            self.gear_scene_follow(ctx, &d, String::new());
            return;
        };
        let key = layout.key();
        if let Ok(mut slot) = d.gear.preview.lock() {
            let current = slot.done.as_ref().is_some_and(|(k, _)| *k == key);
            if !current && slot.running.is_none() {
                slot.running = Some(key.clone());
                let shared = d.gear.preview.clone();
                let l = layout.clone();
                std::thread::spawn(move || {
                    let built: Built = l
                        .items
                        .iter()
                        .map(|(k, _, bore)| {
                            let mut p = build(&l, *k, *bore)?;
                            p.regenerate().map_err(|e| e.to_string())?;
                            Ok((*k, Arc::new(p)))
                        })
                        .collect();
                    if let Ok(mut slot) = shared.lock() {
                        slot.running = None;
                        slot.done = Some((key, built));
                        slot.rev += 1;
                    }
                });
            }
        }
        let rev = d.gear.preview.lock().map_or(0, |s| s.rev);
        let places: Vec<String> = layout
            .items
            .iter()
            .map(|(k, t, ..)| format!("{k}{:?}", t.to_homogeneous()))
            .collect();
        self.gear_scene_follow(ctx, &d, format!("{rev}|{}", places.join(";")));
    }

    /// The preview in the scene, see-through where OK puts the parts.
    pub(super) fn more_preview_scene(&self, g: &mut super::renderer::SceneGeometry) {
        let Some(d) = self.part_planned.as_ref().filter(|d| is_more(d)) else {
            return;
        };
        let Ok(layout) = self.more_layout(d) else {
            return;
        };
        let parts: Vec<(usize, Arc<PartDocument>)> = d
            .gear
            .preview
            .lock()
            .ok()
            .and_then(|s| s.done.as_ref().and_then(|(_, r)| r.as_ref().ok().cloned()))
            .unwrap_or_default();
        for (k, place, _) in &layout.items {
            let Some((_, part)) = parts.iter().find(|(i, _)| i == k) else {
                continue;
            };
            let tint = if *k == 0 {
                [0.35, 0.65, 1.0]
            } else {
                [0.4, 0.85, 0.45]
            };
            super::material::add_part_meshes_seen(g, part, Some(place), Some(tint), Some(0.55));
        }
    }

    /// OK of Bevel Gears / Worm Gear: the parts built on a worker, then
    /// placed, seated and linked as one Undo step. Returns false: the job
    /// closes the panel.
    pub(super) fn more_ok(&mut self, d: &PartDialog) -> bool {
        let r = if d.element_edit.is_empty() {
            self.more_make(d)
        } else {
            self.more_rebuild(d)
        };
        if let Err(e) = r {
            self.file_status = Some(Err(format!("{}: {e}", d.kind.title())));
        }
        false
    }

    fn more_make(&mut self, d: &PartDialog) -> Result<(), String> {
        let layout = self.more_layout(d)?;
        if layout.items.is_empty() {
            return Err(
                "both parts are set to No Model (Feature is for Spur Gears only yet)".into(),
            );
        }
        let id = if is_bevel(d) { BEVEL_ID } else { WORM_ID };
        let mut todo: Vec<Recipe> = Vec::new();
        let mut rest = Vec::new();
        for (k, place, bore) in layout.items.clone() {
            let mut element = crate::design::Element {
                command: id.into(),
                index: k,
                values: d.values(),
                ..Default::default()
            };
            element.extra.insert("bore".into(), bore);
            let l = layout.clone();
            todo.push(Box::new(move || {
                let mut part = build(&l, k, bore)?;
                part.element = Some(element);
                regenerated(part)
            }));
            rest.push((place, k));
        }
        self.generator_job(
            d.kind.title(),
            d,
            move || build_all(todo),
            move |app, d, built| {
                let parts = built
                    .into_iter()
                    .zip(rest)
                    .map(|(p, (t, k))| (p, t, k))
                    .collect();
                app.more_place(d, parts)
            },
        );
        Ok(())
    }

    /// Places the built parts, seats them and links their turns.
    fn more_place(
        &mut self,
        d: &PartDialog,
        parts: Vec<(PartDocument, Transform3, usize)>,
    ) -> Result<String, String> {
        let layout = self.more_layout(d)?;
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let mut occs = Vec::new();
        let mut mates = Vec::new();
        let bevel = is_bevel(d);
        // Nothing picked: both parts sit on one free carrier (the pair moves
        // as one, each turns about its axis as the link lets it).
        let carrier = if parts.len() == 2
            && super::gear_key::nothing_picked(d, &[GEAR_KEYS[0], ("cyl2", "start2")])
        {
            let places: Vec<Transform3> = parts.iter().map(|p| p.1).collect();
            let name = format!("{} Carrier", d.kind.title());
            Some(elements::carrier_seats(&mut trial, asm_id, &name, &places)?.1)
        } else {
            None
        };
        for (i, (part, place, k)) in parts.into_iter().enumerate() {
            // Document names take a number after them (`Bevel Pinion1`).
            let name = match (bevel, k) {
                (true, 0) => "Bevel Pinion",
                (true, _) => "Bevel Gear",
                (false, 0) => "Worm",
                (false, _) => "Worm Gear",
            }
            .to_owned();
            let occ = self.place_generated(&mut trial, part, &name, place)?;
            let seat = if let Some((z, xy)) = carrier.as_ref().and_then(|c| c.get(i)).cloned() {
                let mut a = super::gear_key::asm_copy(&trial, asm_id)?;
                let s = elements::seat(&trial, &mut a, occ, z, xy)?;
                super::gear_key::put_asm(&mut trial, asm_id, a);
                s
            } else {
                let (axis, start) = if k == 0 {
                    GEAR_KEYS[0]
                } else {
                    (layout.seat2, "")
                };
                super::gear_key::seat_on(&mut trial, asm_id, d, occ, axis, start, &place)?
            };
            mates.push(seat.axis);
            occs.push(occ);
        }
        if let [m1, m2] = mates[..] {
            let mut a = super::gear_key::asm_copy(&trial, asm_id)?;
            elements::rotation_link(&trial, &mut a, m1, m2, layout.ratio, layout.axes)?;
            super::gear_key::put_asm(&mut trial, asm_id, a);
        }
        let title = d.kind.title();
        self.history.break_coalescing();
        self.checkpoint(title);
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = occs.clone();
        self.asm.sub.clear();
        self.scene_dirty = true;
        let mut text = match &layout.drive {
            Drive::Bevel(p, g) => format!(
                "{title}: {} placed, shaft angle {:.2}°, cone distance {:.3} mm, ratio {} : {}",
                occs.len(),
                p.shaft_angle.to_degrees(),
                g.cone_distance,
                p.teeth[0],
                p.teeth[1]
            ),
            Drive::Worm(p, g) => format!(
                "{title}: {} placed, centre distance {:.3} mm, ratio {} : {}",
                occs.len(),
                g.center_distance,
                p.starts,
                p.teeth
            ),
        };
        if let Some(w) = layout.warning {
            text.push_str(&format!(" (Warning: {w})"));
        }
        Ok(text)
    }
}

impl CadCraftApp {
    /// Edit Bevel Gears / Worm Gears' OK: each edited part rebuilt from the
    /// panel on a worker (its document, name and occurrence stay), then
    /// `more_replace`.
    fn more_rebuild(&mut self, d: &PartDialog) -> Result<(), String> {
        let layout = self.more_layout(d)?;
        let mut todo: Vec<Recipe> = Vec::new();
        for &(_, doc) in &d.element_edit {
            let old = super::gear_key::element_in(&self.project, doc)
                .ok_or("the part no longer exists")?;
            let k = old.index.min(1);
            let bore = old.extra.get("bore").copied().unwrap_or(0.0);
            let element = crate::design::Element {
                values: d.values(),
                ..old
            };
            let l = layout.clone();
            todo.push(Box::new(move || {
                let mut part = build(&l, k, bore)?;
                part.element = Some(element);
                regenerated(part)
            }));
        }
        self.generator_job(
            d.kind.title(),
            d,
            move || build_all(todo),
            Self::more_replace,
        );
        Ok(())
    }

    /// The rest of the Edit's OK once the parts are rebuilt (`parts` in the
    /// order of `d.element_edit`): the documents replaced; a pair seated on a
    /// coordinate system (nothing picked) has gear 2 moved where it meshes
    /// with gear 1 as it stands, and the link takes the new ratio. One Undo
    /// step.
    fn more_replace(&mut self, d: &PartDialog, parts: Vec<PartDocument>) -> Result<String, String> {
        use super::gear_key::{asm_copy, put_asm};
        let layout = self.more_layout(d)?;
        let asm_id = self.part_id;
        let mut trial = self.project.clone();
        let mut by_index: [Option<u32>; 2] = [None, None];
        for (&(occ, doc), part) in d.element_edit.iter().zip(parts) {
            let k = part.element.as_ref().map_or(0, |e| e.index.min(1));
            if let Some(x) = trial.document_mut(doc) {
                x.data = crate::document::DocumentData::Part(part);
            }
            by_index[k] = Some(occ);
        }
        if let [Some(o1), Some(o2)] = by_index {
            let a = asm_copy(&trial, asm_id)?;
            let t1 = a.find(o1).ok_or("gear 1 is gone")?.transform;
            let base = layout
                .items
                .iter()
                .find(|i| i.0 == 0)
                .map(|i| i.1)
                .unwrap_or_else(Transform3::identity);
            let place2 = layout
                .items
                .iter()
                .find(|i| i.0 == 1)
                .map(|i| i.1)
                .ok_or("gear 2 has no model")?;
            let (m1, m2) = (elements::axis_mate(&a, o1), elements::axis_mate(&a, o2));
            // From gear 1's seat (its place without its turn), else gear 1.
            let f1 = m1
                .and_then(|m| elements::seat_frame(&trial, &a, m))
                .unwrap_or(t1);
            let t2 = f1 * base.inverse() * place2;
            if let Some((seat, ucs)) = m2.and_then(|m| elements::seat_ucs(&trial, &a, m)) {
                elements::move_seat_ucs(&mut trial, asm_id, seat, &ucs, &t2)?;
                let mut a = asm_copy(&trial, asm_id)?;
                // Both at the layout's turn, so the teeth mesh as they stand.
                if let Some(o) = a.find_mut(o1) {
                    o.transform = f1;
                }
                if let Some(o) = a.find_mut(o2) {
                    o.transform = t2;
                }
                put_asm(&mut trial, asm_id, a);
            }
            let mut a = asm_copy(&trial, asm_id)?;
            if let (Some(m1), Some(m2)) = (m1, m2) {
                a.motion
                    .links
                    .retain(|l| !(l.driver == m1 && l.driven == m2));
                let t1 = a.find(o1).map_or(t1, |o| o.transform);
                let t2 = a.find(o2).map_or(t2, |o| o.transform);
                let axes = [t1 * Vector3::z(), t2 * Vector3::z()];
                elements::rotation_link(&trial, &mut a, m1, m2, layout.ratio, axes)?;
            }
            put_asm(&mut trial, asm_id, a);
        }
        let title = d.kind.title();
        self.history.break_coalescing();
        self.checkpoint(&format!("Edit {title}"));
        self.project = trial;
        self.history.break_coalescing();
        self.asm_solve(None);
        self.asm.sel = d.element_edit.iter().map(|e| e.0).collect();
        self.asm.sub.clear();
        self.scene_dirty = true;
        Ok(format!("{title}: rebuilt"))
    }
}
