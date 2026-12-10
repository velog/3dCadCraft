//! Rack and pinion (spec 6.2-design-calculators §3.4a): a spur pinion meshing
//! with a straight rack of the same module, pressure angle and tooth system.
//!
//! Source: J. J. Coy, D. P. Townsend, E. V. Zaretsky, *Gearing*, NASA Reference
//! Publication 1152, 1985 (public domain). A rack is the gear of eq. 1–12 with
//! infinitely many teeth: its pitch circle becomes the pitch line, its
//! involutes the straight flanks of the basic rack (§2.1: the rack that
//! generates the gears). Taking the second gear's radius to infinity in
//! eq. 8 (path of contact) and eq. 12 (interference) gives the closed forms
//! below; the strength and life calculations of `design::gear` are run on the
//! pair with the rack stood in for by a gear of [`RACK_TEETH`] teeth, whose
//! J agrees with the limit to 1e-4 and the life to 1e-3 (tested).
//! Lengths in mm, angles in radians.

use std::f64::consts::PI;

use super::gear::{GearPair, inv};

/// The teeth of the gear that stands in for the rack in the strength and
/// life calculations (`gear::geometry_factor`, `gear::tooth_life`).
pub const RACK_TEETH: u32 = 100_000;

/// The geometry of a pinion (gear 1 of a [`GearPair`]) and its rack.
#[derive(Clone, Debug, PartialEq)]
pub struct RackGeometry {
    /// Pinion pitch diameter d1 = z1·m (eq. 4).
    pub pitch_diameter: f64,
    /// Pinion base diameter (eq. 3).
    pub base_diameter: f64,
    /// Pinion tip diameter d1 + 2 m (ha + x1).
    pub tip_diameter: f64,
    /// Pinion root diameter d1 − 2 m (ha + c − x1).
    pub root_diameter: f64,
    /// Distance from the pinion's axis to the rack's reference line, r1 + x1·m.
    pub axis_to_reference: f64,
    /// Circular pitch of the rack, p = π m (eq. 1).
    pub pitch: f64,
    /// Base pitch, pb = p cos φ (eq. 2): the spacing of the teeth along the line of action.
    pub base_pitch: f64,
    /// The rack's travel for one turn of the pinion, π·d1.
    pub travel_per_turn: f64,
    /// The rack's addendum above its reference line, ha·m.
    pub rack_addendum: f64,
    /// The rack's dedendum below its reference line, (ha + c)·m.
    pub rack_dedendum: f64,
    /// Length of the path of contact Z (eq. 8 with r2 → ∞).
    pub contact_length: f64,
    /// Contact ratio Z / pb (eq. 11).
    pub contact_ratio: f64,
    /// The smallest unit correction of the pinion that keeps the rack's tip
    /// line inside the interference point (eq. 12 with r2 → ∞): x = ha − z1 sin² φ / 2.
    pub min_shift: f64,
    /// Interference, a contact ratio below 1.2, a pointed tip.
    pub warnings: Vec<String>,
}

/// Rack and pinion geometry of `pair`'s gear 1 (its module, pressure angle,
/// teeth and unit correction; gear 2's teeth and correction are not used).
pub fn rack_geometry(pair: &GearPair) -> Result<RackGeometry, String> {
    let m = pair.module;
    if m.is_nan() || m <= 0.0 {
        return Err("the module must be positive".into());
    }
    if pair.helix.abs() > 1e-9 {
        return Err("a rack is calculated for spur gears only (helix angle 0)".into());
    }
    let z = pair.teeth[0];
    if z < 5 {
        return Err("the pinion needs at least 5 teeth".into());
    }
    let a = pair.pressure_angle;
    if !(a > 0.0 && a < PI / 4.0) {
        return Err("the pressure angle must lie between 0° and 45°".into());
    }
    let (ha, c, x) = (pair.addendum, pair.clearance, pair.shift[0]);
    let z = f64::from(z);
    let r = z * m / 2.0;
    let rb = r * a.cos();
    let ra = r + (ha + x) * m;
    let rf = r - (ha + c - x) * m;
    if rf <= 0.0 {
        return Err("the pinion has no material below its root".into());
    }
    let p = PI * m;
    let pb = p * a.cos();
    // The rack's tip line lies (ha − x)·m beyond the pinion's pitch point; its
    // contact starts where the line of action crosses it, never before the
    // interference point (the line of action's tangent point on the base circle).
    let to_interference = r * a.sin();
    let approach = (ha - x) * m / a.sin();
    let recess = (ra * ra - rb * rb).max(0.0).sqrt() - r * a.sin();
    let mut warnings = Vec::new();
    let min_shift = ha - z * a.sin().powi(2) / 2.0;
    if approach > to_interference + 1e-9 {
        warnings.push(format!(
            "the rack's tip reaches past the pinion's interference point (undercut): \
             raise the unit correction to {min_shift:.3} or use more teeth"
        ));
    }
    let zc = recess + approach.min(to_interference);
    let ratio = zc / pb;
    if ratio < 1.2 {
        warnings.push(format!("the contact ratio {ratio:.2} is below 1.2"));
    }
    // The pinion's tooth thickness at its tip (the involute's thickness formula).
    let s = p / 2.0 + 2.0 * x * m * a.tan();
    let aa = (rb / ra).clamp(-1.0, 1.0).acos();
    let tip = 2.0 * ra * (s / (2.0 * r) + inv(a) - inv(aa));
    if tip < 0.2 * m {
        warnings.push("the pinion's tooth tip is nearly pointed".into());
    }
    Ok(RackGeometry {
        pitch_diameter: 2.0 * r,
        base_diameter: 2.0 * rb,
        tip_diameter: 2.0 * ra,
        root_diameter: 2.0 * rf,
        axis_to_reference: r + x * m,
        pitch: p,
        base_pitch: pb,
        travel_per_turn: PI * 2.0 * r,
        rack_addendum: ha * m,
        rack_dedendum: (ha + c) * m,
        contact_length: zc,
        contact_ratio: ratio,
        min_shift,
        warnings,
    })
}

/// The pair whose gear 2 stands in for the rack: [`RACK_TEETH`] teeth without
/// a unit correction (the rack is the reference profile itself).
pub fn equivalent(pair: &GearPair) -> GearPair {
    GearPair {
        teeth: [pair.teeth[0], RACK_TEETH],
        shift: [pair.shift[0], 0.0],
        ..*pair
    }
}

/// The rack's outline in its own frame: x along the rack, y towards its teeth
/// (y = 0 its reference line), as the model draws it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RackShape {
    /// Module.
    pub module: f64,
    /// Pressure angle: the flanks' slope from square to the reference line.
    pub pressure_angle: f64,
    /// Addendum coefficient (tips at ha·m).
    pub addendum: f64,
    /// Clearance coefficient (root at −(ha + c)·m).
    pub clearance: f64,
    /// Root fillet radius coefficient (the basic rack's 0.38 at 20°).
    pub fillet: f64,
    /// Number of teeth (the rack is n·p long, ending in the middle of a space at each end).
    pub teeth: u32,
    /// Overall height from the back to the tips.
    pub height: f64,
    /// Face width (along z).
    pub face: f64,
}

impl RackShape {
    /// The rack for `pair` (its module, angle and tooth system), `length`
    /// long (rounded to whole pitches, at least one) and `height` high.
    pub fn of(pair: &GearPair, length: f64, height: f64, face: f64) -> RackShape {
        let p = PI * pair.module;
        let n = (length / p).round().clamp(1.0, 100_000.0);
        RackShape {
            module: pair.module,
            pressure_angle: pair.pressure_angle,
            addendum: pair.addendum,
            clearance: pair.clearance,
            fillet: pair.tip_radius,
            teeth: n as u32,
            height,
            face,
        }
    }

    /// Circular pitch π m.
    pub fn pitch(&self) -> f64 {
        PI * self.module
    }

    /// The rack's length n·p.
    pub fn length(&self) -> f64 {
        f64::from(self.teeth) * self.pitch()
    }

    /// The back's y (the tips are at ha·m).
    pub fn back(&self) -> f64 {
        self.addendum * self.module - self.height
    }

    /// Why the rack cannot be built.
    pub fn check(&self) -> Result<(), String> {
        let m = self.module;
        if m.is_nan() || m <= 0.0 {
            return Err("the module must be positive".into());
        }
        if self.face.is_nan() || self.face <= 0.0 {
            return Err("the rack's face width must be positive".into());
        }
        let need = (self.addendum + self.clearance + 1.0) * m;
        if self.height.is_nan() || self.height < need {
            return Err(format!(
                "the rack must be at least {need:.2} mm high (its teeth and one module below them)"
            ));
        }
        if self.tip_half() <= 0.0 {
            return Err("the rack's teeth would be pointed".into());
        }
        Ok(())
    }

    /// Half the tooth's width at its tip.
    pub fn tip_half(&self) -> f64 {
        self.pitch() / 4.0 - self.addendum * self.module * self.pressure_angle.tan()
    }

    /// The root fillet's radius: the basic rack's, made smaller when the two
    /// fillets of one space would overlap.
    pub fn fillet_radius(&self) -> f64 {
        let m = self.module;
        let a = self.pressure_angle;
        let hf = (self.addendum + self.clearance) * m;
        // Half the space's width at the root, and the room a fillet tangent
        // to root and flank takes along the root: ρ (1 − sin φ) / cos φ.
        let half = self.pitch() / 4.0 - hf * a.tan();
        let per_radius = (1.0 - a.sin()) / a.cos();
        (self.fillet * m).min(0.99 * half / per_radius).max(0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::super::gear::{geometry_factor, tooth_life};
    use super::*;

    fn pinion(z: u32, x: f64) -> GearPair {
        GearPair {
            module: 2.0,
            teeth: [z, 40],
            shift: [x, 0.0],
            ..GearPair::default()
        }
    }

    /// A 20-tooth 20° pinion on its rack: the textbook closed form
    /// Z = √(ra² − rb²) − r sin φ + ha·m / sin φ gives ε = 1.769 for any module.
    #[test]
    fn contact_ratio_of_a_standard_pinion() {
        let g = rack_geometry(&pinion(20, 0.0)).unwrap();
        let (m, a) = (2.0, 20f64.to_radians());
        let (r, rb, ra) = (20.0, 20.0 * a.cos(), 22.0);
        let z = (ra * ra - rb * rb).sqrt() - r * a.sin() + m / a.sin();
        assert!((g.contact_length - z).abs() < 1e-12);
        assert!(
            (g.contact_ratio - 1.769).abs() < 1e-3,
            "{}",
            g.contact_ratio
        );
        assert!(g.warnings.is_empty(), "{:?}", g.warnings);
        assert!((g.travel_per_turn - PI * 40.0).abs() < 1e-12);
        assert!((g.axis_to_reference - 20.0).abs() < 1e-12);
    }

    /// Below 2 / sin² φ = 17.1 teeth (20°) the standard pinion is undercut by its rack, and
    /// x_min = 1 − z sin² φ / 2 takes it away (14 teeth: 0.181).
    #[test]
    fn undercut_and_the_smallest_shift() {
        let g = rack_geometry(&pinion(14, 0.0)).unwrap();
        assert!(g.warnings.iter().any(|w| w.contains("undercut")));
        assert!((g.min_shift - 0.1812).abs() < 1e-3, "{}", g.min_shift);
        let g = rack_geometry(&pinion(14, 0.19)).unwrap();
        assert!(!g.warnings.iter().any(|w| w.contains("undercut")));
        // 2 / sin² 20° = 17.1: 17 teeth are a hair undercut, 18 are not.
        assert!(rack_geometry(&pinion(18, 0.0)).unwrap().warnings.is_empty());
    }

    /// The gear of `RACK_TEETH` teeth gives the rack's contact ratio and the
    /// pinion's J within 1e-4 and its life within 1e-3 (the rack's 1/ρ2 term) of
    /// the same gear twice as large (the limit); its contact ratio is the closed form's.
    #[test]
    fn equivalent_gear_is_the_limit() {
        for (z, x) in [(20, 0.0), (17, 0.3), (30, -0.2)] {
            let p = pinion(z, x);
            let rack = rack_geometry(&p).unwrap();
            let e = equivalent(&p);
            let g = e.geometry().unwrap();
            assert!(
                (g.contact_ratio - rack.contact_ratio).abs() < 1e-4,
                "{z}: {} {}",
                g.contact_ratio,
                rack.contact_ratio
            );
            let twice = GearPair {
                teeth: [z, 2 * RACK_TEETH],
                ..e
            };
            let g2 = twice.geometry().unwrap();
            for i in 0..2 {
                let j1 = geometry_factor(&e, &g, i, false).unwrap().j;
                let j2 = geometry_factor(&twice, &g2, i, false).unwrap().j;
                assert!((j1 - j2).abs() < 1e-4 * j2, "{z} gear {i}: {j1} {j2}");
            }
            let l1 = tooth_life(&g, &e, 5000.0, 20.0, false).unwrap().t10;
            let l2 = tooth_life(&g2, &twice, 5000.0, 20.0, false).unwrap().t10;
            assert!((l1 - l2).abs() < 1e-3 * l2, "{l1} {l2}");
        }
    }

    /// The rack's length is whole pitches; its height leaves material under
    /// the root; the fillet fits its space.
    #[test]
    fn rack_shape() {
        let p = pinion(20, 0.0);
        let s = RackShape::of(&p, 200.0, 20.0, 15.0);
        assert_eq!(s.teeth, 32);
        assert!((s.length() - 32.0 * PI * 2.0).abs() < 1e-9);
        assert!(s.check().is_ok());
        assert!((s.fillet_radius() - 0.76).abs() < 1e-12);
        assert!(RackShape::of(&p, 200.0, 4.0, 15.0).check().is_err());
        // 30°: the basic fillet would overlap its neighbour; it is made smaller.
        let q = GearPair {
            pressure_angle: 30f64.to_radians(),
            ..p
        };
        let s = RackShape::of(&q, 200.0, 20.0, 15.0);
        let a = q.pressure_angle;
        let half = s.pitch() / 4.0 - 1.25 * 2.0 * a.tan();
        assert!(s.fillet_radius() * (1.0 - a.sin()) / a.cos() < half);
    }
}
