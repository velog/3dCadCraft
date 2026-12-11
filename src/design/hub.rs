//! Shaft–hub joints held by friction (spec 6.2-calculators §2): the
//! cylindrical press (interference) fit and the cone joint. Calculators
//! only: they check a joint and propose a fit, nothing is modelled.
//!
//! **Press fit.** The shaft and the hub are thick cylinders (Lamé): an
//! interference δ on the diameter d gives the contact pressure
//! `p = δ / K`, `K = d [ (1/Eh)((Dh² + d²)/(Dh² − d²) + νh) + (1/Es)((d² +
//! di²)/(d² − di²) − νs) ]` (the hub's bore grows, the shaft shrinks; Kimball
//! and Barr, *Elements of Machine Design*, 1909, §74 after Merriman, who take
//! ν = 1/3 into their factors α and β). The pressure carries the torque and
//! the axial force by friction over the joint's surface, `T = μ p π d² l / 2`,
//! `F = μ p π d l` (statics; Kimball and Barr §75 warn that μ is the
//! uncertain number). The largest interference keeps both parts elastic by
//! the distortion-energy criterion at the hub's bore and the shaft's (NASA
//! RP-1123's combination of stresses); Inventor states the same rule (HMH).
//! The roughness the press smooths away (Smoothing) is added to the
//! interference the pressure needs. Heating the hub (or cooling the shaft)
//! for assembly: `Δt = (δmax + clearance) / (α d)` (Machinery's Handbook,
//! 1924, "Temperatures for Shrinkage Fits", p. 986).
//!
//! **Cone joint.** A hub pushed onto a cone of half angle `α/2` by an axial
//! force `Fa`: the normal force `N = Fa / (sin(α/2) + μ cos(α/2))` (the
//! friction opposing the push), the torque it carries `T = μ N dm / 2` —
//! Machinery's Handbook 1924's cone-clutch formula for engagement without
//! slip (p. 556) — and the pressure `p = N cos(α/2) / (π dm l)` on the
//! cone's surface. With `tan(α/2) < μ` the hub stays when the force is
//! taken away (self-locking).
//!
//! Units: mm, N, N·mm, MPa, °C, 1/°C in the structs.

use std::f64::consts::PI;

/// One part's material.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// Modulus of elasticity E, MPa.
    pub e: f64,
    /// Poisson's ratio ν.
    pub nu: f64,
    /// Yield strength Sy, MPa.
    pub yield_strength: f64,
    /// Thermal expansion α, 1/°C.
    pub alpha: f64,
}

impl Material {
    /// A structural steel (E 210 GPa, ν 0.3, Sy 355 MPa, α 11.5e-6).
    pub const STEEL: Material = Material {
        e: 210_000.0,
        nu: 0.3,
        yield_strength: 355.0,
        alpha: 11.5e-6,
    };
}

/// What the press fit is designed for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FitInput {
    /// The interference comes from a hole and a shaft tolerance (ISO 286).
    #[default]
    Fit,
    /// The smallest and largest interference are typed.
    Interference,
}

/// A cylindrical press fit.
#[derive(Clone, Debug, PartialEq)]
pub struct PressFit {
    /// Joint (shaft) diameter d, mm.
    pub d: f64,
    /// Shaft bore di (0: solid), mm.
    pub di: f64,
    /// Hub outside diameter Dh, mm.
    pub dh: f64,
    /// Joint length l, mm.
    pub length: f64,
    /// Torque to carry T, N·mm.
    pub torque: f64,
    /// Axial force to carry Fa, N.
    pub axial: f64,
    /// Safety against slip.
    pub safety: f64,
    /// Friction factor of the assembled joint μ.
    pub friction: f64,
    /// Friction factor while pressing μp.
    pub press_friction: f64,
    /// Interference lost to the smoothing of the surfaces (on the
    /// diameter), mm.
    pub smoothing: f64,
    /// Hub material.
    pub hub: Material,
    /// Shaft material.
    pub shaft: Material,
    /// Where the interference comes from.
    pub input: FitInput,
    /// Hole tolerance ("H7").
    pub hole: String,
    /// Shaft tolerance ("s6").
    pub shaft_tol: String,
    /// Typed: smallest interference, mm.
    pub min_interference: f64,
    /// Typed: largest interference, mm.
    pub max_interference: f64,
    /// Room temperature, °C.
    pub room: f64,
    /// Clearance wanted at assembly (on the diameter), mm.
    pub clearance: f64,
}

impl Default for PressFit {
    fn default() -> Self {
        PressFit {
            d: 50.0,
            di: 0.0,
            dh: 90.0,
            length: 50.0,
            torque: 500_000.0,
            axial: 0.0,
            safety: 1.5,
            friction: 0.12,
            press_friction: 0.08,
            smoothing: 0.008,
            hub: Material::STEEL,
            shaft: Material::STEEL,
            input: FitInput::Fit,
            hole: "H7".into(),
            shaft_tol: "u6".into(),
            min_interference: 0.03,
            max_interference: 0.07,
            room: 20.0,
            clearance: 0.02,
        }
    }
}

/// The hole-basis interference fits a press fit chooses among, loosest
/// first (ISO 286 codes our tables have).
pub const FITS: [(&str, &str); 6] = [
    ("H7", "n6"),
    ("H7", "p6"),
    ("H7", "r6"),
    ("H7", "s6"),
    ("H7", "t6"),
    ("H7", "u6"),
];

/// A press fit's results.
#[derive(Clone, Debug, PartialEq)]
pub struct PressResult {
    /// Compliance K: interference per unit pressure, mm/MPa.
    pub k: f64,
    /// Pressure the loads need p_min (with the safety), MPa.
    pub p_needed: f64,
    /// Largest pressure both parts take elastically, MPa.
    pub p_allowed: f64,
    /// Smallest interference the loads need, mm (with the smoothing).
    pub needed: f64,
    /// Largest interference the parts take, mm (with the smoothing).
    pub allowed: f64,
    /// The fit's interference range, mm (min, max).
    pub range: (f64, f64),
    /// Pressure at the smallest and the largest interference, MPa.
    pub pressure: (f64, f64),
    /// Torque the smallest interference carries, N·mm.
    pub torque_capacity: f64,
    /// Axial force the smallest interference carries, N.
    pub axial_capacity: f64,
    /// Force to press the parts together at the largest interference, N.
    pub press_force: f64,
    /// The hub's reduced stress at its bore at the largest interference, MPa.
    pub hub_stress: f64,
    /// The shaft's reduced stress (at its bore, or its surface if solid), MPa.
    pub shaft_stress: f64,
    /// Temperature to heat the hub to (the shaft at room temperature), °C.
    pub hub_temperature: f64,
    /// Temperature to cool the shaft to (the hub at room temperature), °C.
    pub shaft_temperature: f64,
    /// A standard fit that meets both limits, if any.
    pub suggested: Option<(&'static str, &'static str)>,
}

impl PressFit {
    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        if !(self.d > 0.0 && self.length > 0.0) {
            return Err("the diameter and the length must be positive".into());
        }
        if !positive(self.dh - self.d) {
            return Err("the hub's outside diameter must exceed the joint's".into());
        }
        if !(self.di >= 0.0 && self.di < self.d) {
            return Err("the shaft's bore must be smaller than the shaft".into());
        }
        if !(self.friction > 0.0 && self.safety > 0.0) {
            return Err("the friction factor and the safety must be positive".into());
        }
        for (m, what) in [(&self.hub, "hub"), (&self.shaft, "shaft")] {
            if !(m.e > 0.0 && m.yield_strength > 0.0 && m.nu >= 0.0 && m.nu < 0.5) {
                return Err(format!(
                    "the {what}'s material needs E, Sy > 0 and 0 ≤ ν < 0.5"
                ));
            }
        }
        Ok(())
    }

    /// The hub's ratio (Dh² + d²)/(Dh² − d²) and the shaft's (d² + di²)/(d² − di²).
    fn ratios(&self) -> (f64, f64) {
        let (d2, h2, i2) = (self.d * self.d, self.dh * self.dh, self.di * self.di);
        ((h2 + d2) / (h2 - d2), (d2 + i2) / (d2 - i2))
    }

    /// Interference on the diameter per unit pressure (Lamé).
    pub fn compliance(&self) -> f64 {
        let (ch, cs) = self.ratios();
        self.d * ((ch + self.hub.nu) / self.hub.e + (cs - self.shaft.nu) / self.shaft.e)
    }

    /// The reduced stresses (hub at its bore, shaft at its bore or surface)
    /// per unit pressure: hub `σθ = p (Dh² + d²)/(Dh² − d²)`, `σr = −p`; a
    /// hollow shaft's bore `σθ = −2p d²/(d² − di²)`, a solid shaft `σθ = σr
    /// = −p`; `σ = √(σθ² − σθ σr + σr²)`.
    pub fn stress_per_pressure(&self) -> (f64, f64) {
        let (ch, _) = self.ratios();
        let vm = |a: f64, b: f64| (a * a - a * b + b * b).sqrt();
        let hub = vm(ch, -1.0);
        let shaft = if self.di > 0.0 {
            2.0 * self.d * self.d / (self.d * self.d - self.di * self.di)
        } else {
            1.0
        };
        (hub, shaft)
    }

    /// The interference range of the chosen fit, mm.
    pub fn range(&self) -> Result<(f64, f64), String> {
        match self.input {
            FitInput::Interference => {
                if self.max_interference < self.min_interference {
                    return Err("the largest interference is smaller than the smallest".into());
                }
                Ok((self.min_interference, self.max_interference))
            }
            FitInput::Fit => fit_range(&self.hole, &self.shaft_tol, self.d),
        }
    }

    /// The whole calculation.
    pub fn calculate(&self) -> Result<PressResult, String> {
        self.validate()?;
        let k = self.compliance();
        let area = PI * self.d * self.length;
        let load = (2.0 * self.torque / self.d).hypot(self.axial);
        let p_needed = self.safety * load / (self.friction * area);
        let (sh, ss) = self.stress_per_pressure();
        let p_allowed = (self.hub.yield_strength / sh).min(self.shaft.yield_strength / ss);
        let range = self.range()?;
        let p_at = |delta: f64| ((delta - self.smoothing) / k).max(0.0);
        let pressure = (p_at(range.0), p_at(range.1));
        let suggested = FITS.iter().copied().find(|(h, s)| {
            fit_range(h, s, self.d)
                .is_ok_and(|(lo, hi)| p_at(lo) >= p_needed && p_at(hi) <= p_allowed)
        });
        let expand = range.1 + self.clearance;
        Ok(PressResult {
            k,
            p_needed,
            p_allowed,
            needed: p_needed * k + self.smoothing,
            allowed: p_allowed * k + self.smoothing,
            range,
            pressure,
            torque_capacity: self.friction * pressure.0 * area * self.d / 2.0,
            axial_capacity: self.friction * pressure.0 * area,
            press_force: self.press_friction * pressure.1 * area,
            hub_stress: sh * pressure.1,
            shaft_stress: ss * pressure.1,
            hub_temperature: self.room + expand / (self.hub.alpha * self.d),
            shaft_temperature: self.room - expand / (self.shaft.alpha * self.d),
            suggested,
        })
    }
}

/// The interference range (min, max) of hole `hole` on shaft `shaft` at
/// diameter `d` (ISO 286, `drawing::fits`): max = es − EI, min = ei − ES.
pub fn fit_range(hole: &str, shaft: &str, d: f64) -> Result<(f64, f64), String> {
    let (es_h, ei_h) = crate::drawing::fits::deviations(hole, d)
        .ok_or_else(|| format!("no ISO 286 values for {hole} at Ø{d}"))?;
    let (es_s, ei_s) = crate::drawing::fits::deviations(shaft, d)
        .ok_or_else(|| format!("no ISO 286 values for {shaft} at Ø{d}"))?;
    Ok((ei_s - es_h, es_s - ei_h))
}

/// Heating (or cooling) for assembly: the temperature change that opens
/// `expand` on diameter `d` at expansion `alpha` (MH 1924 p. 986).
pub fn temperature_change(expand: f64, d: f64, alpha: f64) -> f64 {
    expand / (alpha * d)
}

// ---- cone joint ------------------------------------------------------------

/// How the cone's size is given.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ConeSize {
    /// Large diameter D, length l and taper ratio C = (D − d)/l.
    #[default]
    Taper,
    /// Large diameter D, length l and half angle α/2.
    Angle,
}

/// A cone joint.
#[derive(Clone, Debug, PartialEq)]
pub struct ConeJoint {
    /// How the cone is given.
    pub size: ConeSize,
    /// Large diameter D, mm.
    pub d_large: f64,
    /// Joint length l, mm.
    pub length: f64,
    /// Taper ratio C as 1 : x (x given), e.g. 10 for 1:10.
    pub taper: f64,
    /// Half angle α/2, degrees.
    pub half_angle: f64,
    /// Hub outside diameter Dh, mm.
    pub dh: f64,
    /// Torque to carry T, N·mm.
    pub torque: f64,
    /// Axial force pushing the hub on Fa, N (0: the result says what is needed).
    pub axial: f64,
    /// Friction factor μ.
    pub friction: f64,
    /// Safety against slip.
    pub safety: f64,
    /// Allowed pressure of the hub, MPa.
    pub allowed_pressure: f64,
}

impl Default for ConeJoint {
    fn default() -> Self {
        ConeJoint {
            size: ConeSize::Taper,
            d_large: 40.0,
            length: 50.0,
            taper: 10.0,
            half_angle: 2.862,
            dh: 70.0,
            torque: 200_000.0,
            axial: 30_000.0,
            friction: 0.12,
            safety: 1.5,
            allowed_pressure: 90.0,
        }
    }
}

/// A cone joint's results.
#[derive(Clone, Debug, PartialEq)]
pub struct ConeResult {
    /// Half angle α/2, rad.
    pub half_angle: f64,
    /// Small diameter, mm.
    pub d_small: f64,
    /// Mean diameter dm, mm.
    pub dm: f64,
    /// Axial force needed for the torque (with the safety), N.
    pub axial_needed: f64,
    /// Torque the given axial force carries, N·mm.
    pub torque_capacity: f64,
    /// Contact pressure under the given force, MPa.
    pub pressure: f64,
    /// The hub's reduced stress at its bore (thick cylinder at dm), MPa.
    pub hub_stress: f64,
    /// Whether the hub stays when the force goes (tan(α/2) < μ).
    pub self_locking: bool,
    /// Force to pull the hub off once the axial force is gone, N (≤ 0: it
    /// comes off by itself).
    pub release_force: f64,
}

impl ConeJoint {
    /// The half angle, radians.
    pub fn half_angle(&self) -> f64 {
        match self.size {
            ConeSize::Taper => (1.0 / (2.0 * self.taper)).atan(),
            ConeSize::Angle => self.half_angle.to_radians(),
        }
    }

    /// The whole calculation.
    pub fn calculate(&self) -> Result<ConeResult, String> {
        if !(self.d_large > 0.0 && self.length > 0.0) {
            return Err("the diameter and the length must be positive".into());
        }
        if self.size == ConeSize::Taper && !positive(self.taper) {
            return Err("the taper ratio 1 : x needs x > 0".into());
        }
        let a = self.half_angle();
        if !(a > 0.0 && a < PI / 4.0) {
            return Err("the half angle must lie in (0°, 45°)".into());
        }
        if !(self.friction > 0.0 && self.safety > 0.0) {
            return Err("the friction factor and the safety must be positive".into());
        }
        let d_small = self.d_large - 2.0 * self.length * a.tan();
        if d_small <= 0.0 {
            return Err("the cone runs to a point within its length".into());
        }
        if !positive(self.dh - self.d_large) {
            return Err("the hub's outside diameter must exceed the cone's".into());
        }
        let dm = (self.d_large + d_small) / 2.0;
        let (s, c, mu) = (a.sin(), a.cos(), self.friction);
        let per_axial = mu / (s + mu * c) * dm / 2.0; // torque per unit Fa
        let n = self.axial / (s + mu * c);
        let pressure = n * c / (PI * dm * self.length);
        let k = (self.dh * self.dh + dm * dm) / (self.dh * self.dh - dm * dm);
        Ok(ConeResult {
            half_angle: a,
            d_small,
            dm,
            axial_needed: self.safety * self.torque / per_axial,
            torque_capacity: per_axial * self.axial,
            pressure,
            hub_stress: pressure * (k * k + k + 1.0).sqrt(),
            self_locking: a.tan() < mu,
            // Pulling off: friction now opposes the pull, the wedge helps.
            release_force: n * (mu * c - s),
        })
    }
}

/// `x > 0`, false for NaN (so `!positive(x)` refuses NaN too).
fn positive(x: f64) -> bool {
    x > 0.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1e-12)
    }

    /// Kimball and Barr §74's example (after Merriman): a hollow steel shaft
    /// 10 in outside, 2 in inside, in a crank hub 18 in outside, E = 30e6 psi
    /// and ν = 1/3 (built into their factors); an interference of 2 × 0.0044
    /// in gives a pressure of about 8 900 psi and 18 500 psi in compression
    /// at the shaft's bore.
    #[test]
    fn kimball_barr_crank() {
        let steel = Material {
            e: 30.0e6,
            nu: 1.0 / 3.0,
            yield_strength: 1.0e9,
            alpha: 6.5e-6,
        };
        let f = PressFit {
            d: 10.0,
            di: 2.0,
            dh: 18.0,
            hub: steel,
            shaft: steel,
            ..PressFit::default()
        };
        let p = 0.0088 / f.compliance();
        assert!(close(p, 8_900.0, 0.01), "{p}");
        let (_, shaft) = f.stress_per_pressure();
        assert!(close(shaft * p, 18_500.0, 0.01), "{}", shaft * p);
    }

    /// Machinery's Handbook 1924 p. 986: a steel hub (α = 6.5e-6 /°F) to be
    /// opened 0.005 in per inch (0.001 shrinkage + clearance) is heated
    /// 769 °F above the room.
    #[test]
    fn machinerys_heating() {
        assert!(close(
            temperature_change(0.005, 1.0, 0.0000065),
            769.0,
            0.001
        ));
    }

    /// The defaults hold: H7/u6 on Ø50 gives 0.045 … 0.086 mm (ISO 286),
    /// the torque is carried and the hub stays elastic; a fit is proposed.
    #[test]
    fn default_press_fit() {
        let r = PressFit::default().calculate().unwrap();
        assert!(
            close(r.range.0, 0.045, 1e-9) && close(r.range.1, 0.086, 1e-9),
            "{:?}",
            r.range
        );
        assert!(
            r.torque_capacity >= 500_000.0 * 1.5,
            "{}",
            r.torque_capacity
        );
        assert!(r.hub_stress < 355.0);
        assert!(r.suggested.is_some());
        assert!(r.hub_temperature > 20.0 && r.shaft_temperature < 20.0);
    }

    /// Same materials, solid shaft: K = 2 d Dh² / (E (Dh² − d²)) (ν cancels).
    #[test]
    fn solid_shaft_compliance() {
        let f = PressFit::default();
        let (d, h) = (50.0f64, 90.0f64);
        let k = 2.0 * d * h * h / (210_000.0 * (h * h - d * d));
        assert!(close(f.compliance(), k, 1e-12));
    }

    /// Machinery's Handbook 1924's cone-clutch formula worked by hand:
    /// 1000 lb of spring force on a 12.5° cone, f = 0.2, mean radius 6 in:
    /// F = 0.2 · 1000 / (sin 12.5° + 0.2 cos 12.5°) = 485.8 lb at the radius.
    #[test]
    fn cone_clutch_capacity() {
        let c = ConeJoint {
            size: ConeSize::Angle,
            half_angle: 12.5,
            d_large: 12.0 + 2.0 * 0.5 * 12.5f64.to_radians().tan(),
            length: 1.0,
            dh: 40.0,
            axial: 1000.0,
            friction: 0.2,
            ..ConeJoint::default()
        };
        let r = c.calculate().unwrap();
        assert!(close(r.dm, 12.0, 1e-12));
        assert!(
            close(r.torque_capacity / 6.0, 485.8, 0.001),
            "{}",
            r.torque_capacity / 6.0
        );
        assert!(!r.self_locking);
    }

    /// A 1:10 taper is self-locking with μ 0.12 and needs a pull to release.
    #[test]
    fn taper_self_locks() {
        let r = ConeJoint::default().calculate().unwrap();
        assert!(r.self_locking && r.release_force > 0.0);
        assert!(close(r.half_angle.tan(), 0.05, 1e-12));
    }
}
