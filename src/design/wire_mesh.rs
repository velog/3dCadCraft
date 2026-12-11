//! Triangle meshes of wire and turned shapes for the spring models (spec
//! 6.2-design-calculators §3.5b): a round wire along any centre line (a tube
//! of rings square to the line, carried along by rotation-minimising frames,
//! closed by flat discs at its ends) and a closed section turned about the
//! Z axis. The springs are embedded in their parts as mesh bodies (one Import
//! feature, `part::import`): no sketch, no sweep, no Boolean — a swept coil
//! with a changing pitch took the kernel about 15 s.

use std::f64::consts::TAU;

use super::spring_model::Mesh;

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, s: f64) -> V3 {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l > 0.0 { mul(a, 1.0 / l) } else { a }
}

/// The centre line without points closer than `eps` to the one before.
fn clean(path: &[V3], eps: f64) -> Vec<V3> {
    let mut out: Vec<V3> = Vec::with_capacity(path.len());
    for &p in path {
        if out
            .last()
            .is_none_or(|&q| dot(sub(p, q), sub(p, q)).sqrt() > eps)
        {
            out.push(p);
        }
    }
    out
}

/// A round wire of `radius` along centre line `path` (at least two distinct
/// points): rings of `around` points square to the line, the first ring's
/// frame carried along by the double-reflection rule (rotation-minimising,
/// so the wire does not twist), closed by a disc at each end. Triangles
/// counter-clockwise seen from outside.
pub fn tube(path: &[V3], radius: f64, around: usize) -> Result<Mesh, String> {
    let around = around.max(3);
    let p = clean(path, radius * 1e-6);
    if p.len() < 2 || radius.is_nan() || radius <= 0.0 {
        return Err("the wire's centre line is too short".into());
    }
    let n = p.len();
    // Tangents: the mean of the neighbouring segments' directions.
    let t: Vec<V3> = (0..n)
        .map(|i| {
            let a = if i > 0 {
                unit(sub(p[i], p[i - 1]))
            } else {
                [0.0; 3]
            };
            let b = if i + 1 < n {
                unit(sub(p[i + 1], p[i]))
            } else {
                [0.0; 3]
            };
            unit(add(a, b))
        })
        .collect();
    // The first frame: any normal square to the first tangent.
    let seed = if t[0][2].abs() < 0.9 {
        [0.0, 0.0, 1.0]
    } else {
        [1.0, 0.0, 0.0]
    };
    let mut r = unit(cross(t[0], seed));
    let mut frames = Vec::with_capacity(n);
    frames.push(r);
    for i in 0..n - 1 {
        // Double reflection (Wang, Jüttler, Zheng, Liu 2008).
        let v1 = sub(p[i + 1], p[i]);
        let c1 = dot(v1, v1);
        let rl = sub(r, mul(v1, 2.0 * dot(v1, r) / c1));
        let tl = sub(t[i], mul(v1, 2.0 * dot(v1, t[i]) / c1));
        let v2 = sub(t[i + 1], tl);
        let c2 = dot(v2, v2);
        r = if c2 > 1e-24 {
            sub(rl, mul(v2, 2.0 * dot(v2, rl) / c2))
        } else {
            rl
        };
        // Square to the tangent again against rounding.
        r = unit(sub(r, mul(t[i + 1], dot(r, t[i + 1]))));
        frames.push(r);
    }
    let mut pos = Vec::with_capacity(n * around + 2);
    for i in 0..n {
        let u = frames[i];
        let w = cross(t[i], u);
        for j in 0..around {
            let a = TAU * j as f64 / around as f64;
            pos.push(add(
                p[i],
                add(mul(u, radius * a.cos()), mul(w, radius * a.sin())),
            ));
        }
    }
    let at = |i: usize, j: usize| (i * around + j % around) as u32;
    let mut tri = Vec::with_capacity(2 * n * around);
    for i in 0..n - 1 {
        for j in 0..around {
            let (a, b, c, d) = (at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1));
            // u → w turns counter-clockwise about t: this order faces out.
            tri.push([a, c, b]);
            tri.push([a, d, c]);
        }
    }
    for (i, start) in [(0usize, true), (n - 1, false)] {
        let ci = pos.len() as u32;
        pos.push(p[i]);
        for j in 0..around {
            let (a, b) = (at(i, j), at(i, j + 1));
            tri.push(if start { [ci, b, a] } else { [ci, a, b] });
        }
    }
    Ok((pos, tri))
}

/// A closed section `rz` (points (r, z), r > 0, counter-clockwise in the
/// (r, z) plane) turned a whole turn about the Z axis in `segments` steps.
pub fn revolve(rz: &[[f64; 2]], segments: usize) -> Result<Mesh, String> {
    let segments = segments.max(8);
    let m = rz.len();
    if m < 3 || rz.iter().any(|q| q[0].is_nan() || q[0] <= 0.0) {
        return Err("the section must lie off the axis".into());
    }
    let mut pos = Vec::with_capacity(m * segments);
    for k in 0..segments {
        let a = TAU * k as f64 / segments as f64;
        let (c, s) = (a.cos(), a.sin());
        for q in rz {
            pos.push([q[0] * c, q[0] * s, q[1]]);
        }
    }
    let at = |k: usize, i: usize| ((k % segments) * m + i % m) as u32;
    let mut tri = Vec::with_capacity(2 * m * segments);
    for k in 0..segments {
        for i in 0..m {
            let (a, b, c, d) = (at(k, i), at(k, i + 1), at(k + 1, i + 1), at(k + 1, i));
            tri.push([a, c, b]);
            tri.push([a, d, c]);
        }
    }
    Ok((pos, tri))
}

/// Several meshes as one.
pub fn join(parts: Vec<Mesh>) -> Mesh {
    let mut pos = Vec::new();
    let mut tri = Vec::new();
    for (p, t) in parts {
        let base = pos.len() as u32;
        pos.extend(p);
        tri.extend(t.into_iter().map(|t| t.map(|i| i + base)));
    }
    (pos, tri)
}

/// The signed volume of a closed mesh (tetrahedra from the origin); positive
/// when its triangles face out.
pub fn volume((pos, tri): &Mesh) -> f64 {
    tri.iter()
        .map(|t| {
            let [a, b, c] = t.map(|i| pos[i as usize]);
            dot(a, cross(b, c)) / 6.0
        })
        .sum()
}

/// A mesh as a part: one Import feature of a mesh body named `name`, no
/// sketch, no Boolean.
pub fn mesh_part(name: &str, mesh: &Mesh) -> Result<crate::part::PartDocument, String> {
    use crate::part::body_op::{BodyOp, BodyOpFeature};
    use crate::part::import::{ImportOp, mesh_text};
    let text = mesh_text(
        super::spring_model::obj_text(&mesh.0, &mesh.1).as_bytes(),
        "spring.obj",
        1.0,
    )?;
    let mut part = crate::part::PartDocument::default();
    part.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        name, text,
    ))))
    .map_err(|e| e.to_string())?;
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    /// A straight wire: π r² L within the facets' loss; a ring of wire:
    /// Pappus, 2π R · π r²; both face out.
    #[test]
    fn tube_volumes() {
        let line: Vec<V3> = (0..=10).map(|k| [0.0, 0.0, k as f64 * 5.0]).collect();
        let v = volume(&tube(&line, 1.0, 48).unwrap());
        let want = PI * 50.0;
        assert!(v > 0.0 && (v - want).abs() / want < 0.01, "{v}");
        let ring: Vec<V3> = (0..=400)
            .map(|k| {
                let a = TAU * k as f64 / 400.0;
                [20.0 * a.cos(), 20.0 * a.sin(), 0.0]
            })
            .collect();
        let v = volume(&tube(&ring, 2.0, 48).unwrap());
        let want = TAU * 20.0 * PI * 4.0;
        assert!(v > 0.0 && (v - want).abs() / want < 0.01, "{v} vs {want}");
        assert!(tube(&[[0.0; 3], [0.0; 3]], 1.0, 8).is_err());
    }

    /// A stretched wire keeps its point count; its part must still get a new
    /// body signature, or the display cache shows the old shape.
    #[test]
    fn stretched_mesh_has_a_new_signature() {
        let wire = |len: f64| -> Vec<V3> { (0..=10).map(|k| [0.0, 0.0, k as f64 * len]).collect() };
        let a = mesh_part("A", &tube(&wire(5.0), 1.0, 16).unwrap()).unwrap();
        let b = mesh_part("A", &tube(&wire(7.0), 1.0, 16).unwrap()).unwrap();
        assert_ne!(a.body_signature(), b.body_signature());
    }

    /// A turned rectangle: π (Ro² − Ri²) h; it faces out.
    #[test]
    fn revolved_ring() {
        let m = revolve(&[[10.0, 0.0], [20.0, 0.0], [20.0, 3.0], [10.0, 3.0]], 256).unwrap();
        let v = volume(&m);
        let want = PI * (400.0 - 100.0) * 3.0;
        assert!(v > 0.0 && (v - want).abs() / want < 0.001, "{v}");
        assert!(revolve(&[[0.0, 0.0], [1.0, 0.0], [1.0, 1.0]], 16).is_err());
    }
}
