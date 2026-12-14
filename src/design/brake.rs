//! Friction brakes (spec 6.2-mechanical-calculators §3.4): shoe drum, disc,
//! cone and band brakes. Calculators only; GUI-free.
//!
//! Each brake ties four values — friction factor f, braking torque T, outside
//! diameter D and operating force F — by its own law, and any one of them can
//! be found from the other three (Inventor's `f, T, D → F` … choices). T is
//! linear in F in every law; f and D are found by bisection (T grows with
//! both).
//!
//! - **Shoe drum** (Kimball and Barr, *Elements of Machine Design*, 1909,
//!   §161, eq. 1–2): a shoe on a lever pivoted at O; the force F at lever arm
//!   `L` presses the shoe with `N` at arm `b`, the friction `fN` acting at
//!   arm `c` from O helps one shoe and hinders the other:
//!   `N = F L / (b ∓ f c)`. Two shoes: `T = f (N1 + N2) D / 2`. With
//!   `b ≤ f c` the first shoe locks itself (the book's warning).
//! - **Disc** (Kimball and Barr §166 eq. 7, Machinery's Handbook 1924 pp.
//!   569–570): `n` friction surfaces each pressed by F, uniform pressure, the
//!   friction radius `rf = 2/3 (R³ − r³)/(R² − r²)`: `T = z f n F rf`.
//! - **Cone** (Kimball and Barr §164 eq. 6): the axial force F on a cone of
//!   half angle α gives the friction force `fF / (sin α + f cos α)` at the
//!   mean diameter.
//! - **Band** (Kimball and Barr §162, Machinery's Handbook 1924 pp. 564–566):
//!   `T1 / T2 = e^{fθ}`, `P = T1 − T2 = 2T / D`; the lever's force by the
//!   arrangement: tight end on the lever `F = b T1 / a`, slack end on the
//!   lever `F = b T2 / a`, differential `F = (b2 T2 − b1 T1) / a` (grabs
//!   when `b2 ≤ b1 e^{fθ}`), summing `F = (b2 T2 + b1 T1) / a`.
//!
//! Pressure: the normal force over the lining's area; `p·v` with the rim's
//! speed. Energy: `E = J (ω1² − ω2²) / 2`, the stop time `t = J (ω1 − ω2) / T`
//! at constant torque (the brake absorbs the energy as heat; Machinery's
//! Handbook 1924 p. 570, *Heat Radiation in Brakes*, gives how much a square
//! inch may take a minute).
//!
//! Units: mm, N, N·mm, MPa, rpm, s, J, kg·m².

use std::f64::consts::PI;

/// The kind of brake.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Kind {
    /// Two pivoted shoes on a drum.
    #[default]
    Drum,
    /// Pads pressed on a disc.
    Disc,
    /// A cone pressed into a cup.
    Cone,
    /// A band wrapped round a drum.
    Band,
}

/// How a band brake's ends sit on its lever.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BandScheme {
    /// The slack end on the lever, the tight end anchored.
    #[default]
    SlackOnLever,
    /// The tight end on the lever, the slack end anchored.
    TightOnLever,
    /// Both ends on the lever on opposite sides of its pivot.
    Differential,
    /// Both ends on the lever on the same side (either direction alike).
    Summing,
}

impl BandScheme {
    /// Every scheme, in the panel's order.
    pub const ALL: [BandScheme; 4] = [
        BandScheme::SlackOnLever,
        BandScheme::TightOnLever,
        BandScheme::Differential,
        BandScheme::Summing,
    ];
}

/// Which value the force section finds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Solve {
    /// f, T, D → F.
    #[default]
    Force,
    /// T, D, F → f.
    Friction,
    /// f, D, F → T.
    Torque,
    /// f, T, F → D.
    Diameter,
}

impl Solve {
    /// Every choice, in the panel's order.
    pub const ALL: [Solve; 4] = [
        Solve::Force,
        Solve::Friction,
        Solve::Torque,
        Solve::Diameter,
    ];
}

/// One brake.
#[derive(Clone, Debug, PartialEq)]
pub struct Brake {
    /// Its kind.
    pub kind: Kind,
    /// What the force section finds.
    pub solve: Solve,
    /// Friction factor f.
    pub friction: f64,
    /// Braking torque T, N·mm.
    pub torque: f64,
    /// Operating force F, N.
    pub force: f64,
    /// Outside (drum, disc, cone's large, band's drum) diameter D, mm.
    pub diameter: f64,
    /// Disc: inside diameter of the lining, mm.
    pub inside: f64,
    /// Number of brakes acting together (shoe pairs, calipers, cones).
    pub count: f64,
    /// Disc: friction surfaces per brake.
    pub surfaces: f64,
    /// Drum: lever arm of the force from the shoe's pivot, mm.
    pub lever: f64,
    /// Drum: arm of the shoe's normal force from the pivot, mm.
    pub shoe_arm: f64,
    /// Drum: arm of the friction force from the pivot, mm.
    pub friction_arm: f64,
    /// Drum: two shoes (else one).
    pub two_shoes: bool,
    /// Cone: half angle α, degrees.
    pub cone_angle: f64,
    /// Band: arrangement.
    pub scheme: BandScheme,
    /// Band: lever length a (force to pivot), mm.
    pub band_a: f64,
    /// Band: arm b1 of the first end (the only arm of a simple brake), mm.
    pub band_b1: f64,
    /// Band: arm b2 of the second end, mm.
    pub band_b2: f64,
    /// Lining width b, mm (band: the band's width).
    pub width: f64,
    /// Lining length as an angle, degrees (band: the wrap angle).
    pub angle: f64,
    /// Allowed pressure, MPa.
    pub allowed_pressure: f64,
    /// Allowed p·v, MPa·m/s.
    pub allowed_pv: f64,
    /// Rotating inertia J, kg·m².
    pub inertia: f64,
    /// Speed at the start of braking, rpm.
    pub start_speed: f64,
    /// Speed at the end, rpm.
    pub end_speed: f64,
    /// Stop time (when the torque is found from it), s.
    pub time: f64,
    /// Find the torque from the stop time (else the time from the torque).
    pub torque_from_time: bool,
}

impl Default for Brake {
    fn default() -> Self {
        Brake {
            kind: Kind::Drum,
            solve: Solve::Torque,
            friction: 0.35,
            torque: 100_000.0,
            force: 500.0,
            diameter: 300.0,
            inside: 150.0,
            count: 1.0,
            surfaces: 2.0,
            lever: 400.0,
            shoe_arm: 150.0,
            friction_arm: 40.0,
            two_shoes: true,
            cone_angle: 12.5,
            scheme: BandScheme::SlackOnLever,
            band_a: 600.0,
            band_b1: 100.0,
            band_b2: 300.0,
            width: 60.0,
            angle: 100.0,
            allowed_pressure: 1.0,
            allowed_pv: 2.0,
            inertia: 2.0,
            start_speed: 1000.0,
            end_speed: 0.0,
            time: 3.0,
            torque_from_time: false,
        }
    }
}

/// What a brake gives.
#[derive(Clone, Debug, PartialEq)]
pub struct Braking {
    /// Friction factor.
    pub friction: f64,
    /// Braking torque, N·mm.
    pub torque: f64,
    /// Operating force, N.
    pub force: f64,
    /// Outside diameter, mm.
    pub diameter: f64,
    /// Normal force of each shoe / surface / cone (band: the tight side's
    /// tension), N.
    pub normal: Vec<f64>,
    /// Band: tight and slack side tensions, N.
    pub tensions: Option<(f64, f64)>,
    /// Friction radius (disc) or mean diameter / 2, mm.
    pub radius: f64,
    /// The lining's area of one shoe / pad / cone (band: the wrapped area), mm².
    pub area: f64,
    /// Largest lining pressure, MPa.
    pub pressure: f64,
    /// Rim speed at the start, m/s.
    pub speed: f64,
    /// p·v at the start, MPa·m/s.
    pub pv: f64,
    /// Energy to absorb, J.
    pub energy: f64,
    /// Stop time at the braking torque, s (∞: no torque).
    pub time: f64,
    /// Torque the stop time needs, N·mm.
    pub torque_needed: f64,
    /// Mean braking power, W.
    pub power: f64,
    /// Mean power per mm² of lining, W/mm².
    pub specific_power: f64,
    /// The brake locks itself (drum: first shoe; band: differential).
    pub self_locking: bool,
}

/// What [`Brake::law`] gives: torque, normal forces, band tensions, friction radius.
type Law = (f64, Vec<f64>, Option<(f64, f64)>, f64);

impl Brake {
    fn validate(&self) -> Result<(), String> {
        let pos = |v: f64, what: &str| {
            if v.is_finite() && v > 0.0 {
                Ok(())
            } else {
                Err(format!("{what} must be positive"))
            }
        };
        pos(self.count, "the number of brakes")?;
        pos(self.width, "the width")?;
        pos(self.angle, "the lining angle")?;
        match self.kind {
            Kind::Drum => {
                pos(self.lever, "the lever length")?;
                pos(self.shoe_arm, "the shoe's arm")?;
            }
            Kind::Disc => pos(self.surfaces, "the number of friction surfaces")?,
            Kind::Cone => {
                if !(self.cone_angle > 0.0 && self.cone_angle < 90.0) {
                    return Err("the cone's half angle lies between 0 and 90°".into());
                }
            }
            Kind::Band => {
                pos(self.band_a, "the lever length a")?;
                pos(self.band_b1, "the arm b1")?;
                if matches!(self.scheme, BandScheme::Differential | BandScheme::Summing) {
                    pos(self.band_b2, "the arm b2")?;
                }
            }
        }
        Ok(())
    }

    /// The torque, normal forces and band tensions at (f, D, F).
    /// Torque, normal forces, band tensions and friction radius at `f`, `d`, `force`.
    fn law(&self, f: f64, d: f64, force: f64) -> Result<Law, String> {
        match self.kind {
            Kind::Drum => {
                let n1 = force * self.lever / (self.shoe_arm - f * self.friction_arm);
                let n2 = force * self.lever / (self.shoe_arm + f * self.friction_arm);
                let normals = if self.two_shoes {
                    vec![n1, n2]
                } else {
                    vec![n1]
                };
                if normals.iter().any(|n| !(n.is_finite() && *n > 0.0)) {
                    return Err("the first shoe locks itself (shoe arm ≤ f × friction arm)".into());
                }
                let t = self.count * f * normals.iter().sum::<f64>() * d / 2.0;
                Ok((t, normals, None, d / 2.0))
            }
            Kind::Disc => {
                let (ro, ri) = (d / 2.0, self.inside / 2.0);
                if ri >= ro || ri < 0.0 {
                    return Err("the inside diameter must be below the outside".into());
                }
                let rf = 2.0 / 3.0 * (ro.powi(3) - ri.powi(3)) / (ro * ro - ri * ri);
                let t = self.count * f * self.surfaces * force * rf;
                Ok((t, vec![force], None, rf))
            }
            Kind::Cone => {
                let a = self.cone_angle.to_radians();
                let dm = d - self.width * a.sin();
                if dm <= 0.0 {
                    return Err("the cone is wider than its diameter allows".into());
                }
                let n = force / (a.sin() + f * a.cos());
                let t = self.count * f * n * dm / 2.0;
                Ok((t, vec![n], None, dm / 2.0))
            }
            Kind::Band => {
                let e = (f * self.angle.to_radians()).exp();
                // F = k·P with P = 2T/D: the lever's factor k.
                let (a, b1, b2) = (self.band_a, self.band_b1, self.band_b2);
                let k = match self.scheme {
                    BandScheme::SlackOnLever => b1 / (a * (e - 1.0)),
                    BandScheme::TightOnLever => b1 * e / (a * (e - 1.0)),
                    BandScheme::Differential => (b2 - b1 * e) / (a * (e - 1.0)),
                    BandScheme::Summing => (b2 + b1 * e) / (a * (e - 1.0)),
                };
                if !(k > 0.0 && k.is_finite()) {
                    return Err(
                        "the band grabs: b2 ≤ b1·e^(fθ), no force is needed and the brake sets itself".into(),
                    );
                }
                let p = force / k / self.count;
                let t1 = p * e / (e - 1.0);
                let t2 = p / (e - 1.0);
                Ok((self.count * p * d / 2.0, vec![t1], Some((t1, t2)), d / 2.0))
            }
        }
    }

    fn torque_at(&self, f: f64, d: f64, force: f64) -> Result<f64, String> {
        Ok(self.law(f, d, force)?.0)
    }

    /// The brake calculated.
    pub fn calculate(&self) -> Result<Braking, String> {
        self.validate()?;
        let (mut f, mut d, mut force) = (self.friction, self.diameter, self.force);
        let t = self.torque;
        let bisect =
            |lo: f64, hi: f64, g: &dyn Fn(f64) -> Result<f64, String>| -> Result<f64, String> {
                let (mut lo, mut hi) = (lo, hi);
                let glo = g(lo)?;
                let ghi = g(hi).unwrap_or(f64::INFINITY);
                if glo > 0.0 || ghi < 0.0 {
                    return Err("no value in the usual range gives that torque".into());
                }
                for _ in 0..200 {
                    let mid = 0.5 * (lo + hi);
                    match g(mid) {
                        Ok(v) if v < 0.0 => lo = mid,
                        _ => hi = mid,
                    }
                }
                Ok(0.5 * (lo + hi))
            };
        match self.solve {
            // The torque follows from the law below.
            Solve::Torque => {}
            Solve::Force => {
                if !(t.is_finite() && t > 0.0) {
                    return Err("the braking torque must be positive".into());
                }
                force = t / self.torque_at(f, d, 1.0)?;
            }
            Solve::Friction => {
                if !(t > 0.0 && force > 0.0) {
                    return Err("the torque and the force must be positive".into());
                }
                let top = match self.kind {
                    Kind::Drum if self.friction_arm > 0.0 => {
                        0.999 * self.shoe_arm / self.friction_arm
                    }
                    _ => 2.0,
                };
                f = bisect(
                    1e-6,
                    top.min(2.0),
                    &|x| Ok(self.torque_at(x, d, force)? - t),
                )?;
            }
            Solve::Diameter => {
                if !(t > 0.0 && force > 0.0) {
                    return Err("the torque and the force must be positive".into());
                }
                let lo = match self.kind {
                    Kind::Disc => self.inside * 1.0001,
                    Kind::Cone => self.width * self.cone_angle.to_radians().sin() * 1.0001,
                    _ => 1e-3,
                };
                d = bisect(lo.max(1e-3), 1.0e5, &|x| {
                    Ok(self.torque_at(f, x, force)? - t)
                })?;
            }
        }
        let (t, normals, tensions, radius) = self.law(f, d, force)?;
        // The lining.
        let theta = self.angle.to_radians();
        let (area, pressure) = match self.kind {
            Kind::Drum => {
                let a = self.width * theta * d / 2.0;
                (a, normals.iter().copied().fold(0.0, f64::max) / a)
            }
            Kind::Disc => {
                let a = self.width * theta * radius;
                (a, force / a)
            }
            Kind::Cone => {
                let a = 2.0 * PI * radius * self.width;
                (a, normals[0] / a)
            }
            Kind::Band => {
                let a = self.width * theta * d / 2.0;
                let t1 = tensions.map_or(0.0, |x| x.0);
                (a, 2.0 * t1 / (d * self.width))
            }
        };
        let surfaces = match self.kind {
            Kind::Drum => normals.len() as f64,
            Kind::Disc => self.surfaces,
            _ => 1.0,
        };
        let total_area = area * surfaces * self.count;
        let w1 = self.start_speed * PI / 30.0;
        let w2 = self.end_speed * PI / 30.0;
        let speed = w1 * radius / 1000.0;
        let energy = 0.5 * self.inertia * (w1 * w1 - w2 * w2);
        let torque_needed = if self.time > 0.0 {
            self.inertia * (w1 - w2) / self.time * 1000.0
        } else {
            f64::INFINITY
        };
        let time = if self.torque_from_time {
            self.time
        } else if t > 0.0 {
            self.inertia * (w1 - w2) / (t / 1000.0)
        } else {
            f64::INFINITY
        };
        let power = if time > 0.0 && time.is_finite() {
            energy / time
        } else {
            0.0
        };
        Ok(Braking {
            friction: f,
            torque: t,
            force,
            diameter: d,
            normal: normals,
            tensions,
            radius,
            area,
            pressure,
            speed,
            pv: pressure * speed,
            energy,
            time,
            torque_needed,
            power,
            specific_power: if total_area > 0.0 {
                power / total_area
            } else {
                0.0
            },
            self_locking: match self.kind {
                Kind::Drum => self.shoe_arm <= f * self.friction_arm,
                Kind::Band => {
                    self.scheme == BandScheme::Differential
                        && self.band_b2 <= self.band_b1 * (f * theta).exp()
                }
                _ => false,
            },
        })
    }
}

/// Machinery's Handbook 1924 p. 570: wooden blocks on iron drums take 200 to
/// 250 ft·lb a minute per square inch of friction surface, W/mm².
pub const WOOD_ON_IRON_HEAT: f64 = 200.0 * 1.355_817_948 / 60.0 / 645.16;

#[cfg(test)]
mod tests {
    use super::*;

    const LB: f64 = 4.448_221_615;
    const IN: f64 = 25.4;

    /// Machinery's Handbook 1924 p. 566: a band brake of Fig. 1 (tight end
    /// on the lever), a = 24 in, b = 4 in, P = 100 lb at the rim, f = 0.2,
    /// 240° of contact: F = 29.4 lb.
    #[test]
    fn mh_band_brake() {
        let d = 20.0 * IN;
        let b = Brake {
            kind: Kind::Band,
            solve: Solve::Force,
            scheme: BandScheme::TightOnLever,
            friction: 0.2,
            angle: 240.0,
            band_a: 24.0 * IN,
            band_b1: 4.0 * IN,
            diameter: d,
            torque: 100.0 * LB * d / 2.0,
            ..Brake::default()
        };
        let r = b.calculate().unwrap();
        assert!((r.force / LB - 29.4).abs() < 0.05, "{}", r.force / LB);
        // Solving back for the torque gives the 100 lb.
        let back = Brake {
            solve: Solve::Torque,
            force: r.force,
            ..b.clone()
        }
        .calculate()
        .unwrap();
        assert!((back.torque - b.torque).abs() < 1e-6 * b.torque);
        // And for the friction factor.
        let ff = Brake {
            solve: Solve::Friction,
            force: r.force,
            ..b.clone()
        }
        .calculate()
        .unwrap();
        assert!((ff.friction - 0.2).abs() < 1e-9);
    }

    /// Machinery's Handbook 1924 pp. 570–571: disc brake, 288 650 ft·lb a
    /// minute, f = 0.07, 2 surfaces, 250 rpm, discs 7 / 3 in: W ≈ 3000 lb,
    /// 24 psi on 125.6 sq. in.
    #[test]
    fn mh_disc_brake() {
        let power = 288_650.0 * 1.355_817_948 / 60.0; // W
        let w = 250.0 * PI / 30.0;
        let torque = power / w * 1000.0; // N·mm
        let b = Brake {
            kind: Kind::Disc,
            solve: Solve::Force,
            friction: 0.07,
            surfaces: 2.0,
            diameter: 14.0 * IN,
            inside: 6.0 * IN,
            torque,
            ..Brake::default()
        };
        let r = b.calculate().unwrap();
        assert!(
            (r.force / LB / 3000.0 - 1.0).abs() < 0.01,
            "{}",
            r.force / LB
        );
        let ring = PI * ((7.0 * IN).powi(2) - (3.0 * IN).powi(2));
        assert!((ring / IN.powi(2) - 125.66).abs() < 0.01);
        // "About 24 lb per sq. in.": 3000 / 125.66 = 23.9.
        assert!((r.force / ring / (LB / IN.powi(2)) - 24.0).abs() < 0.5);
    }

    /// Kimball and Barr §161: one shoe, the friction line through the pivot
    /// (c = 0): P = F b / (f (a + b)) with F the rim friction.
    #[test]
    fn kb_block_brake() {
        let b = Brake {
            kind: Kind::Drum,
            two_shoes: false,
            solve: Solve::Torque,
            friction: 0.3,
            force: 100.0,
            lever: 500.0,
            shoe_arm: 200.0,
            friction_arm: 0.0,
            diameter: 400.0,
            ..Brake::default()
        };
        let r = b.calculate().unwrap();
        let rim = r.torque / 200.0;
        assert!((100.0 - rim * 200.0 / (0.3 * 500.0)).abs() < 1e-9);
        // The friction arm helps the first shoe and the self-lock shows.
        let lock = Brake {
            friction_arm: 1000.0,
            ..b
        };
        assert!(lock.calculate().is_err());
    }

    /// Kimball and Barr §164: cone friction fF / (sin α + f cos α).
    #[test]
    fn kb_cone() {
        let b = Brake {
            kind: Kind::Cone,
            solve: Solve::Torque,
            friction: 0.25,
            force: 1000.0,
            cone_angle: 12.5,
            diameter: 200.0,
            width: 40.0,
            ..Brake::default()
        };
        let r = b.calculate().unwrap();
        let a = 12.5f64.to_radians();
        let dm = 200.0 - 40.0 * a.sin();
        let expect = 0.25 * 1000.0 / (a.sin() + 0.25 * a.cos()) * dm / 2.0;
        assert!((r.torque - expect).abs() < 1e-9);
        let d = Brake {
            solve: Solve::Diameter,
            torque: r.torque,
            ..b
        }
        .calculate()
        .unwrap();
        assert!((d.diameter - 200.0).abs() < 1e-6);
    }

    /// Energy and stop time: J ω² / 2, t = J ω / T.
    #[test]
    fn energy_and_time() {
        let b = Brake::default();
        let r = b.calculate().unwrap();
        let w = 1000.0 * PI / 30.0;
        assert!((r.energy - 0.5 * 2.0 * w * w).abs() < 1e-9);
        assert!((r.time - 2.0 * w / (r.torque / 1000.0)).abs() < 1e-9);
        assert!((r.torque_needed - 2.0 * w / 3.0 * 1000.0).abs() < 1e-6);
        const { assert!(WOOD_ON_IRON_HEAT > 0.006 && WOOD_ON_IRON_HEAT < 0.008) };
    }

    /// A differential band whose b2 ≤ b1 e^(fθ) grabs.
    #[test]
    fn differential_grabs() {
        let b = Brake {
            kind: Kind::Band,
            scheme: BandScheme::Differential,
            band_b1: 100.0,
            band_b2: 120.0,
            friction: 0.3,
            angle: 270.0,
            ..Brake::default()
        };
        assert!(b.calculate().is_err());
    }
}
