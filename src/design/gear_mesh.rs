//! Bevel gears, worms and worm gears as parts (spec 6.2-design-calculators
//! §3.4c, §3.4d): their surfaces as triangles embedded as one mesh body (an
//! Import of OBJ text, like the spring model), no sketch and no Boolean — a
//! bevel tooth converges on the cones' apex and a worm's thread is a helix,
//! both slow or refused as kernel lofts and sweeps of a whole gear.
//!
//! Every body is a ring of closed loops ("rings") along its axis, its bore
//! (or a point on the axis) closing it; the triangles face outwards (the
//! volume's sign is checked). The tooth outlines are those of
//! `gear::tooth_side` (the rack-generated involute with its fillet).

use std::f64::consts::TAU;

use super::bevel::{BevelGeometry, BevelPair, DEDENDUM};
use super::gear::{GearPair, tooth_side};
use super::worm::{WormGeometry, WormPair, thread_radius};
use crate::part::PartDocument;

/// Positions and triangles.
pub type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

/// The closed body swept by `rings` (each a closed loop, all of one length,
/// in order along the body): with `bore` rings (as many points each) it is a
/// tube whose hole they line, else each end is closed by a fan about its
/// loop's centre. Triangles face outwards.
pub fn ring_solid(rings: &[Vec<[f64; 3]>], bore: Option<&[Vec<[f64; 3]>]>) -> Result<Mesh, String> {
    let n = rings.first().map_or(0, Vec::len);
    if rings.len() < 2 || n < 3 {
        return Err("a body needs two loops of three points at least".into());
    }
    let mut loops: Vec<&Vec<[f64; 3]>> = rings.iter().collect();
    if let Some(b) = bore {
        if b.len() < 2 {
            return Err("a bore needs two loops".into());
        }
        loops.extend(b.iter().rev());
    }
    if loops.iter().any(|r| r.len() != n) {
        return Err("the loops have different numbers of points".into());
    }
    let mut pos: Vec<[f64; 3]> = loops.iter().flat_map(|r| r.iter().copied()).collect();
    let at = |k: usize, j: usize| (k * n + j % n) as u32;
    let mut tri = Vec::new();
    let count = loops.len();
    let quads = if bore.is_some() { count } else { count - 1 };
    for k in 0..quads {
        let k1 = (k + 1) % count;
        for j in 0..n {
            let (a, b, c, d) = (at(k, j), at(k1, j), at(k1, j + 1), at(k, j + 1));
            tri.push([a, b, c]);
            tri.push([a, c, d]);
        }
    }
    if bore.is_none() {
        let centre = |r: &Vec<[f64; 3]>| {
            let s = r
                .iter()
                .fold([0.0; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
            [s[0] / n as f64, s[1] / n as f64, s[2] / n as f64]
        };
        let (first, last) = (centre(&rings[0]), centre(&rings[rings.len() - 1]));
        let cf = pos.len() as u32;
        pos.push(first);
        let cl = pos.len() as u32;
        pos.push(last);
        let end = count - 1;
        for j in 0..n {
            tri.push([cf, at(0, j), at(0, j + 1)]);
            tri.push([at(end, j), cl, at(end, j + 1)]);
        }
    }
    if volume(&pos, &tri) < 0.0 {
        for t in &mut tri {
            t.swap(1, 2);
        }
    }
    Ok((pos, tri))
}

/// The enclosed volume (signed: positive when the triangles face out).
pub fn volume(pos: &[[f64; 3]], tri: &[[u32; 3]]) -> f64 {
    let o = pos.first().copied().unwrap_or([0.0; 3]);
    let p = |i: u32| {
        let v = pos[i as usize];
        [v[0] - o[0], v[1] - o[1], v[2] - o[2]]
    };
    tri.iter()
        .map(|t| {
            let (a, b, c) = (p(t[0]), p(t[1]), p(t[2]));
            let cr = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            (a[0] * cr[0] + a[1] * cr[1] + a[2] * cr[2]) / 6.0
        })
        .sum()
}

/// A part holding `mesh` as its one body, named `name`.
pub fn mesh_part(name: &str, mesh: &Mesh) -> Result<PartDocument, String> {
    use crate::part::body_op::{BodyOp, BodyOpFeature};
    use crate::part::import::{ImportOp, mesh_text};
    let (pos, tri) = mesh;
    let obj = super::spring_model::obj_text(pos, tri);
    let text = mesh_text(obj.as_bytes(), "gear.obj", 1.0)?;
    let mut part = PartDocument::default();
    part.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        name, text,
    ))))
    .map_err(|e| e.to_string())?;
    Ok(part)
}

/// The tooth outline of a gear of `teeth` teeth as (height above the pitch
/// circle, half the tooth's arc length) from the root to the tip, read from
/// the spur gear of that module and count.
fn outline(
    module: f64,
    teeth: u32,
    pressure: f64,
    steps: u32,
) -> Result<(Vec<(f64, f64)>, f64), String> {
    let pair = GearPair {
        module,
        pressure_angle: pressure,
        teeth: [teeth.max(5), teeth.max(5)],
        ..GearPair::default()
    };
    let g = pair.geometry()?;
    let (side, ..) = tooth_side(&pair, &g, 0, steps)?;
    let rp = g.pitch[0] / 2.0;
    Ok((side.iter().map(|&(r, psi)| (r - rp, r * psi)).collect(), rp))
}

/// One loop round a gear of `z` teeth: each tooth's sides at radius
/// `radius(h)` and turned by `twist`, `point` placing (ρ, angle, h) in space.
fn gear_loop(
    z: u32,
    side: &[(f64, f64)],
    radius: impl Fn(f64) -> f64,
    point: impl Fn(f64, f64, f64) -> [f64; 3],
    twist: f64,
) -> Vec<[f64; 3]> {
    let mut out = Vec::with_capacity(z as usize * side.len() * 2);
    for t in 0..z {
        let c = TAU * f64::from(t) / f64::from(z) + twist;
        for &(h, s) in side {
            let rho = radius(h);
            out.push(point(rho, c - s / rho, h));
        }
        for &(h, s) in side.iter().rev() {
            let rho = radius(h);
            out.push(point(rho, c + s / rho, h));
        }
    }
    out
}

/// Bore loops at the angles of `outer`'s points (radius `r`) at heights `zs`.
fn bore_loops(outer: &[[f64; 3]], r: f64, zs: &[f64]) -> Vec<Vec<[f64; 3]>> {
    zs.iter()
        .map(|&z| {
            outer
                .iter()
                .map(|p| {
                    let a = p[1].atan2(p[0]);
                    [r * a.cos(), r * a.sin(), z]
                })
                .collect()
        })
        .collect()
}

/// Gear `i` of a straight bevel pair: its axis +Z, the back pitch circle on
/// z = 0, the apex at z = R cos γ; a tooth centred on +X. The tooth outline
/// of the virtual spur gear (Tredgold) lies on the back cone; every point
/// runs straight towards the apex down to the face width. `bore` 0: none.
pub fn bevel_part(
    p: &BevelPair,
    g: &BevelGeometry,
    i: usize,
    bore: f64,
) -> Result<PartDocument, String> {
    let i = i.min(1);
    let z = p.teeth[i];
    let zv = g.virtual_teeth[i].round().max(5.0) as u32;
    let (side, _) = outline(p.module, zv, p.pressure_angle, 16)?;
    let (r, gam, apex) = (g.pitch[i] / 2.0, g.cone[i], g.apex[i]);
    let back = gear_loop(
        z,
        &side,
        |h| r + h * gam.cos(),
        |rho, a, h| [rho * a.cos(), rho * a.sin(), h * gam.sin()],
        0.0,
    );
    let k = (g.cone_distance - p.face) / g.cone_distance;
    let front: Vec<[f64; 3]> = back
        .iter()
        .map(|q| [k * q[0], k * q[1], apex + k * (q[2] - apex)])
        .collect();
    // Below the teeth, a plain circle on the back cone (and its copy at the
    // small end): the end faces run from the teeth to it, then flat to the
    // axis or the bore, so no fan crosses the teeth.
    let hc = -(DEDENDUM + 0.25) * p.module;
    let (rc, zc) = (r + hc * gam.cos(), hc * gam.sin());
    let circle: Vec<[f64; 3]> = back
        .iter()
        .map(|q| {
            let a = q[1].atan2(q[0]);
            [rc * a.cos(), rc * a.sin(), zc]
        })
        .collect();
    let small = |q: &[f64; 3]| [k * q[0], k * q[1], apex + k * (q[2] - apex)];
    let circle_front: Vec<[f64; 3]> = circle.iter().map(small).collect();
    let (z_back, z_front) = (zc, apex + k * (zc - apex));
    let rings = [circle, back, front, circle_front];
    let mesh = if bore > 0.0 {
        let front_root = k * rc;
        if bore / 2.0 >= front_root - 0.5 {
            return Err(format!(
                "the bore (Ø{bore:.2}) must be smaller than the root at the small end (Ø{:.2})",
                2.0 * front_root
            ));
        }
        let b = bore_loops(&rings[0], bore / 2.0, &[z_back, z_front]);
        ring_solid(&rings, Some(&b))?
    } else {
        ring_solid(&rings, None)?
    };
    mesh_part(&format!("Bevel Gear {}", i + 1), &mesh)
}

/// The worm: its axis +Z, the thread from z = 0 to its length, a thread's
/// middle on +X at the length's middle. `bore` 0: none.
pub fn worm_part(p: &WormPair, g: &WormGeometry, bore: f64) -> Result<PartDocument, String> {
    let around = 72usize;
    let px = g.axial_pitch;
    let per_pitch = 24.0;
    let steps = ((g.length / px * per_pitch).ceil() as usize).max(2);
    let hand = if p.right_hand { 1.0 } else { -1.0 };
    let mid = g.length / 2.0;
    let rings: Vec<Vec<[f64; 3]>> = (0..=steps)
        .map(|s| {
            let z = g.length * s as f64 / steps as f64;
            (0..around)
                .map(|j| {
                    let t = TAU * j as f64 / around as f64;
                    let u = z - mid - hand * g.lead * t / TAU;
                    let r = thread_radius(p, g, u);
                    [r * t.cos(), r * t.sin(), z]
                })
                .collect()
        })
        .collect();
    let mesh = if bore > 0.0 {
        if bore >= g.root[0] - 1.0 {
            return Err(format!(
                "the bore (Ø{bore:.2}) must be smaller than the worm's root (Ø{:.2})",
                g.root[0]
            ));
        }
        let b = bore_loops(&rings[0], bore / 2.0, &[0.0, g.length]);
        ring_solid(&rings, Some(&b))?
    } else {
        ring_solid(&rings, None)?
    };
    mesh_part("Worm", &mesh)
}

/// The worm gear: its axis +Z, the face from z = 0 to its width, a tooth
/// centred on +X at the face's middle, the teeth leaning by the worm's lead
/// angle (helical, the hand of the worm). The throat round the worm is not
/// modelled. `bore` 0: none.
pub fn wheel_part(p: &WormPair, g: &WormGeometry, bore: f64) -> Result<PartDocument, String> {
    let (side, rp) = outline(p.module, p.teeth, p.pressure_angle, 16)?;
    let hand = if p.right_hand { 1.0 } else { -1.0 };
    let layers = 9usize;
    let rings: Vec<Vec<[f64; 3]>> = (0..layers)
        .map(|s| {
            let z = p.face * s as f64 / (layers - 1) as f64;
            let twist = hand * (z - p.face / 2.0) * g.lead_angle.tan() / rp;
            gear_loop(
                p.teeth,
                &side,
                |h| rp + h,
                |rho, a, _| [rho * a.cos(), rho * a.sin(), z],
                twist,
            )
        })
        .collect();
    let mesh = if bore > 0.0 {
        if bore >= g.root[1] - 1.0 {
            return Err(format!(
                "the bore (Ø{bore:.2}) must be smaller than the root circle (Ø{:.2})",
                g.root[1]
            ));
        }
        let b = bore_loops(&rings[0], bore / 2.0, &[0.0, p.face]);
        ring_solid(&rings, Some(&b))?
    } else {
        ring_solid(&rings, None)?
    };
    mesh_part("Worm Gear", &mesh)
}

/// The bevel gear's volume between its two loops, as a check: the frustum of
/// the pitch cone's ring between the back and the small end would be
/// π/3·h·(R1² + R1 R2 + R2²) for a solid cone frustum.
#[cfg(test)]
fn frustum(r1: f64, r2: f64, h: f64) -> f64 {
    std::f64::consts::PI / 3.0 * h * (r1 * r1 + r1 * r2 + r2 * r2)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// The part regenerated without a sick feature: its body's volume.
    fn built_volume(mut p: PartDocument) -> f64 {
        p.regenerate().unwrap_or_else(|e| panic!("regenerate: {e}"));
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        p.exact_bodies
            .0
            .first()
            .and_then(|b| b.volume_at(1e-3))
            .unwrap_or(0.0)
    }

    #[test]
    fn a_cylinder_of_rings() {
        let ring = |z: f64, r: f64| -> Vec<[f64; 3]> {
            (0..360)
                .map(|j| {
                    let a = TAU * j as f64 / 360.0;
                    [r * a.cos(), r * a.sin(), z]
                })
                .collect()
        };
        let (pos, tri) =
            ring_solid(&[ring(0.0, 10.0), ring(5.0, 10.0)], None).unwrap_or_else(|e| panic!("{e}"));
        let v = volume(&pos, &tri);
        assert!((v - PI * 100.0 * 5.0).abs() < 0.5, "{v}");
        let bore = [ring(0.0, 4.0), ring(5.0, 4.0)];
        let (pos, tri) = ring_solid(&[ring(0.0, 10.0), ring(5.0, 10.0)], Some(&bore))
            .unwrap_or_else(|e| panic!("{e}"));
        let v = volume(&pos, &tri);
        assert!((v - PI * 84.0 * 5.0).abs() < 0.5, "{v}");
        // Each edge used twice, once each way: closed and oriented.
        let mut edges = std::collections::HashMap::new();
        for t in &tri {
            for k in 0..3 {
                *edges.entry((t[k], t[(k + 1) % 3])).or_insert(0) += 1;
            }
        }
        assert!(
            edges
                .iter()
                .all(|(&(a, b), &n)| n == 1 && edges.get(&(b, a)) == Some(&1))
        );
    }

    #[test]
    fn bevel_gear_lies_between_its_cones() {
        let p = BevelPair::default();
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        for i in 0..2 {
            let part = bevel_part(&p, &g, i, 12.0).unwrap_or_else(|e| panic!("{e}"));
            assert!(built_volume(part) > 0.0);
        }
        // The mesh's volume: between the frustum of the root cone and that
        // of the tip cone (both from the back loop to the small end).
        let zv = g.virtual_teeth[0].round() as u32;
        let (side, _) =
            outline(p.module, zv, p.pressure_angle, 16).unwrap_or_else(|e| panic!("{e}"));
        let r = g.pitch[0] / 2.0;
        let gam = g.cone[0];
        let back = gear_loop(
            p.teeth[0],
            &side,
            |h| r + h * gam.cos(),
            |rho, a, h| [rho * a.cos(), rho * a.sin(), h * gam.sin()],
            0.0,
        );
        let k = (g.cone_distance - p.face) / g.cone_distance;
        let apex = g.apex[0];
        let front: Vec<[f64; 3]> = back
            .iter()
            .map(|q| [k * q[0], k * q[1], apex + k * (q[2] - apex)])
            .collect();
        let (pos, tri) = ring_solid(&[back, front], None).unwrap_or_else(|e| panic!("{e}"));
        let v = volume(&pos, &tri);
        let h = (1.0 - k) * apex;
        let (ra, rf) = (g.tip[0] / 2.0, g.root[0] / 2.0);
        assert!(
            v > frustum(rf, k * rf, h) && v < frustum(ra, k * ra, h),
            "{v}"
        );
    }

    #[test]
    fn worm_and_wheel_parts() {
        let p = WormPair::default();
        let g = p.geometry().unwrap_or_else(|e| panic!("{e}"));
        for part in [
            worm_part(&p, &g, 10.0).unwrap_or_else(|e| panic!("{e}")),
            wheel_part(&p, &g, 20.0).unwrap_or_else(|e| panic!("{e}")),
            worm_part(
                &WormPair {
                    right_hand: false,
                    starts: 2,
                    ..p
                },
                &g,
                0.0,
            )
            .unwrap_or_else(|e| panic!("{e}")),
        ] {
            assert!(built_volume(part) > 0.0);
        }
        // The worm's thread volume: half of each axial pitch between root and
        // tip is thread, so the body lies between the root and tip cylinders.
        let around = 72usize;
        let rings: Vec<Vec<[f64; 3]>> = (0..=240)
            .map(|s| {
                let z = g.length * s as f64 / 240.0;
                (0..around)
                    .map(|j| {
                        let t = TAU * j as f64 / around as f64;
                        let r = thread_radius(&p, &g, z - g.lead * t / TAU);
                        [r * t.cos(), r * t.sin(), z]
                    })
                    .collect()
            })
            .collect();
        let (pos, tri) = ring_solid(&rings, None).unwrap_or_else(|e| panic!("{e}"));
        let v = volume(&pos, &tri);
        let cyl = |d: f64| PI * d * d / 4.0 * g.length;
        assert!(v > cyl(g.root[0]) && v < cyl(g.tip[0]), "{v}");
        // Refusals: a bore through the root.
        assert!(worm_part(&p, &g, g.root[0]).is_err());
        assert!(wheel_part(&p, &g, g.root[1]).is_err());
    }
}
