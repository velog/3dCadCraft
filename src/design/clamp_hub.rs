//! Hubs clamped onto a shaft by bolts (spec 6.2-mechanical-calculators
//! §3.2): the separated (split) hub, two halves drawn together, and the
//! slotted hub, one piece with a slot closed by the bolts. Calculators only;
//! GUI-free.
//!
//! No free source in our list gives these joints' formulas (Kimball and Barr,
//! 1909, show the clamp coupling, Fig. 108 p. 303, without numbers),
//! so they are derived here from statics, as the welds are:
//!
//! - The bolts draw the hub onto the shaft with the clamping force `W`: the
//!   separated hub `W = z Fb` (every bolt pulls the halves together); the
//!   slotted hub hinges at the side opposite its slot, so a bolt at `c` from
//!   the axis acts through the lever `(c + e) / e` with `e = Dh / 2`:
//!   `W = z Fb (c + e) / e`.
//! - The pressure on the shaft is taken uniform over the bore: its projection
//!   balances W, `p d L = W`, and friction over the whole bore carries
//!   `T = μ p π d L · d / 2 = μ π W d / 2` and `Fa = μ π W` (the same friction
//!   law as the press fit of `design::hub`).
//! - A bolt's force is a share of its yield over the thread's core section
//!   `A3 = π/4 (d − 1.2269 P)²` (the 60° thread's basic profile).
//!
//! The force spent bending a slotted hub closed is left out (a fit with
//! clearance needs part of the bolt force for it).
//!
//! Units: mm, N, N·mm, MPa.

use std::f64::consts::PI;

/// Separated or slotted hub.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum HubKind {
    /// Two halves drawn together.
    #[default]
    Separated,
    /// One piece with a slot.
    Slotted,
}

/// What the calculation designs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mode {
    /// The shortest hub the pressure allows.
    HubLength,
    /// The smallest shaft the friction allows.
    ShaftDiameter,
    /// The joint as typed.
    #[default]
    Check,
}

/// A clamped hub.
#[derive(Clone, Debug, PartialEq)]
pub struct ClampHub {
    /// Separated or slotted.
    pub kind: HubKind,
    /// Design or check.
    pub mode: Mode,
    /// Torque to carry, N·mm.
    pub torque: f64,
    /// Axial force to carry, N.
    pub axial: f64,
    /// Required safety against slipping.
    pub safety: f64,
    /// Shaft diameter d, mm.
    pub d: f64,
    /// Hub length L, mm.
    pub length: f64,
    /// Hub outside diameter Dh, mm.
    pub dh: f64,
    /// Slotted hub: the bolts' distance from the shaft axis c, mm.
    pub bolt_distance: f64,
    /// Friction factor μ.
    pub friction: f64,
    /// Allowed pressure in the bore, MPa.
    pub allowed_pressure: f64,
    /// Number of bolts z.
    pub bolts: f64,
    /// Bolt thread diameter, mm.
    pub bolt_d: f64,
    /// Bolt pitch, mm.
    pub pitch: f64,
    /// Bolt yield strength, MPa.
    pub bolt_yield: f64,
    /// Bolt preload, per cent of the yield.
    pub preload: f64,
}

impl Default for ClampHub {
    fn default() -> Self {
        ClampHub {
            kind: HubKind::Separated,
            mode: Mode::Check,
            torque: 300_000.0,
            axial: 0.0,
            safety: 1.5,
            d: 40.0,
            length: 60.0,
            dh: 90.0,
            bolt_distance: 32.0,
            friction: 0.15,
            allowed_pressure: 60.0,
            bolts: 4.0,
            bolt_d: 10.0,
            pitch: 1.5,
            bolt_yield: 640.0,
            preload: 60.0,
        }
    }
}

/// What a clamped hub gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Clamped {
    /// One bolt's preload Fb, N.
    pub bolt_force: f64,
    /// Core section A3, mm².
    pub core: f64,
    /// Clamping force on the shaft W, N.
    pub clamping: f64,
    /// Shaft diameter used, mm.
    pub d: f64,
    /// Hub length used, mm.
    pub length: f64,
    /// Pressure in the bore, MPa.
    pub pressure: f64,
    /// Torque the friction carries, N·mm.
    pub torque_capacity: f64,
    /// Axial force the friction carries, N.
    pub axial_capacity: f64,
    /// Safety against slipping (capacity over load, combined).
    pub slip_safety: f64,
    /// The shortest hub the allowed pressure takes, mm.
    pub min_length: f64,
    /// The smallest shaft the friction allows at the safety, mm.
    pub min_d: f64,
}

impl ClampHub {
    /// A bolt's core section A3, mm².
    pub fn core(&self) -> f64 {
        let d3 = self.bolt_d - 1.2269 * self.pitch;
        PI / 4.0 * d3 * d3
    }

    /// The clamping force W of the bolts, N.
    pub fn clamping(&self) -> f64 {
        let fb = self.preload / 100.0 * self.bolt_yield * self.core();
        let lever = match self.kind {
            HubKind::Separated => 1.0,
            HubKind::Slotted => {
                let e = self.dh / 2.0;
                (self.bolt_distance + e) / e
            }
        };
        self.bolts * fb * lever
    }

    fn validate(&self) -> Result<(), String> {
        for (v, what) in [
            (self.d, "the shaft diameter"),
            (self.length, "the hub length"),
            (self.friction, "the friction factor"),
            (self.allowed_pressure, "the allowed pressure"),
            (self.bolts, "the number of bolts"),
            (self.bolt_d, "the bolt diameter"),
            (self.pitch, "the pitch"),
            (self.bolt_yield, "the bolt's yield strength"),
            (self.preload, "the preload"),
            (self.safety, "the safety factor"),
        ] {
            if !(v.is_finite() && v > 0.0) {
                return Err(format!("{what} must be positive"));
            }
        }
        if self.dh <= self.d {
            return Err("the hub must be wider than the shaft".into());
        }
        if self.bolt_d <= 1.2269 * self.pitch {
            return Err("the pitch is too coarse for the bolt".into());
        }
        if self.kind == HubKind::Slotted && self.bolt_distance <= self.d / 2.0 {
            return Err("the bolts must sit outside the bore".into());
        }
        Ok(())
    }

    /// The joint calculated.
    pub fn calculate(&self) -> Result<Clamped, String> {
        self.validate()?;
        let w = self.clamping();
        let core = self.core();
        let fb = self.preload / 100.0 * self.bolt_yield * core;
        let friction = self.friction * PI * w;
        // Smallest shaft: μπW ≥ nS √((2T/d)² + Fa²).
        let left = (friction / self.safety).powi(2) - self.axial.powi(2);
        let min_d = if left > 0.0 {
            2.0 * self.torque / left.sqrt()
        } else {
            f64::INFINITY
        };
        let d = match self.mode {
            Mode::ShaftDiameter => min_d,
            _ => self.d,
        };
        if !d.is_finite() {
            return Err("the clamping force cannot carry the axial force at this safety".into());
        }
        let min_length = w / (d * self.allowed_pressure);
        let length = match self.mode {
            Mode::HubLength | Mode::ShaftDiameter => min_length,
            Mode::Check => self.length,
        };
        let pressure = w / (d * length);
        let torque_capacity = friction * d / 2.0;
        let load = ((2.0 * self.torque / d).powi(2) + self.axial.powi(2)).sqrt();
        Ok(Clamped {
            bolt_force: fb,
            core,
            clamping: w,
            d,
            length,
            pressure,
            torque_capacity,
            axial_capacity: friction,
            slip_safety: if load > 0.0 {
                friction / load
            } else {
                f64::INFINITY
            },
            min_length,
            min_d,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// T = μ π W d / 2 and p = W / (d L), W = z Fb.
    #[test]
    fn separated_hub() {
        let h = ClampHub::default();
        let r = h.calculate().unwrap();
        let a3 = PI / 4.0 * (10.0f64 - 1.2269 * 1.5).powi(2);
        assert!((r.core - a3).abs() < 1e-9);
        let w = 4.0 * 0.6 * 640.0 * a3;
        assert!((r.clamping - w).abs() < 1e-6);
        assert!((r.torque_capacity - 0.15 * PI * w * 20.0).abs() < 1e-6);
        assert!((r.pressure - w / (40.0 * 60.0)).abs() < 1e-9);
        assert!((r.slip_safety - r.torque_capacity / 300_000.0).abs() < 1e-9);
    }

    /// The slotted hub's lever multiplies the bolts' force.
    #[test]
    fn slotted_lever() {
        let s = ClampHub {
            kind: HubKind::Slotted,
            bolts: 2.0,
            ..ClampHub::default()
        };
        let base = ClampHub {
            bolts: 2.0,
            ..ClampHub::default()
        };
        let ratio = s.clamping() / base.clamping();
        assert!((ratio - (32.0 + 45.0) / 45.0).abs() < 1e-12);
    }

    /// The designs meet their limits exactly.
    #[test]
    fn designs() {
        let h = ClampHub {
            mode: Mode::HubLength,
            ..ClampHub::default()
        };
        let r = h.calculate().unwrap();
        assert!((r.pressure - 60.0).abs() < 1e-9);
        let s = ClampHub {
            mode: Mode::ShaftDiameter,
            torque: 400_000.0,
            axial: 2000.0,
            ..ClampHub::default()
        };
        let r = s.calculate().unwrap();
        assert!((r.slip_safety - 1.5).abs() < 1e-9);
        assert!(
            ClampHub {
                dh: 30.0,
                ..ClampHub::default()
            }
            .calculate()
            .is_err()
        );
    }
}
