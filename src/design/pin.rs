//! Pins (spec 6.2-design-calculators §3.10): Clevis Pin (a headed pin
//! joining a rod's eye to a fork, held by a split pin), Secure Pin (a cross
//! pin through a hub and its shaft) and Radial Pin (a pin driven radially
//! through a hub into its shaft). The checks are derived from first
//! principles (statics of the joint; the textbook forms, e.g. Kimball and
//! Barr, *Elements of Machine Design*, 1909, for the pins of knuckle
//! joints):
//!
//! * clevis pin, load `F` across it: double shear `τ = 2F / (π d²)`,
//!   pressure in the rod's eye `p = F / (d b)` and in the fork `p = F /
//!   (2 d bf)`, bending with the fork's halves as supports at their middles
//!   and the rod's load spread over its width `M = F (b + 2 bf) / 8`,
//!   `σ = 32 M / (π d³)`;
//! * secure pin, torque `T` on a shaft of diameter `D` in a hub of `Dh`:
//!   two shear planes at the shaft's surface `τ = 4T / (π d² D)`; the
//!   pressure rising linearly from the axis in the shaft `p = 6T / (d D²)`
//!   and even across the hub's walls `p = 4T / (d (Dh² − D²))`;
//! * radial pin, one pin: the force at the shaft's surface `F = 2T / D`
//!   (with an axial force `Fa`: `√(F² + Fa²)`), single shear `τ = 4F /
//!   (π d²)`, pressure in the hub `F / (d (Dh − D)/2)` and in the shaft
//!   `F / (d t)` over the depth `t` the pin goes in.
//!
//! The parts: one Revolve of a half section (a clevis pin's head and shank)
//! and, for the clevis pin, a cross hole for its split pin. The head's and
//! the hole's proportions are ours (head Ø1.6 d, 0.35 d high, split-pin hole
//! Ø0.25 d its own diameter and a half from the end), not a standard's.

use std::f64::consts::PI;

use crate::part::{
    AxisRef, ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PartDocument, ProfileRef,
    RevolveFeature, SketchOptions, SketchPlacement,
};
use crate::sketch::Point2;

/// Which pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinKind {
    /// A headed pin through a fork and a rod's eye.
    Clevis,
    /// A cross pin through hub and shaft.
    Secure,
    /// A radial pin through the hub into the shaft.
    Radial,
}

/// A pin joint's sizes and load (mm, N, N·mm, MPa).
#[derive(Clone, Debug, PartialEq)]
pub struct PinJoint {
    /// Which pin.
    pub kind: PinKind,
    /// The pin's diameter.
    pub d: f64,
    /// The pin's length (clevis: under the head).
    pub length: f64,
    /// Clevis: the load across the pin.
    pub force: f64,
    /// Clevis: the rod's eye width; secure / radial: unused.
    pub rod: f64,
    /// Clevis: the width of each half of the fork.
    pub fork: f64,
    /// Secure / radial: the shaft's diameter.
    pub shaft: f64,
    /// Secure / radial: the hub's outside diameter.
    pub hub: f64,
    /// Radial: how deep the pin goes into the shaft.
    pub depth: f64,
    /// Secure / radial: the torque (N·mm).
    pub torque: f64,
    /// Radial: an axial force on the hub (N).
    pub axial: f64,
}

/// One check: name, value, allowed (MPa), the formula with its numbers.
#[derive(Clone, Debug, PartialEq)]
pub struct PinCheck {
    /// The result's name.
    pub name: &'static str,
    /// The value (MPa).
    pub value: f64,
    /// Which allowable it is held to: 0 shear, 1 pressure, 2 bending.
    pub allowed: usize,
    /// The formula with its numbers.
    pub formula: String,
}

impl PinJoint {
    /// Refuses sizes that make no joint.
    pub fn validate(&self) -> Result<(), String> {
        let pos = |v: f64, what: &str| {
            if v > 0.0 && v.is_finite() {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        pos(self.d, "the pin's diameter")?;
        pos(self.length, "the pin's length")?;
        match self.kind {
            PinKind::Clevis => {
                pos(self.rod, "the rod's width")?;
                pos(self.fork, "the fork's width")?;
                if self.length < self.rod + 2.0 * self.fork {
                    return Err(format!(
                        "the pin ({:.1} mm) is shorter than the joint ({:.1} mm)",
                        self.length,
                        self.rod + 2.0 * self.fork
                    ));
                }
            }
            PinKind::Secure | PinKind::Radial => {
                pos(self.shaft, "the shaft's diameter")?;
                if self.hub <= self.shaft {
                    return Err("the hub must be larger than the shaft".into());
                }
                if self.d >= self.shaft * 0.5 {
                    return Err(
                        "the pin is too thick for the shaft (at most half its diameter)".into(),
                    );
                }
                if self.kind == PinKind::Radial {
                    pos(self.depth, "the depth in the shaft")?;
                    if self.depth > self.shaft / 2.0 {
                        return Err("the pin goes past the shaft's axis".into());
                    }
                }
            }
        }
        Ok(())
    }

    /// The force across a radial pin at the shaft's surface (N).
    pub fn radial_force(&self) -> f64 {
        (2.0 * self.torque / self.shaft).hypot(self.axial)
    }

    /// The checks of the joint.
    pub fn checks(&self) -> Vec<PinCheck> {
        let (d, a) = (self.d, PI * self.d * self.d / 4.0);
        let c = |name, value, allowed, formula| PinCheck {
            name,
            value,
            allowed,
            formula,
        };
        match self.kind {
            PinKind::Clevis => {
                let (f, b, bf) = (self.force, self.rod, self.fork);
                let m = f * (b + 2.0 * bf) / 8.0;
                vec![
                    c(
                        "Shear Stress",
                        f / (2.0 * a),
                        0,
                        format!("τ = 2·{f:.0} / (π·{d:.2}²)"),
                    ),
                    c(
                        "Pressure in Rod",
                        f / (d * b),
                        1,
                        format!("p = {f:.0} / ({d:.2}·{b:.2})"),
                    ),
                    c(
                        "Pressure in Fork",
                        f / (2.0 * d * bf),
                        1,
                        format!("p = {f:.0} / (2·{d:.2}·{bf:.2})"),
                    ),
                    c(
                        "Bending Stress",
                        32.0 * m / (PI * d.powi(3)),
                        2,
                        format!("σ = 32·{m:.0} / (π·{d:.2}³), M = F (b + 2 bf) / 8"),
                    ),
                ]
            }
            PinKind::Secure => {
                let (t, s, h) = (self.torque, self.shaft, self.hub);
                vec![
                    c(
                        "Shear Stress",
                        4.0 * t / (PI * d * d * s),
                        0,
                        format!("τ = 4·{t:.0} / (π·{d:.2}²·{s:.2})"),
                    ),
                    c(
                        "Pressure in Shaft",
                        6.0 * t / (d * s * s),
                        1,
                        format!("p = 6·{t:.0} / ({d:.2}·{s:.2}²)"),
                    ),
                    c(
                        "Pressure in Hub",
                        4.0 * t / (d * (h * h - s * s)),
                        1,
                        format!("p = 4·{t:.0} / ({d:.2}·({h:.2}² − {s:.2}²))"),
                    ),
                ]
            }
            PinKind::Radial => {
                let f = self.radial_force();
                let wall = (self.hub - self.shaft) / 2.0;
                vec![
                    c(
                        "Shear Stress",
                        f / a,
                        0,
                        format!("τ = 4·{f:.0} / (π·{d:.2}²)"),
                    ),
                    c(
                        "Pressure in Hub",
                        f / (d * wall),
                        1,
                        format!("p = {f:.0} / ({d:.2}·{wall:.2})"),
                    ),
                    c(
                        "Pressure in Shaft",
                        f / (d * self.depth),
                        1,
                        format!("p = {f:.0} / ({d:.2}·{:.2})", self.depth),
                    ),
                ]
            }
        }
    }

    /// The smallest diameter (a step of 0.5 mm, up to 100) for which every
    /// check holds against `allowed` (shear, pressure, bending), or None.
    pub fn smallest(&self, allowed: [f64; 3]) -> Option<f64> {
        (1..=200).map(|k| f64::from(k) * 0.5).find(|&d| {
            let j = PinJoint { d, ..self.clone() };
            j.checks().iter().all(|c| c.value <= allowed[c.allowed])
        })
    }
}

/// The clevis pin's head (diameter, height) and split-pin hole (diameter,
/// distance of its axis from the end) for a pin of diameter `d`.
pub fn clevis_proportions(d: f64) -> (f64, f64, f64, f64) {
    let dp = (0.25 * d).max(1.0);
    (1.6 * d, 0.35 * d, dp, 1.5 * dp)
}

/// The pin as a part: its axis along Z, from z = 0 (the start plane; a
/// clevis pin's head below it) to z = length; a clevis pin's split-pin hole
/// across it along X.
pub fn pin_part(j: &PinJoint) -> Result<PartDocument, String> {
    j.validate()?;
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts)
        .map_err(|e| e.to_string())?;
    let r = j.d / 2.0;
    let l = j.length;
    // The XZ plane's sketch: x along X, y along Z.
    let pts: Vec<[f64; 2]> = match j.kind {
        PinKind::Clevis => {
            let (dk, k_h, ..) = clevis_proportions(j.d);
            vec![
                [0.0, -k_h],
                [dk / 2.0, -k_h],
                [dk / 2.0, 0.0],
                [r, 0.0],
                [r, l],
                [0.0, l],
            ]
        }
        PinKind::Secure | PinKind::Radial => vec![[0.0, 0.0], [r, 0.0], [r, l], [0.0, l]],
    };
    let sk = &mut part.sketches[k].sketch;
    let ids: Vec<_> = pts
        .iter()
        .map(|p| sk.add_point(Point2::new(p[0], p[1])))
        .collect();
    for i in 0..ids.len() {
        sk.add_line_between(ids[i], ids[(i + 1) % ids.len()])
            .map_err(|e| e.to_string())?;
    }
    let seed = Point2::new(r / 2.0, l / 2.0);
    let regions = part.sketches[k].sketch.regions();
    let reg = regions
        .iter()
        .find(|g| g.contains(seed))
        .ok_or("the pin's section is not closed")?;
    let rev = RevolveFeature::new(vec![ProfileRef::of(reg, seed)], AxisRef::Origin(2));
    part.add_revolve(k, rev).map_err(|e| e.to_string())?;
    if j.kind == PinKind::Clevis {
        let (_, _, dp, e) = clevis_proportions(j.d);
        let h = part
            .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::YZ), &opts)
            .map_err(|e| e.to_string())?;
        let at = Point2::new(0.0, l - e);
        part.sketches[h]
            .sketch
            .add_circle(at, dp / 2.0)
            .map_err(|e| e.to_string())?;
        let regions = part.sketches[h].sketch.regions();
        let reg = regions
            .iter()
            .find(|g| g.contains(at))
            .ok_or("the split pin's hole is not closed")?;
        let mut cut = ExtrudeFeature::new(vec![ProfileRef::of(reg, at)], 2.0 * j.d);
        cut.direction = ExtentDirection::Symmetric;
        cut.operation = Operation::Cut;
        part.add_extrude(h, cut).map_err(|e| e.to_string())?;
    }
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clevis() -> PinJoint {
        PinJoint {
            kind: PinKind::Clevis,
            d: 12.0,
            length: 40.0,
            force: 5000.0,
            rod: 12.0,
            fork: 8.0,
            shaft: 0.0,
            hub: 0.0,
            depth: 0.0,
            torque: 0.0,
            axial: 0.0,
        }
    }

    /// The clevis pin's checks by hand: 5 kN on Ø12, rod 12, fork 2 × 8.
    #[test]
    fn clevis_checks() {
        let c = clevis().checks();
        let v = |n: &str| c.iter().find(|x| x.name == n).map(|x| x.value).unwrap();
        assert!((v("Shear Stress") - 10_000.0 / (PI * 144.0)).abs() < 1e-9);
        assert!((v("Pressure in Rod") - 5000.0 / 144.0).abs() < 1e-9);
        assert!((v("Pressure in Fork") - 5000.0 / 192.0).abs() < 1e-9);
        // M = 5000 (12 + 16) / 8 = 17 500 N·mm.
        assert!((v("Bending Stress") - 32.0 * 17_500.0 / (PI * 1728.0)).abs() < 1e-9);
        // The smallest pin for 80 / 40 / 150 MPa.
        let d = clevis().smallest([80.0, 40.0, 150.0]).unwrap();
        let j = PinJoint { d, ..clevis() };
        assert!(
            j.checks()
                .iter()
                .all(|c| c.value <= [80.0, 40.0, 150.0][c.allowed])
        );
        let j = PinJoint {
            d: d - 0.5,
            ..clevis()
        };
        assert!(
            j.checks()
                .iter()
                .any(|c| c.value > [80.0, 40.0, 150.0][c.allowed])
        );
    }

    /// The secure pin's pressures integrate back to the torque.
    #[test]
    fn secure_pressures_carry_the_torque() {
        let j = PinJoint {
            kind: PinKind::Secure,
            d: 8.0,
            length: 50.0,
            shaft: 30.0,
            hub: 50.0,
            torque: 50_000.0,
            ..clevis()
        };
        let c = j.checks();
        let p_shaft = c[1].value;
        let p_hub = c[2].value;
        // Shaft: p(r) = p·r/(D/2) on both sides → T = 2 ∫ p(r) d r dr.
        let n = 10_000;
        let half = j.shaft / 2.0;
        let t: f64 = (0..n)
            .map(|i| {
                let r = (i as f64 + 0.5) * half / n as f64;
                2.0 * p_shaft * r / half * j.d * r * half / n as f64
            })
            .sum();
        assert!((t - j.torque).abs() < 1e-3 * j.torque, "{t}");
        // Hub: an even pressure over both walls.
        let t: f64 = (0..n)
            .map(|i| {
                let r = half + (i as f64 + 0.5) * (j.hub / 2.0 - half) / n as f64;
                2.0 * p_hub * j.d * r * (j.hub / 2.0 - half) / n as f64
            })
            .sum();
        assert!((t - j.torque).abs() < 1e-3 * j.torque, "{t}");
        // Two shear planes at the surface carry T = 2 τ A D/2.
        let tau = c[0].value;
        assert!((2.0 * tau * PI * 16.0 * 15.0 - j.torque).abs() < 1e-6);
    }

    #[test]
    fn radial_and_parts() {
        let j = PinJoint {
            kind: PinKind::Radial,
            d: 8.0,
            length: 20.0,
            shaft: 30.0,
            hub: 50.0,
            depth: 10.0,
            torque: 20_000.0,
            axial: 0.0,
            ..clevis()
        };
        let f = 2.0 * 20_000.0 / 30.0;
        assert!((j.radial_force() - f).abs() < 1e-9);
        assert!((j.checks()[0].value - 4.0 * f / (PI * 64.0)).abs() < 1e-9);
        // The parts' volumes.
        let t = std::time::Instant::now();
        let vol = |p: &mut PartDocument| {
            p.regenerate().unwrap();
            assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
            p.exact_bodies
                .0
                .first()
                .and_then(|b| b.volume_at(1e-3))
                .unwrap_or(0.0)
        };
        let v = vol(&mut pin_part(&j).unwrap());
        assert!((v - PI * 16.0 * 20.0).abs() < 0.01 * v, "{v}");
        let v = vol(&mut pin_part(&clevis()).unwrap());
        let (dk, k, dp, _) = clevis_proportions(12.0);
        let want = PI * 36.0 * 40.0 + PI * dk * dk / 4.0 * k - dp * dp * PI / 4.0 * 12.0;
        assert!((v - want).abs() < 0.01 * want, "{v} vs {want}");
        eprintln!("pins built in {} ms", t.elapsed().as_millis());
        // A pin shorter than the joint is refused.
        assert!(
            pin_part(&PinJoint {
                length: 20.0,
                ..clevis()
            })
            .is_err()
        );
    }
}
