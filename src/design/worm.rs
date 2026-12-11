//! Worm gearing (spec 6.2-design-calculators §3.4d): a cylindrical worm and
//! its worm gear (wheel) on crossed shafts at a right angle.
//!
//! Sources: the geometry and the efficiency of the worm as a screw,
//! η = tan γ / tan(γ + ρ') with tan ρ' = μ / cos αn (and back-driving
//! tan(γ − ρ') / tan γ, self-locking when γ ≤ ρ'), are those of Kimball and
//! Barr, *Elements of Machine Design* (1909), worm gearing and screws. The
//! wheel's teeth are checked in bending by eq. 53 of J. J. Coy, D. P.
//! Townsend, E. V. Zaretsky, *Gearing*, NASA RP-1152 (1985), on the wheel
//! meshing with the worm's axial section — a rack (`rack::RACK_TEETH`). Wear
//! and heat (the usual limits of a worm drive) are not checked: no free
//! source gives their factors. Lengths in mm, angles in radians, N, N·mm.

use std::f64::consts::PI;

use super::gear::{self, GearPair, Geometry};
use super::rack::RACK_TEETH;

/// A worm and its wheel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WormPair {
    /// Axial module of the worm = transverse module of the wheel, mm.
    pub module: f64,
    /// Starts (threads) of the worm z1.
    pub starts: u32,
    /// Teeth of the wheel z2.
    pub teeth: u32,
    /// Diameter factor q = d1 / m.
    pub diameter_factor: f64,
    /// Axial pressure angle of the worm.
    pub pressure_angle: f64,
    /// Face width of the wheel, mm.
    pub face: f64,
    /// Length of the worm's thread, mm.
    pub length: f64,
    /// Coefficient of friction μ between worm and wheel.
    pub friction: f64,
    /// A right-hand worm (else left-hand).
    pub right_hand: bool,
}

impl Default for WormPair {
    fn default() -> WormPair {
        WormPair {
            module: 3.0,
            starts: 1,
            teeth: 30,
            diameter_factor: 10.0,
            pressure_angle: 20f64.to_radians(),
            face: 24.0,
            length: 0.0,
            friction: 0.05,
            right_hand: true,
        }
    }
}

/// The pair's geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct WormGeometry {
    /// Pitch diameters: worm d1 = q m, wheel d2 = z2 m.
    pub pitch: [f64; 2],
    /// Tip diameters d + 2 m.
    pub tip: [f64; 2],
    /// Root diameters d − 2.5 m.
    pub root: [f64; 2],
    /// Centre distance (d1 + d2) / 2.
    pub center_distance: f64,
    /// Axial pitch px = π m.
    pub axial_pitch: f64,
    /// Lead z1 · px.
    pub lead: f64,
    /// Lead angle γ, tan γ = z1 / q.
    pub lead_angle: f64,
    /// Normal pressure angle, tan αn = tan αx cos γ.
    pub normal_pressure_angle: f64,
    /// Friction angle ρ', tan ρ' = μ / cos αn.
    pub friction_angle: f64,
    /// Gear ratio z2 / z1.
    pub ratio: f64,
    /// Efficiency with the worm driving.
    pub efficiency: f64,
    /// Efficiency with the wheel driving (≤ 0: self-locking).
    pub back_efficiency: f64,
    /// Length of the worm's thread used (given, else the usual (11 + 0.06 z2) m
    /// rounded up to an odd number of axial pitches, so the middle is a space).
    pub length: f64,
    /// The wheel against the worm's axial section (a rack), for J.
    pub wheel_pair: GearPair,
    /// Its geometry.
    pub wheel_geometry: Geometry,
    /// Self-locking, a short worm, interference.
    pub warnings: Vec<String>,
}

/// Efficiency of a screw of lead angle `g` and friction angle `rho`, driving.
pub fn efficiency(g: f64, rho: f64) -> f64 {
    g.tan() / (g + rho).tan()
}

/// Efficiency driven from the wheel (negative: it does not turn the worm).
pub fn back_efficiency(g: f64, rho: f64) -> f64 {
    (g - rho).tan() / g.tan()
}

impl WormPair {
    /// The geometry, or why the pair cannot exist.
    pub fn geometry(&self) -> Result<WormGeometry, String> {
        let m = self.module;
        if m.is_nan() || m <= 0.0 {
            return Err("the module must be positive".into());
        }
        if !(1..=8).contains(&self.starts) {
            return Err("the worm needs 1 to 8 starts".into());
        }
        if self.teeth < 10 {
            return Err("the worm gear needs at least 10 teeth".into());
        }
        let q = self.diameter_factor;
        if q.is_nan() || q < 4.0 {
            return Err("the diameter factor q must be at least 4".into());
        }
        if self.face.is_nan() || self.face <= 0.0 {
            return Err("the face width must be positive".into());
        }
        if self.friction.is_nan() || self.friction < 0.0 {
            return Err("the friction coefficient cannot be negative".into());
        }
        let (z1, z2) = (f64::from(self.starts), f64::from(self.teeth));
        let pitch = [q * m, z2 * m];
        let tip = pitch.map(|d| d + 2.0 * m);
        let root = pitch.map(|d| d - 2.5 * m);
        if root[0] <= 0.0 {
            return Err("the worm's root diameter is not positive (raise q)".into());
        }
        let px = PI * m;
        let lead = z1 * px;
        let g = (z1 / q).atan();
        let an = (self.pressure_angle.tan() * g.cos()).atan();
        let rho = (self.friction / an.cos()).atan();
        let mut warnings = Vec::new();
        let back = back_efficiency(g, rho);
        if back <= 0.0 {
            warnings.push(format!(
                "self-locking: the lead angle {:.2}° is below the friction angle {:.2}°; the gear cannot turn the worm",
                g.to_degrees(),
                rho.to_degrees()
            ));
        }
        let usual = (11.0 + 0.06 * z2) * m;
        let length = if self.length > 0.0 {
            if self.length < usual - 1e-9 {
                warnings.push(format!(
                    "the worm is shorter than the usual (11 + 0.06·z2)·m = {usual:.1} mm"
                ));
            }
            self.length
        } else {
            let n = (usual / px).ceil() as i64;
            (if n % 2 == 0 { n + 1 } else { n }) as f64 * px
        };
        let wheel_pair = GearPair {
            module: m,
            pressure_angle: self.pressure_angle,
            teeth: [self.teeth, RACK_TEETH],
            face: [self.face, self.face],
            ..GearPair::default()
        };
        let wheel_geometry = wheel_pair.geometry()?;
        warnings.extend(wheel_geometry.warnings.iter().cloned());
        if self.face > pitch[0] + 1e-9 {
            warnings.push(format!(
                "the wheel is wider than the worm's pitch diameter ({:.1} mm): its corners cannot touch the worm",
                pitch[0]
            ));
        }
        Ok(WormGeometry {
            pitch,
            tip,
            root,
            center_distance: (pitch[0] + pitch[1]) / 2.0,
            axial_pitch: px,
            lead,
            lead_angle: g,
            normal_pressure_angle: an,
            friction_angle: rho,
            ratio: z2 / z1,
            efficiency: efficiency(g, rho),
            back_efficiency: back,
            length,
            wheel_pair,
            wheel_geometry,
            warnings,
        })
    }
}

/// The loads of torque `t1` (N·mm) on the worm: the wheel's torque
/// T2 = T1 · i · η, its tangential force Wt2 = 2 T2 / d2 (the worm's axial
/// force) and the worm's tangential force Wt1 = 2 T1 / d1 (the wheel's
/// axial force), N.
pub fn loads(g: &WormGeometry, t1: f64) -> (f64, f64, f64) {
    let t2 = t1 * g.ratio * g.efficiency;
    (t2, 2.0 * t2 / g.pitch[1], 2.0 * t1 / g.pitch[0])
}

/// Sliding speed between the threads and the teeth, m/s: v1 / cos γ.
pub fn sliding_speed(g: &WormGeometry, rpm1: f64) -> f64 {
    gear::pitch_line_velocity(g.pitch[0], rpm1) / g.lead_angle.cos()
}

/// The axial profile of the worm: radius at axial place `u` (mm, 0 = the
/// middle of a thread on the reference line): the basic rack's trapezoid,
/// tooth px / 2 thick on the pitch line, flanks at the axial pressure angle,
/// tips at d1/2 + m, roots at d1/2 − 1.25 m.
pub fn thread_radius(p: &WormPair, g: &WormGeometry, u: f64) -> f64 {
    let px = g.axial_pitch;
    let w = (u + px / 2.0).rem_euclid(px) - px / 2.0;
    let y = (px / 4.0 - w.abs()) / p.pressure_angle.tan();
    g.pitch[0] / 2.0 + y.clamp(-1.25 * p.module, p.module)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn geometry_of_a_double_start_worm() {
        let p = WormPair {
            module: 4.0,
            starts: 2,
            teeth: 40,
            diameter_factor: 10.0,
            ..WormPair::default()
        };
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        assert!(close(g.pitch[0], 40.0, 1e-12) && close(g.pitch[1], 160.0, 1e-12));
        assert!(close(g.center_distance, 100.0, 1e-12));
        assert!(close(g.lead, 8.0 * PI, 1e-12));
        assert!(close(g.lead_angle.to_degrees(), 11.309_932, 1e-6));
        assert!(close(g.ratio, 20.0, 1e-12));
        // The usual length (11 + 2.4)·4 = 53.6 → 5 axial pitches (odd).
        assert!(close(g.length, 5.0 * 4.0 * PI, 1e-12), "{}", g.length);
    }

    #[test]
    fn efficiency_as_a_screw() {
        let p = WormPair::default();
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        // tan γ / tan(γ + ρ') equals the friction form
        // tan γ (cos αn − μ tan γ) / (cos αn tan γ + μ).
        let (gam, an, mu) = (g.lead_angle, g.normal_pressure_angle, p.friction);
        let other = gam.tan() * (an.cos() - mu * gam.tan()) / (an.cos() * gam.tan() + mu);
        assert!(close(g.efficiency, other, 1e-12));
        // Without friction nothing is lost either way.
        let ideal = WormPair { friction: 0.0, ..p }
            .geometry()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(close(ideal.efficiency, 1.0, 1e-12) && close(ideal.back_efficiency, 1.0, 1e-12));
        // A single start of q = 10 at μ 0.05 (γ 5.71°, ρ' 3.04°): η ≈ 0.649.
        assert!(close(g.efficiency, 0.6494, 1e-3), "{}", g.efficiency);
    }

    #[test]
    fn self_locking() {
        let p = WormPair {
            starts: 1,
            diameter_factor: 16.0,
            friction: 0.1,
            ..WormPair::default()
        };
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        assert!(g.lead_angle < g.friction_angle);
        assert!(g.back_efficiency <= 0.0);
        assert!(g.warnings.iter().any(|w| w.contains("self-locking")));
        let fast = WormPair { starts: 4, ..p }
            .geometry()
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(fast.back_efficiency > 0.0);
    }

    #[test]
    fn loads_and_profile() {
        let p = WormPair::default();
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        let (t2, wt2, wt1) = loads(&g, 10_000.0);
        assert!(close(t2, 10_000.0 * 30.0 * g.efficiency, 1e-12));
        assert!(close(wt2, 2.0 * t2 / 90.0, 1e-12) && close(wt1, 2.0 * 10_000.0 / 30.0, 1e-12));
        // The thread is px/2 thick on the pitch line, tips at r + m.
        let r = g.pitch[0] / 2.0;
        assert!(close(thread_radius(&p, &g, 0.0), r + p.module, 1e-12));
        assert!(close(thread_radius(&p, &g, g.axial_pitch / 4.0), r, 1e-12));
        assert!(close(
            thread_radius(&p, &g, g.axial_pitch / 2.0),
            r - 1.25 * p.module,
            1e-12
        ));
        assert!(close(
            thread_radius(&p, &g, g.axial_pitch),
            r + p.module,
            1e-12
        ));
    }
}
