//! Helical extension springs of round wire (spec 6.2-design-calculators
//! §3.5b; Inventor: Extension Spring Component Generator).
//!
//! Sources:
//! - D. S. Kimball, J. H. Barr, *Elements of Machine Design*, 1909 (public
//!   domain), §39 II and §43: a "pull spring" carries its load by torsion of
//!   the wire as a push spring does (the secondary tension left out "with
//!   ordinary proportions"), so the rate and stress are those of
//!   [`super::spring`]: eq. (1)–(3) δ = 64 P r³ n / (d⁴ G), eq. (4)
//!   p = 16 P r / (π d³); Fig. 30 (a) shows the hook bent in to the axis; the
//!   solid height H = d n.
//! - E. Oberg, F. D. Jones, *Machinery's Handbook*, 1924 (public domain),
//!   "Maximum Safe Stresses in Coil Springs" (p. 452): in close-coiled and
//!   extension springs the safe stress is only about two thirds of that of
//!   open-coiled compression springs of the same size.
//!
//! The coils of a close-wound extension spring may be wound with an initial
//! tension F0: no extension until the load passes it, then the book's rate,
//! F = F0 + k δ. The hooks are rigid here (their own stresses are in no
//! free source; they are not checked).
//!
//! The model is the wire's surface along its centre line (`wire_mesh::tube`):
//! the body's helix and each hook (a transition from the last coil into a
//! loop standing in a plane through the axis), embedded as a mesh body. The
//! spring's local Z is its axis; z = 0 is the inside of the start hook and
//! z = L0 (free) the inside of the end hook, so a pin through each hook
//! holds the free length.

use std::f64::consts::{PI, TAU};

use super::spring::safe_stress;
use super::spring_model::Mesh;
use super::wire_mesh;

type V3 = [f64; 3];

/// A hook's shape (Inventor lists them from its handbook; ours are drawn
/// schematically: a loop of the wire standing in a plane through the axis).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HookType {
    /// Half a loop, open on one side.
    HalfLoop,
    /// A whole loop over the body's end.
    #[default]
    FullLoop,
    /// A whole loop raised on a straight leg along the axis.
    FullLoopRaised,
    /// Two whole loops side by side.
    DoubleLoop,
    /// No hook: the coil simply ends (hook length 0).
    None,
}

impl HookType {
    /// Every type, in the panel's order.
    pub const ALL: [HookType; 5] = [
        HookType::HalfLoop,
        HookType::FullLoop,
        HookType::FullLoopRaised,
        HookType::DoubleLoop,
        HookType::None,
    ];

    /// Its name on the panel.
    pub fn label(self) -> &'static str {
        match self {
            HookType::HalfLoop => "Half Loop",
            HookType::FullLoop => "Full Loop",
            HookType::FullLoopRaised => "Full Loop Raised",
            HookType::DoubleLoop => "Double Loop",
            HookType::None => "Non-specified",
        }
    }
}

/// One hook: its type and length (from the body's end to the inside of the
/// loop, where the pin bears).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hook {
    /// The type.
    pub kind: HookType,
    /// The length (ignored for [`HookType::None`]).
    pub length: f64,
}

impl Hook {
    /// The length it adds to the spring.
    pub fn added(&self) -> f64 {
        if self.kind == HookType::None {
            0.0
        } else {
            self.length.max(0.0)
        }
    }
}

/// An extension spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExtensionSpring {
    /// Wire diameter d.
    pub wire: f64,
    /// Mean coil diameter D.
    pub mean_diameter: f64,
    /// Active coils n.
    pub active: f64,
    /// The coils' pitch in the free state (the wire for a close-wound body).
    pub pitch: f64,
    /// The start and end hooks.
    pub hooks: [Hook; 2],
    /// Initial tension F0 (0: none, the coils may stand apart).
    pub initial_tension: f64,
    /// Shear modulus G.
    pub g: f64,
    /// Wound right-handed.
    pub right_hand: bool,
}

impl ExtensionSpring {
    /// The rate k = d⁴ G / (8 D³ n), Kimball and Barr §43 eq. (1).
    pub fn rate(&self) -> f64 {
        self.wire.powi(4) * self.g / (8.0 * self.mean_diameter.powi(3) * self.active)
    }

    /// The body's length: the coils' rise and one wire, d (n + 1) when close
    /// wound (the book's solid height d n of the coils, plus the wire's
    /// thickness at the ends' outer faces).
    pub fn body_length(&self) -> f64 {
        self.pitch * self.active + self.wire
    }

    /// Free length L0: inside of hook to inside of hook.
    pub fn free_length(&self) -> f64 {
        self.body_length() + self.hooks[0].added() + self.hooks[1].added()
    }

    /// The extension under load `f`: none below the initial tension.
    pub fn extension(&self, f: f64) -> f64 {
        (f - self.initial_tension).max(0.0) / self.rate()
    }

    /// The load at extension `x` (x ≥ 0): F0 + k x.
    pub fn load_at(&self, x: f64) -> f64 {
        self.initial_tension + self.rate() * x.max(0.0)
    }

    /// The wire's stress under load `f`, eq. (4): 8 F D / (π d³).
    pub fn stress(&self, f: f64) -> f64 {
        8.0 * f * self.mean_diameter / (PI * self.wire.powi(3))
    }

    /// The load at which the wire reaches stress `s` (eq. (4) solved for P).
    pub fn load_at_stress(&self, s: f64) -> f64 {
        s * PI * self.wire.powi(3) / (8.0 * self.mean_diameter)
    }

    /// The safe stress of an extension spring of this wire: two thirds of
    /// Kimball and Barr's eq. (12) (Machinery's Handbook 1924, p. 452).
    pub fn safe_stress(&self) -> f64 {
        safe_stress(self.wire) * 2.0 / 3.0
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
        if self.g.is_nan() || self.g <= 0.0 {
            return Err("the shear modulus must be positive".into());
        }
        if self.pitch < d - 1e-9 {
            return Err(format!(
                "the coil pitch {:.2} mm is less than the wire (Ø{d})",
                self.pitch
            ));
        }
        if self.initial_tension < 0.0 {
            return Err("the initial tension cannot be negative".into());
        }
        if self.initial_tension > 0.0 && self.pitch > d + 1e-9 {
            return Err("an initial tension needs close-wound coils (pitch = wire)".into());
        }
        for (h, end) in self.hooks.iter().zip(["start", "end"]) {
            if h.kind != HookType::None && h.length < 1.5 * d {
                return Err(format!(
                    "the {end} hook is shorter than 1.5 wire diameters ({:.2} mm)",
                    1.5 * d
                ));
            }
        }
        Ok(())
    }

    /// The wire's centre line, extended by `x` (the coils' pitch opens by
    /// x / n): start hook, body, end hook; right-handed about +Z unless the
    /// spring is left-handed.
    pub fn centre_line(&self, x: f64) -> Vec<V3> {
        let (d, r) = (self.wire, self.mean_diameter / 2.0);
        let p = self.pitch + x.max(0.0) / self.active;
        let zs = d / 2.0 + self.hooks[0].added();
        let theta = TAU * self.active;
        let mut out: Vec<V3> = Vec::new();
        // The start hook: an end hook turned half round about X (that keeps
        // the hand), walked backwards into the body's first point.
        let start = hook_path(self.hooks[0], r, d, p);
        for q in start.iter().rev() {
            out.push([q[0], -q[1], zs - q[2]]);
        }
        let steps = ((self.active * 48.0).ceil() as usize).max(8);
        for k in 0..=steps {
            let t = theta * k as f64 / steps as f64;
            out.push([r * t.cos(), r * t.sin(), zs + p * t / TAU]);
        }
        let ze = zs + p * self.active;
        let (c, s) = (theta.cos(), theta.sin());
        for q in hook_path(self.hooks[1], r, d, p) {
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

    /// The model at extension `x`: the wire's surface.
    pub fn mesh(&self, x: f64) -> Result<Mesh, String> {
        self.validate()?;
        // The tube's frames follow the (possibly mirrored) centre line, so
        // its triangles face out either hand.
        wire_mesh::tube(&self.centre_line(x), self.wire / 2.0, 16)
    }
}

/// The centre line of an end hook: the coil ends at (r, 0, 0) running
/// round +Z (right hand) and rising; the hook goes up (+Z) and its loop's
/// inside reaches d/2 + length above the coil's centre.
fn hook_path(h: Hook, r: f64, d: f64, pitch: f64) -> Vec<V3> {
    if h.kind == HookType::None {
        return Vec::new();
    }
    let len = h.length.max(1.5 * d);
    let t0 = {
        let v = [0.0, TAU * r, pitch];
        let l = (v[1] * v[1] + v[2] * v[2]).sqrt();
        [0.0, v[1] / l, v[2] / l]
    };
    let p0 = [r, 0.0, 0.0];
    let mut out = Vec::new();
    // Cubic Hermite from (p, tp) to (q, tq), without its first point.
    let hermite = |out: &mut Vec<V3>, p: V3, tp: V3, q: V3, tq: V3| {
        let chord = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
        let m = chord.max(d);
        for k in 1..=16 {
            let s = k as f64 / 16.0;
            let (h00, h10, h01, h11) = (
                2.0 * s.powi(3) - 3.0 * s * s + 1.0,
                s.powi(3) - 2.0 * s * s + s,
                -2.0 * s.powi(3) + 3.0 * s * s,
                s.powi(3) - s * s,
            );
            out.push(std::array::from_fn(|i| {
                h00 * p[i] + h10 * m * tp[i] + h01 * q[i] + h11 * m * tq[i]
            }));
        }
    };
    // The inside of the loop's top at d/2 + len.
    let top = d / 2.0 + len;
    match h.kind {
        HookType::FullLoopRaised => {
            let rho = (r - d / 2.0).min(len / 2.5).max(d);
            let zt = (top + d / 2.0 - rho).max(1.5 * d);
            let a = (0.6 * r).max(d).min(zt);
            hermite(&mut out, p0, t0, [0.0, 0.0, a], [0.0, 0.0, 1.0]);
            out.push([0.0, 0.0, zt]);
            let gap = (1.2 * d / rho).min(1.0);
            let end = TAU - gap;
            let steps = 64;
            for k in 1..=steps {
                let s = end * k as f64 / steps as f64;
                out.push([rho - rho * s.cos(), 0.0, zt + rho * s.sin()]);
            }
        }
        _ => {
            // A loop of radius ρ in the XZ plane standing a wire above the
            // coil: its inside top at d + 2ρ − d/2.
            let rho = ((top - d / 2.0) / 2.0).max(d);
            let zc = d + rho;
            hermite(&mut out, p0, t0, [rho, 0.0, zc], [0.0, 0.0, 1.0]);
            let gap = (1.2 * d / rho).min(1.0);
            let (end, side) = match h.kind {
                HookType::HalfLoop => (PI, 0.0),
                HookType::DoubleLoop => (2.0 * TAU - gap, d),
                _ => (TAU - gap, 0.0),
            };
            let steps = (64.0 * end / TAU).ceil() as usize;
            for k in 1..=steps {
                let s = end * k as f64 / steps as f64;
                out.push([rho * s.cos(), side * s / TAU, zc + rho * s.sin()]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spring() -> ExtensionSpring {
        ExtensionSpring {
            wire: 1.6,
            mean_diameter: 14.4,
            active: 12.0,
            pitch: 1.6,
            hooks: [Hook {
                kind: HookType::FullLoop,
                length: 12.8,
            }; 2],
            initial_tension: 5.0,
            g: super::super::spring::G_SPRING_STEEL,
            right_hand: true,
        }
    }

    /// Lengths: the body d (n + 1) close wound, the free length adds the
    /// hooks; the model's hooks reach the free length's ends.
    #[test]
    fn lengths_and_hook_ends() {
        let s = spring();
        assert!((s.body_length() - 1.6 * 13.0).abs() < 1e-9);
        assert!((s.free_length() - (20.8 + 25.6)).abs() < 1e-9);
        for kind in HookType::ALL {
            let mut t = s;
            t.hooks = [Hook { kind, length: 12.8 }; 2];
            let line = t.centre_line(0.0);
            let lo = line.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min);
            let hi = line.iter().map(|q| q[2]).fold(f64::NEG_INFINITY, f64::max);
            // The wire's inside at the loops' ends: the centre line d/2 beyond.
            let (want_lo, want_hi) = if kind == HookType::None {
                (0.8, t.free_length() - 0.8)
            } else {
                (-0.8, t.free_length() + 0.8)
            };
            assert!(
                (lo - want_lo).abs() < 0.05 && (hi - want_hi).abs() < 0.05,
                "{kind:?}: {lo} … {hi} vs {want_lo} … {want_hi}"
            );
        }
    }

    /// The rate and stress are the compression spring's (Kimball and Barr
    /// §43); the load starts at the initial tension.
    #[test]
    fn load_line_with_initial_tension() {
        let s = spring();
        let c = super::super::spring::Spring {
            wire: 1.6,
            mean_diameter: 14.4,
            active: 12.0,
            free_length: 50.0,
            ends: super::super::spring::Ends::Open,
            g: s.g,
        };
        assert!((s.rate() - c.rate()).abs() < 1e-12);
        assert!((s.stress(30.0) - c.stress(30.0)).abs() < 1e-9);
        assert_eq!(s.extension(4.0), 0.0);
        let x = s.extension(30.0);
        assert!((s.load_at(x) - 30.0).abs() < 1e-9);
        assert!((s.stress(s.load_at_stress(400.0)) - 400.0).abs() < 1e-9);
        // Two thirds of eq. (12).
        assert!((s.safe_stress() - safe_stress(1.6) * 2.0 / 3.0).abs() < 1e-12);
    }

    /// The wire's volume: π d²/4 × its length within the facets' loss, faces
    /// out either hand; the stretched model is longer.
    #[test]
    fn model_volume_and_hand() {
        for right in [true, false] {
            let s = ExtensionSpring {
                right_hand: right,
                ..spring()
            };
            let m = s.mesh(0.0).unwrap();
            let v = wire_mesh::volume(&m);
            let want = PI * 0.64 * s.wire_length();
            assert!(v > 0.0 && (v - want).abs() / want < 0.04, "{v} vs {want}");
        }
        let s = spring();
        let stretched = s.mesh(10.0).unwrap();
        let hi = stretched.0.iter().map(|q| q[2]).fold(f64::MIN, f64::max);
        // The wire's outside: a whole wire beyond the hook's inside.
        assert!((hi - (s.free_length() + 10.0 + 1.6)).abs() < 0.05, "{hi}");
    }

    /// Sizes that cannot be made are refused.
    #[test]
    fn refused_sizes() {
        let s = spring();
        assert!(s.validate().is_ok());
        assert!(ExtensionSpring { pitch: 1.0, ..s }.validate().is_err());
        assert!(ExtensionSpring { pitch: 3.0, ..s }.validate().is_err());
        let mut short = s;
        short.hooks[1].length = 1.0;
        assert!(short.validate().is_err());
        assert!(
            ExtensionSpring {
                mean_diameter: 1.0,
                ..s
            }
            .validate()
            .is_err()
        );
    }
}
