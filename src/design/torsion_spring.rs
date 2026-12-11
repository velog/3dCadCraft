//! Helical torsion springs of round wire (spec 6.2-design-calculators
//! §3.5c; Inventor: Torsion Spring Component Generator).
//!
//! Sources:
//! - D. S. Kimball, J. H. Barr, *Elements of Machine Design*, 1909 (public
//!   domain), §39 II (a helical spring twisted as a whole is stressed by
//!   flexure) and §44 *Spiral or Helical Springs in Torsion* (after Reuleaux,
//!   *The Constructor*): the axle turns through ϑ = P R l / (E I) and the
//!   stress is p = P R / Z, with P R the moment, l the length of the
//!   effective coils, I and Z the wire section's moment of inertia and
//!   modulus. For round wire I = π d⁴ / 64, Z = π d³ / 32 and l = π D n, so
//!   the rate is M / ϑ = E d⁴ / (64 D n) and the stress σ = 32 M / (π d³).
//! - The same book, §41's example, takes 50 000 psi (344.7 MPa) as the safe
//!   working stress of spring steel in flexure; E = 30 000 000 psi.
//! - E. Oberg, F. D. Jones, *Machinery's Handbook*, 1924 (public domain),
//!   "Formulas for Strength and Deflection of Springs" (p. 451, the helical
//!   twist spring): the same relations, W = S d³ / (10.2 R) in its rounded
//!   form.
//!
//! The arms are rigid here (their bending is left out, as in the source's
//! formula, which counts the effective coils only). Winding up (a load that
//! coils the spring) keeps the wire's length, so the mean diameter becomes
//! D n / (n + ϑ / 2π) — the coils close on the pin.
//!
//! The model is the wire's surface along its centre line (`wire_mesh::tube`),
//! embedded as a mesh body; the spring's Z is its axis, z = 0 the outside of
//! its first coil.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use super::spring_model::Mesh;
use super::wire_mesh;

type V3 = [f64; 3];

/// Kimball and Barr's modulus of steel, 30 000 000 psi, in MPa.
pub const E_SPRING_STEEL: f64 = 206_843.0;

/// Kimball and Barr's safe stress of spring steel in flexure (§41's
/// example), 50 000 psi, in MPa.
pub const SAFE_BENDING_STRESS: f64 = 344.738;

/// How an arm leaves the coil.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ArmType {
    /// Straight on along the coil's tangent.
    #[default]
    Tangential,
    /// Bent outwards along a radius.
    RadialExternal,
    /// Bent along the axis, away from the coils.
    Axial,
    /// Bent inwards across the coil's end.
    RadialInternal,
}

impl ArmType {
    /// Every type, in the panel's order.
    pub const ALL: [ArmType; 4] = [
        ArmType::Tangential,
        ArmType::RadialExternal,
        ArmType::Axial,
        ArmType::RadialInternal,
    ];

    /// Its name on the panel.
    pub fn label(self) -> &'static str {
        match self {
            ArmType::Tangential => "Tangential Straight",
            ArmType::RadialExternal => "Radial External",
            ArmType::Axial => "Axial Straight",
            ArmType::RadialInternal => "Radial Internal",
        }
    }
}

/// One arm: its type, the length of its straight leg and its bend's radius
/// (to the wire's centre; none for a tangential arm).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Arm {
    /// The type.
    pub kind: ArmType,
    /// The straight leg's length.
    pub length: f64,
    /// The bend's radius.
    pub bend: f64,
}

/// A torsion spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TorsionSpring {
    /// Wire diameter d.
    pub wire: f64,
    /// Mean coil diameter D.
    pub mean_diameter: f64,
    /// Active coils n.
    pub active: f64,
    /// The coils' pitch (the wire when close wound).
    pub pitch: f64,
    /// The start and end arms.
    pub arms: [Arm; 2],
    /// Modulus of elasticity E.
    pub e: f64,
    /// Wound right-handed.
    pub right_hand: bool,
}

impl TorsionSpring {
    /// The rate k = E d⁴ / (64 D n), N·mm per radian (§44).
    pub fn rate(&self) -> f64 {
        self.e * self.wire.powi(4) / (64.0 * self.mean_diameter * self.active)
    }

    /// The turn of the arms under moment `m`, radians.
    pub fn deflection(&self, m: f64) -> f64 {
        m / self.rate()
    }

    /// The bending stress under moment `m`: σ = 32 M / (π d³) (§44).
    pub fn stress(&self, m: f64) -> f64 {
        32.0 * m / (PI * self.wire.powi(3))
    }

    /// The moment at which the wire reaches stress `s`.
    pub fn moment_at_stress(&self, s: f64) -> f64 {
        s * PI * self.wire.powi(3) / 32.0
    }

    /// The angle between the arms' roots seen along the axis, free: the
    /// coils' turn past whole turns, radians in [0, 2π).
    pub fn free_angle(&self) -> f64 {
        (TAU * self.active).rem_euclid(TAU)
    }

    /// The mean diameter after the arms turned through `phi` (positive:
    /// winding up): the wire's length stays.
    pub fn mean_diameter_at(&self, phi: f64) -> f64 {
        self.mean_diameter * self.active / (self.active + phi / TAU)
    }

    /// The coiled body's length at turn `phi` (close wound: a wire per coil
    /// and one more).
    pub fn body_length_at(&self, phi: f64) -> f64 {
        self.pitch * (self.active + phi.max(0.0) / TAU) + self.wire
    }

    /// The body's free length.
    pub fn body_length(&self) -> f64 {
        self.body_length_at(0.0)
    }

    /// The spring index c = D / d.
    pub fn index(&self) -> f64 {
        self.mean_diameter / self.wire
    }

    /// Checks the sizes.
    pub fn validate(&self) -> Result<(), String> {
        let d = self.wire;
        if d.is_nan() || d <= 0.0 {
            return Err("the wire diameter must be positive".into());
        }
        if self.mean_diameter.is_nan() || self.mean_diameter <= d {
            return Err("the outer diameter must be more than twice the wire".into());
        }
        if self.active.is_nan() || self.active < 1.0 {
            return Err("the spring needs at least one active coil".into());
        }
        if self.e.is_nan() || self.e <= 0.0 {
            return Err("the modulus of elasticity must be positive".into());
        }
        if self.pitch < d - 1e-9 {
            return Err(format!(
                "the coil pitch {:.2} mm is less than the wire (Ø{d})",
                self.pitch
            ));
        }
        for (a, end) in self.arms.iter().zip(["start", "end"]) {
            if a.length < 0.0 {
                return Err(format!("the {end} arm's length cannot be negative"));
            }
            if a.kind != ArmType::Tangential && a.bend < d / 2.0 {
                return Err(format!(
                    "the {end} arm's bending radius must be at least half the wire ({:.2} mm)",
                    d / 2.0
                ));
            }
            if a.kind == ArmType::RadialInternal && a.bend + d > self.mean_diameter / 2.0 + 1e-9 {
                return Err(format!(
                    "the {end} arm's bend does not fit inside the coil (radius ≤ {:.2} mm)",
                    self.mean_diameter / 2.0 - d
                ));
            }
        }
        Ok(())
    }

    /// The wire's centre line with the arms turned through `phi` (positive:
    /// winding up): the start arm, the coils, the end arm.
    pub fn centre_line(&self, phi: f64) -> Vec<V3> {
        let d = self.wire;
        let theta = (TAU * self.active + phi).max(TAU * 0.25);
        let r = self.mean_diameter * TAU * self.active / theta / 2.0;
        let p = self.pitch;
        let rise = p * theta / TAU;
        let zs = d / 2.0;
        let mut out: Vec<V3> = Vec::new();
        for q in arm_path(self.arms[0], r, d, p).iter().rev() {
            out.push([q[0], -q[1], zs - q[2]]);
        }
        let steps = ((theta / TAU * 48.0).ceil() as usize).max(8);
        for k in 0..=steps {
            let t = theta * k as f64 / steps as f64;
            out.push([r * t.cos(), r * t.sin(), zs + p * t / TAU]);
        }
        let ze = zs + rise;
        let (c, s) = (theta.cos(), theta.sin());
        for q in arm_path(self.arms[1], r, d, p) {
            out.push([q[0] * c - q[1] * s, q[0] * s + q[1] * c, ze + q[2]]);
        }
        if !self.right_hand {
            for q in &mut out {
                q[1] = -q[1];
            }
        }
        out
    }

    /// The wire's length along its centre line (free).
    pub fn wire_length(&self) -> f64 {
        self.centre_line(0.0)
            .windows(2)
            .map(|w| {
                let v = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
            .sum()
    }

    /// The model with the arms turned through `phi`.
    pub fn mesh(&self, phi: f64) -> Result<Mesh, String> {
        self.validate()?;
        // The tube's frames follow the (possibly mirrored) centre line, so
        // its triangles face out either hand.
        wire_mesh::tube(&self.centre_line(phi), self.wire / 2.0, 16)
    }
}

/// The centre line of an end arm: the coil ends at (r, 0, 0) running round
/// +Z and rising with pitch `pitch`; the first point left out.
fn arm_path(a: Arm, r: f64, d: f64, pitch: f64) -> Vec<V3> {
    let mut out = Vec::new();
    let rb = a.bend.max(d / 2.0);
    let arc = |out: &mut Vec<V3>, f: &dyn Fn(f64) -> V3| {
        for k in 1..=12 {
            out.push(f(FRAC_PI_2 * k as f64 / 12.0));
        }
    };
    // The leg's end and direction after the bend.
    let (from, dir): (V3, V3) = match a.kind {
        ArmType::Tangential => {
            // Along the coil's tangent, rising with it.
            let v = [0.0, TAU * r, pitch];
            let l = (v[1] * v[1] + v[2] * v[2]).sqrt();
            ([r, 0.0, 0.0], [0.0, v[1] / l, v[2] / l])
        }
        ArmType::RadialExternal => {
            arc(&mut out, &|u| [r + rb - rb * u.cos(), rb * u.sin(), 0.0]);
            ([r + rb, rb, 0.0], [1.0, 0.0, 0.0])
        }
        ArmType::RadialInternal => {
            // Inwards across the coil's end, a wire above it.
            arc(&mut out, &|u| {
                [r - rb + rb * u.cos(), rb * u.sin(), d * u / FRAC_PI_2]
            });
            ([r - rb, rb, d], [-1.0, 0.0, 0.0])
        }
        ArmType::Axial => {
            arc(&mut out, &|u| [r, rb * u.sin(), rb - rb * u.cos()]);
            ([r, rb, rb], [0.0, 0.0, 1.0])
        }
    };
    let len = a.length.max(0.0);
    if len > 0.0 {
        out.push([
            from[0] + dir[0] * len,
            from[1] + dir[1] * len,
            from[2] + dir[2] * len,
        ]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring() -> TorsionSpring {
        TorsionSpring {
            wire: 2.0,
            mean_diameter: 18.0,
            active: 6.25,
            pitch: 2.0,
            arms: [Arm {
                kind: ArmType::Tangential,
                length: 25.0,
                bend: 2.0,
            }; 2],
            e: E_SPRING_STEEL,
            right_hand: true,
        }
    }

    /// §44 with round wire: ϑ = M l / (E I), l = π D n, I = π d⁴ / 64, and
    /// p = M / Z; Machinery's Handbook 1924's rounded F = 20 W l R² / (E d⁴)
    /// (with W R the moment, l the wire, deflection at the lever R) agrees
    /// within its rounding (64 / π = 20.4).
    #[test]
    fn rate_and_stress_of_section_44() {
        let s = spring();
        let m = 500.0;
        let l = PI * s.mean_diameter * s.active;
        let i = PI * s.wire.powi(4) / 64.0;
        assert!((s.deflection(m) - m * l / (s.e * i)).abs() < 1e-12);
        let z = PI * s.wire.powi(3) / 32.0;
        assert!((s.stress(m) - m / z).abs() < 1e-9);
        let lever = 30.0;
        let w = m / lever;
        let mh = 20.0 * w * l * lever * lever / (s.e * s.wire.powi(4));
        assert!(((s.deflection(m) * lever) / mh - 1.0).abs() < 0.025);
        assert!((s.moment_at_stress(s.stress(m)) - m).abs() < 1e-9);
        // A quarter of a turn past six: the arms stand 90° apart.
        assert!((s.free_angle() - FRAC_PI_2).abs() < 1e-12);
    }

    /// Winding up keeps the wire: D n = D' (n + ϑ / 2π), the coiled length
    /// grows by a wire per turn.
    #[test]
    fn winding_up_closes_the_coils() {
        let s = spring();
        let phi = PI / 2.0;
        let d1 = s.mean_diameter_at(phi);
        assert!((d1 * (s.active + 0.25) - 18.0 * 6.25).abs() < 1e-9);
        assert!((s.body_length_at(phi) - s.body_length() - 0.5).abs() < 1e-9);
        // The model's coils follow: their radius from the axis.
        let line = s.centre_line(phi);
        let mid = line[line.len() / 2];
        assert!((mid[0].hypot(mid[1]) - d1 / 2.0).abs() < 1e-9);
    }

    /// Every arm type: the model's volume is the wire's, it faces out.
    #[test]
    fn arm_types_volume() {
        for kind in ArmType::ALL {
            for right in [true, false] {
                let s = TorsionSpring {
                    arms: [Arm {
                        kind,
                        length: 20.0,
                        bend: 3.0,
                    }; 2],
                    right_hand: right,
                    ..spring()
                };
                assert!(s.validate().is_ok(), "{kind:?}");
                let v = wire_mesh::volume(&s.mesh(0.0).unwrap());
                let want = PI * s.wire_length();
                assert!(
                    v > 0.0 && (v - want).abs() / want < 0.03,
                    "{kind:?}: {v} vs {want}"
                );
            }
        }
        let mut bad = spring();
        bad.arms[1] = Arm {
            kind: ArmType::RadialInternal,
            length: 5.0,
            bend: 9.0,
        };
        assert!(bad.validate().is_err());
        assert!(
            TorsionSpring {
                pitch: 1.0,
                ..spring()
            }
            .validate()
            .is_err()
        );
    }
}
