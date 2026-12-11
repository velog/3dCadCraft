//! Straight bevel gears (spec 6.2-design-calculators §3.4c): two gears on
//! intersecting shafts, their pitch cones rolling on each other.
//!
//! Sources: the pitch cones and Tredgold's approximation (the tooth at a
//! cone's back end is that of a spur gear of the back cone's radius, the
//! *virtual* spur gear) are the classic treatment of Kimball and Barr,
//! *Elements of Machine Design* (1909), bevel gearing; the virtual gear's
//! bending stress (eq. 53, J laid out from the tooth) and surface life
//! (eq. 65–70) are those of J. J. Coy, D. P. Townsend, E. V. Zaretsky,
//! *Gearing*, NASA RP-1152 (1985), taken at the middle of the face (the mean
//! cone distance), where a straight bevel tooth carries its load. A first
//! approach, not AGMA 2003's rating of bevel gears (not a free source).
//! Lengths in mm, angles in radians, forces in N, torques in N·mm.

use std::f64::consts::PI;

use super::gear::{self, GearPair, Geometry};

/// A pair of straight bevel gears.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelPair {
    /// Module at the outer (back) end, mm.
    pub module: f64,
    /// Teeth of gear 1 (the pinion) and gear 2.
    pub teeth: [u32; 2],
    /// Angle between the shafts Σ (90°: a right-angle drive).
    pub shaft_angle: f64,
    /// Pressure angle.
    pub pressure_angle: f64,
    /// Face width along the cone, mm (both gears).
    pub face: f64,
}

impl Default for BevelPair {
    fn default() -> BevelPair {
        BevelPair {
            module: 3.0,
            teeth: [20, 40],
            shaft_angle: PI / 2.0,
            pressure_angle: 20f64.to_radians(),
            face: 20.0,
        }
    }
}

/// Addendum and dedendum coefficients of the outer end (the standard rack).
pub const ADDENDUM: f64 = 1.0;
/// Dedendum coefficient, ha + c with c = 0.25.
pub const DEDENDUM: f64 = 1.25;

/// The pair's geometry.
#[derive(Clone, Debug, PartialEq)]
pub struct BevelGeometry {
    /// Pitch cone angles γ1 + γ2 = Σ.
    pub cone: [f64; 2],
    /// Outer pitch diameters d = m z.
    pub pitch: [f64; 2],
    /// Outer cone distance R = d / (2 sin γ).
    pub cone_distance: f64,
    /// Outer tip diameters d + 2 ha cos γ.
    pub tip: [f64; 2],
    /// Outer root diameters d − 2 hf cos γ.
    pub root: [f64; 2],
    /// Tip (face) cone angles γ + atan(ha / R).
    pub face_cone: [f64; 2],
    /// Root cone angles γ − atan(hf / R).
    pub root_cone: [f64; 2],
    /// Virtual (Tredgold) teeth z / cos γ.
    pub virtual_teeth: [f64; 2],
    /// Mean cone distance R − b / 2.
    pub mean_cone_distance: f64,
    /// Module at the middle of the face, m (R − b/2) / R.
    pub mean_module: f64,
    /// Pitch diameters at the middle of the face.
    pub mean_pitch: [f64; 2],
    /// Distance from each gear's back pitch circle to the cones' apex, along
    /// its axis: R cos γ.
    pub apex: [f64; 2],
    /// The virtual spur pair at the middle of the face (rounded teeth).
    pub virtual_pair: GearPair,
    /// Its geometry (contact ratio, J, life).
    pub virtual_geometry: Geometry,
    /// A face wider than R / 3 or 10 m, a small shaft angle.
    pub warnings: Vec<String>,
}

impl BevelPair {
    /// The geometry, or why the pair cannot exist.
    pub fn geometry(&self) -> Result<BevelGeometry, String> {
        let m = self.module;
        if m.is_nan() || m <= 0.0 {
            return Err("the module must be positive".into());
        }
        if self.teeth.iter().any(|&z| z < 5) {
            return Err("a gear needs at least 5 teeth".into());
        }
        let s = self.shaft_angle;
        if !(5f64.to_radians()..=175f64.to_radians()).contains(&s) {
            return Err("the shaft angle must lie between 5° and 175°".into());
        }
        let [z1, z2] = self.teeth.map(f64::from);
        // tan γ1 = sin Σ / (z2/z1 + cos Σ).
        let g1 = s.sin().atan2(z2 / z1 + s.cos());
        let cone = [g1, s - g1];
        if cone[1] <= 0.0 {
            return Err("the cones do not close at this shaft angle".into());
        }
        let pitch = [z1 * m, z2 * m];
        let r = pitch[0] / (2.0 * g1.sin());
        let b = self.face;
        if b.is_nan() || b <= 0.0 {
            return Err("the face width must be positive".into());
        }
        if b >= r * 0.6 {
            return Err(format!(
                "the face width {b:.2} mm reaches past the middle of the cone (R = {r:.2} mm)"
            ));
        }
        let (ha, hf) = (ADDENDUM * m, DEDENDUM * m);
        let tip = [0, 1].map(|i| pitch[i] + 2.0 * ha * cone[i].cos());
        let root = [0, 1].map(|i| pitch[i] - 2.0 * hf * cone[i].cos());
        let face_cone = cone.map(|c| c + (ha / r).atan());
        let root_cone = cone.map(|c| c - (hf / r).atan());
        let virtual_teeth = [z1 / cone[0].cos(), z2 / cone[1].cos()];
        let rm = r - b / 2.0;
        let mean_module = m * rm / r;
        let mean_pitch = pitch.map(|d| d * rm / r);
        let apex = cone.map(|c| r * c.cos());
        let zv = virtual_teeth.map(|z| z.round().clamp(5.0, 1.0e6) as u32);
        let virtual_pair = GearPair {
            module: mean_module,
            pressure_angle: self.pressure_angle,
            teeth: zv,
            face: [b, b],
            ..GearPair::default()
        };
        let virtual_geometry = virtual_pair.geometry()?;
        let mut warnings = virtual_geometry.warnings.clone();
        if b > r / 3.0 + 1e-9 {
            warnings.push(format!(
                "the face width {b:.2} mm is more than a third of the cone distance ({:.2} mm)",
                r / 3.0
            ));
        }
        if b > 10.0 * m + 1e-9 {
            warnings.push(format!(
                "the face width is more than 10 modules ({:.1} mm)",
                10.0 * m
            ));
        }
        Ok(BevelGeometry {
            cone,
            pitch,
            cone_distance: r,
            tip,
            root,
            face_cone,
            root_cone,
            virtual_teeth,
            mean_cone_distance: rm,
            mean_module,
            mean_pitch,
            apex,
            virtual_pair,
            virtual_geometry,
            warnings,
        })
    }
}

/// The loads of the mesh for torque `t` (N·mm) on gear 1, at the middle of
/// the face: tangential Wt = 2 T / dm1, and on the pinion the radial
/// Wt tan α cos γ1 and the axial Wt tan α sin γ1 (towards its back).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BevelLoads {
    /// Tangential force, N.
    pub tangential: f64,
    /// Radial force on gear 1, N (axial on gear 2 at a right angle).
    pub radial: f64,
    /// Axial force on gear 1, N.
    pub axial: f64,
    /// Normal force Wt / cos α, N.
    pub normal: f64,
}

/// [`BevelLoads`] of torque `t` on gear 1.
pub fn loads(p: &BevelPair, g: &BevelGeometry, t: f64) -> BevelLoads {
    let wt = 2.0 * t / g.mean_pitch[0];
    let a = p.pressure_angle;
    BevelLoads {
        tangential: wt,
        radial: wt * a.tan() * g.cone[0].cos(),
        axial: wt * a.tan() * g.cone[0].sin(),
        normal: wt / a.cos(),
    }
}

/// Bending stress of gear `i` (eq. 53 on the virtual spur gear at the middle
/// of the face) and its J.
pub fn bending(
    g: &BevelGeometry,
    i: usize,
    wt: f64,
    f: &gear::BendingFactors,
    at_tip: bool,
) -> Result<(f64, f64), String> {
    let v = &g.virtual_pair;
    let j = gear::geometry_factor(v, &g.virtual_geometry, i, at_tip)?.j;
    let f = gear::BendingFactors { j, ..*f };
    Ok((gear::bending_stress(wt, v.face[i], v.module, &f), j))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn right_angle_pair() {
        let p = BevelPair {
            module: 4.0,
            teeth: [20, 40],
            ..BevelPair::default()
        };
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        // tan γ1 = z1 / z2 at Σ = 90°.
        assert!(close(g.cone[0].to_degrees(), 26.565_051, 1e-6));
        assert!(close(g.cone[1].to_degrees(), 63.434_949, 1e-6));
        assert!(close(g.cone_distance, 89.442_719, 1e-6));
        assert!(close(g.virtual_teeth[0], 22.360_680, 1e-6));
        assert!(close(g.virtual_teeth[1], 89.442_719, 1e-6));
        assert!(close(g.tip[0], 80.0 + 8.0 * g.cone[0].cos(), 1e-12));
        assert!(close(g.apex[0], 80.0, 1e-9), "{}", g.apex[0]);
        assert!(close(g.apex[1], 40.0, 1e-9));
        assert!(close(
            g.mean_module,
            4.0 * (89.442_719 - 10.0) / 89.442_719,
            1e-6
        ));
        assert_eq!(g.virtual_pair.teeth, [22, 89]);
    }

    #[test]
    fn other_shaft_angles() {
        // Equal gears at 60°: each cone 30°, R = d / (2 sin 30°) = d.
        let p = BevelPair {
            module: 2.0,
            teeth: [20, 20],
            shaft_angle: 60f64.to_radians(),
            face: 8.0,
            ..BevelPair::default()
        };
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        assert!(close(g.cone[0].to_degrees(), 30.0, 1e-9));
        assert!(close(g.cone_distance, 40.0, 1e-9));
        // Cones always add up to the shaft angle.
        for s in [30.0f64, 75.0, 120.0] {
            let p = BevelPair {
                shaft_angle: s.to_radians(),
                ..BevelPair::default()
            };
            let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
            assert!(close(g.cone[0] + g.cone[1], s.to_radians(), 1e-12));
            // Both cones meet at one apex: R sin γ = d / 2 for each.
            assert!(close(
                g.cone_distance * g.cone[1].sin(),
                g.pitch[1] / 2.0,
                1e-9
            ));
        }
    }

    #[test]
    fn loads_and_stress() {
        let p = BevelPair::default();
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        let l = loads(&p, &g, 100_000.0);
        assert!(close(l.tangential, 2.0e5 / g.mean_pitch[0], 1e-12));
        // At 90° the pinion's axial force is the gear's radial one.
        let a = p.pressure_angle;
        assert!(close(
            l.axial,
            l.tangential * a.tan() * g.cone[0].sin(),
            1e-12
        ));
        let f = gear::BendingFactors::default();
        let (s1, j1) = bending(&g, 0, l.tangential, &f, false).unwrap_or_else(|e| panic!("{e}"));
        let (s2, j2) = bending(&g, 1, l.tangential, &f, false).unwrap_or_else(|e| panic!("{e}"));
        // The pinion's tooth is the weaker one, the stress follows eq. 53.
        assert!(j1 < j2 && s1 > s2, "{j1} {j2}");
        let v = &g.virtual_pair;
        let expect =
            l.tangential / v.face[0] / v.module / j1 * gear::size_factor(v.module) * f.km / f.kv;
        assert!(close(s1, expect, 1e-12));
    }

    #[test]
    fn refusals() {
        let bad = |p: BevelPair| p.geometry().is_err();
        assert!(bad(BevelPair {
            teeth: [4, 40],
            ..BevelPair::default()
        }));
        assert!(bad(BevelPair {
            face: 60.0,
            ..BevelPair::default()
        }));
        assert!(bad(BevelPair {
            shaft_angle: 0.0,
            ..BevelPair::default()
        }));
        let wide = BevelPair {
            face: 30.0,
            ..BevelPair::default()
        };
        assert!(
            !wide
                .geometry()
                .unwrap_or_else(|e| panic!("{e}"))
                .warnings
                .is_empty()
        );
    }
}
