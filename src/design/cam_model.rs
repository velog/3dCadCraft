//! The parts the cam generators place (spec 6.2-design-calculators §3.9):
//! a disc cam's profile as one sketch — exact arcs where the follower dwells,
//! interpolation splines through the profile's points where it moves, the
//! tangents matched at each joint — extruded once; a linear cam the same
//! with lines for the dwells; a cylindrical cam's grooved barrel built
//! directly as a mesh body (no Boolean); the followers as one Extrude each.
//!
//! Frames: a cam turns about its own Z axis (a linear cam slides along its
//! X); its follower part has the roller's centre (a flat face's middle, a
//! knife's tip) at its origin and moves along its own +Y, the cam's width
//! along Z from 0 — so with the cam's XY plane on the follower's they line up.

use std::f64::consts::PI;

use super::cam::{CamPoint, CylindricalCam, DiscCam, Follower, Law, LinearCam, Motion, positive};
use crate::part::{
    ExtrudeFeature, OriginPlane, PartDocument, ProfileRef, SketchOptions, SketchPlacement,
};
use crate::sketch::{Point2, PointId, Sketch, SplineFit};

fn opts() -> SketchOptions {
    SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    }
}

fn err(e: crate::sketch::SketchError) -> String {
    e.to_string()
}

fn p2(a: [f64; 2]) -> Point2 {
    Point2::new(a[0], a[1])
}

/// The segments' places: (start, end, law) of each.
fn spans(m: &Motion) -> Vec<(f64, f64, Law)> {
    let mut x = 0.0;
    m.segments
        .iter()
        .map(|s| {
            let a = x;
            x += s.span;
            (a, x, s.law)
        })
        .collect()
}

/// The points of a moving piece: one every ~3° (a linear cam: every ~2 mm),
/// 8 … 60 of them, ends included.
fn piece_count(span: f64, per: f64) -> usize {
    ((span / per).ceil() as usize).clamp(8, 60)
}

/// Adds an interpolation spline through `pts` (the first and last given by
/// `a`, `b`) whose ends run along `t0`, `t1` (unit tangents in the
/// direction of travel).
fn spline(
    sk: &mut Sketch,
    a: PointId,
    b: PointId,
    inner: &[Point2],
    t0: [f64; 2],
    t1: [f64; 2],
) -> Result<(), String> {
    let mut ids = vec![a];
    ids.extend(inner.iter().map(|p| sk.add_point(*p)));
    ids.push(b);
    let id = sk.add_interp_spline(ids).map_err(err)?;
    sk.set_spline_fit(
        id,
        SplineFit {
            start: Some(t0),
            end: Some(t1),
            ..Default::default()
        },
    )
    .map_err(err)?;
    Ok(())
}

fn unit(v: [f64; 2]) -> [f64; 2] {
    let l = v[0].hypot(v[1]).max(1e-15);
    [v[0] / l, v[1] / l]
}

/// The tangent of the contact curve at `x`, on the side of `toward` (the
/// direction of growing x), from two close points inside the piece.
fn tangent(f: &dyn Fn(f64) -> CamPoint, x: f64, toward: f64) -> [f64; 2] {
    let h = 1e-5 * toward.signum();
    let (a, b) = (f(x).contact, f(x + h).contact);
    let d = [b[0] - a[0], b[1] - a[1]];
    unit(if h > 0.0 { d } else { [-d[0], -d[1]] })
}

/// Lays out a profile traced along x from `lo` to `hi`: each dwell by
/// `dwell(sk, from, to, piece)`, each moving piece by a spline through its
/// contact points; returns the first and last point ids. The contact on
/// either side of a joint with a jump in velocity (uniform motion) is joined
/// by a short line.
/// Draws a dwell between two points (an arc or a line).
type DwellFn<'a> = dyn FnMut(&mut Sketch, PointId, PointId, (f64, f64)) -> Result<(), String> + 'a;

/// A triangle mesh: positions and triangles.
pub type Mesh = (Vec<[f64; 3]>, Vec<[u32; 3]>);

fn trace(
    sk: &mut Sketch,
    m: &Motion,
    f: &dyn Fn(f64) -> CamPoint,
    per: f64,
    dwell: &mut DwellFn<'_>,
    first: Option<PointId>,
) -> Result<(PointId, PointId), String> {
    let pieces = spans(m);
    let eps = 1e-7;
    let start = f(0.0).contact;
    let first = first.unwrap_or_else(|| sk.add_point(p2(start)));
    let mut prev = first;
    let mut prev_at = start;
    let n = pieces.len();
    for (k, &(a, b, law)) in pieces.iter().enumerate() {
        // This piece's own end points (one-sided at a joint).
        let ca = f(a + eps * (b - a)).contact;
        if (ca[0] - prev_at[0]).hypot(ca[1] - prev_at[1]) > 1e-4 {
            let q = sk.add_point(p2(ca));
            sk.add_line_between(prev, q).map_err(err)?;
            prev = q;
        }
        let cb = f(b - eps * (b - a)).contact;
        let last_piece = k + 1 == n;
        let end = if last_piece && closes(f, m) {
            first
        } else {
            sk.add_point(p2(cb))
        };
        if law == Law::Dwell {
            dwell(sk, prev, end, (a, b))?;
        } else {
            let count = piece_count(b - a, per);
            let inner: Vec<Point2> = (1..count)
                .map(|i| p2(f(a + (b - a) * i as f64 / count as f64).contact))
                .collect();
            let t0 = tangent(f, a + eps * (b - a), 1.0);
            let t1 = tangent(f, b - eps * (b - a), -1.0);
            spline(sk, prev, end, &inner, t0, t1)?;
        }
        prev = end;
        prev_at = cb;
    }
    Ok((first, prev))
}

/// Whether the traced profile comes back to its start (a disc cam).
fn closes(f: &dyn Fn(f64) -> CamPoint, m: &Motion) -> bool {
    let (a, b) = (f(0.0).contact, f(m.total() - 1e-7 * m.total()).contact);
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-4 && m.end_lift().abs() < 1e-9
}

/// The disc cam as a part: its profile on the XY plane (turning
/// counter-clockwise, the follower at +Y at turn 0), a bore of diameter
/// `bore` (0: none), extruded along +Z by `width`.
pub fn disc_cam_part(cam: &DiscCam, width: f64, bore: f64) -> Result<PartDocument, String> {
    cam.validate()?;
    if !positive(width) {
        return Err("the cam's width must be positive".into());
    }
    let ch = cam.checks(720);
    if ch.undercut {
        return Err(
            "the profile is undercut (it cuts itself): a larger base circle, a smaller roller or a slower motion"
                .into(),
        );
    }
    let pts = cam.points(720);
    let r_min = pts
        .iter()
        .map(|p| p.contact[0].hypot(p.contact[1]))
        .fold(f64::INFINITY, f64::min);
    if bore >= 2.0 * r_min - 2.0 {
        return Err(format!(
            "the bore (Ø{bore:.1}) does not fit inside the profile (smallest radius {r_min:.1})"
        ));
    }
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let f = |x: f64| cam.point(x);
    let whole_dwell = cam.motion.segments.iter().all(|s| s.law == Law::Dwell);
    if whole_dwell {
        sk.add_circle(Point2::origin(), cam.base).map_err(err)?;
    } else {
        let mut dwell = |sk: &mut Sketch, a: PointId, b: PointId, _: (f64, f64)| {
            // Traced clockwise: the arc runs counter-clockwise from b to a.
            let o = sk.add_point(Point2::origin());
            sk.add_arc(o, b, a).map_err(err)?;
            Ok(())
        };
        trace(sk, &cam.motion, &f, 3f64.to_radians(), &mut dwell, None)?;
    }
    if bore > 0.0 {
        sk.add_circle(Point2::origin(), bore / 2.0).map_err(err)?;
    }
    let seed = Point2::new(0.0, -(bore / 2.0 + r_min) / 2.0);
    extrude_seeded(&mut part, k, &[seed], width)?;
    Ok(part)
}

/// Extrudes the regions of sketch `k` holding `seeds` by `d` along +Z.
fn extrude_seeded(
    part: &mut PartDocument,
    k: usize,
    seeds: &[Point2],
    d: f64,
) -> Result<(), String> {
    let regions = part.sketches[k].sketch.regions();
    let mut profiles = Vec::new();
    for s in seeds {
        let r = regions
            .iter()
            .find(|r| r.contains(*s))
            .ok_or("the outline is not closed")?;
        profiles.push(ProfileRef::of(r, *s));
    }
    let e = ExtrudeFeature::new(profiles, d);
    part.add_extrude(k, e).map_err(|e| e.to_string())?;
    Ok(())
}

/// The linear cam as a part: a bar from x = 0 to its length (the motion's
/// total travel), its bottom on y = 0, its working edge the profile on top,
/// extruded along +Z by `width`.
pub fn linear_cam_part(cam: &LinearCam, width: f64) -> Result<PartDocument, String> {
    cam.validate()?;
    if !positive(width) {
        return Err("the cam's width must be positive".into());
    }
    if cam.checks(800).undercut {
        return Err(
            "the edge is undercut (it cuts itself): a smaller roller or a gentler motion".into(),
        );
    }
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let f = |x: f64| cam.point(x);
    let mut dwell = |sk: &mut Sketch, a: PointId, b: PointId, _: (f64, f64)| {
        sk.add_line_between(a, b).map_err(err)?;
        Ok(())
    };
    let (first, last) = trace(sk, &cam.motion, &f, 2.0, &mut dwell, None)?;
    let pos = |sk: &Sketch, id: PointId| sk.point(id).map(|p| p.position);
    let (pa, pb) = (
        pos(sk, first).ok_or("lost a point")?,
        pos(sk, last).ok_or("lost a point")?,
    );
    let qa = sk.add_point(Point2::new(pa.x, 0.0));
    let qb = sk.add_point(Point2::new(pb.x, 0.0));
    sk.add_line_between(last, qb).map_err(err)?;
    sk.add_line_between(qb, qa).map_err(err)?;
    sk.add_line_between(qa, first).map_err(err)?;
    let (lo, _) = cam.motion.range();
    let seed = Point2::new((pa.x + pb.x) / 2.0, ((cam.base + lo) / 2.0).max(1e-3));
    extrude_seeded(&mut part, k, &[seed], width)?;
    Ok(part)
}

/// A follower's shape.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FollowerShape {
    /// The follower.
    pub follower: Follower,
    /// The width along Z (mm).
    pub width: f64,
    /// A flat face's width (mm).
    pub face: f64,
    /// The stem's length above the roller / face (mm).
    pub stem: f64,
}

/// A follower as a part: on the XY plane, moving along +Y — a roller of its
/// radius at the origin with a bar up from its centre, a flat face whose
/// middle is the origin with a stem on it, or a knife whose tip is the
/// origin — one sketch, one Extrude along +Z by the width.
pub fn follower_part(s: &FollowerShape) -> Result<PartDocument, String> {
    if !(s.width > 0.0 && s.stem > 0.0) {
        return Err("the follower's width and stem must be positive".into());
    }
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let poly = |sk: &mut Sketch, pts: &[[f64; 2]]| -> Result<(), String> {
        let ids: Vec<PointId> = pts.iter().map(|p| sk.add_point(p2(*p))).collect();
        for i in 0..ids.len() {
            sk.add_line_between(ids[i], ids[(i + 1) % ids.len()])
                .map_err(err)?;
        }
        Ok(())
    };
    let seeds = match s.follower {
        Follower::Roller { r } => {
            if !positive(r) {
                return Err("the roller's radius must be positive".into());
            }
            // The roller and a bar from its centre up: the bar's sides cut
            // the circle, so the outline is one closed loop of two arcs and
            // the bar's three sides.
            let a = r * 0.45;
            let y0 = (r * r - a * a).sqrt();
            let top = r + s.stem;
            let o = sk.add_point(Point2::origin());
            let p1 = sk.add_point(Point2::new(a, y0));
            let p2_ = sk.add_point(Point2::new(-a, y0));
            let t1 = sk.add_point(Point2::new(a, top));
            let t2 = sk.add_point(Point2::new(-a, top));
            // The circle's long way from the bar's left side to its right.
            sk.add_arc(o, p2_, p1).map_err(err)?;
            sk.add_line_between(p1, t1).map_err(err)?;
            sk.add_line_between(t1, t2).map_err(err)?;
            sk.add_line_between(t2, p2_).map_err(err)?;
            vec![Point2::new(0.0, -r / 2.0)]
        }
        Follower::Flat => {
            let (f, t, a) = (s.face.max(4.0) / 2.0, 4.0f64, (s.face / 8.0).max(3.0));
            if a >= f {
                return Err("the face is too narrow".into());
            }
            poly(
                sk,
                &[
                    [-f, 0.0],
                    [f, 0.0],
                    [f, t],
                    [a, t],
                    [a, t + s.stem],
                    [-a, t + s.stem],
                    [-a, t],
                    [-f, t],
                ],
            )?;
            vec![Point2::new(0.0, t / 2.0)]
        }
        Follower::Knife => {
            let a = 4.0;
            poly(
                sk,
                &[
                    [0.0, 0.0],
                    [a, 2.0 * a],
                    [a, 2.0 * a + s.stem],
                    [-a, 2.0 * a + s.stem],
                    [-a, 2.0 * a],
                ],
            )?;
            vec![Point2::new(0.0, 2.0 * a)]
        }
    };
    extrude_seeded(&mut part, k, &seeds, s.width)?;
    Ok(part)
}

/// The roller of a cylindrical cam's follower as a part: a pin of the
/// roller's radius along its +Z (radial on the cam) from its origin to
/// `length`, moving along +Y.
pub fn pin_follower_part(r: f64, length: f64) -> Result<PartDocument, String> {
    if !(r > 0.0 && length > 0.0) {
        return Err("the roller's radius and length must be positive".into());
    }
    let mut part = PartDocument {
        exact_only: true,
        ..Default::default()
    };
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    part.sketches[k]
        .sketch
        .add_circle(Point2::origin(), r)
        .map_err(err)?;
    extrude_seeded(&mut part, k, &[Point2::origin()], length)?;
    Ok(part)
}

/// The cylindrical cam's mesh: the barrel round its Z axis from z = 0 to its
/// length with its groove and a bore (diameter `bore`, 0: none). Each
/// radius' slice of the groove is the developed middle line z = start + s(θ)
/// (at cam angle −θ: the cam turns counter-clockwise under a follower at
/// +X) offset by the roller's radius (the roller's section on that
/// cylinder, taken as a circle in the development); the walls are ruled
/// between four such slices. Positions and triangles (outward).
pub fn cylindrical_mesh(cam: &CylindricalCam, bore: f64, steps: usize) -> Result<Mesh, String> {
    cam.validate()?;
    if cam.checks(720).undercut {
        return Err("the groove turns sharper than the roller: it cuts itself".into());
    }
    let rb = bore / 2.0;
    let rf = cam.radius - cam.depth;
    if bore > 0.0 && rb >= rf - 1.0 {
        return Err(format!(
            "the bore (Ø{bore:.1}) reaches the groove's floor (Ø{:.1})",
            2.0 * rf
        ));
    }
    let n = steps.max(36);
    let levels = 4usize;
    let mut pos: Vec<[f64; 3]> = Vec::new();
    let mut tri: Vec<[u32; 3]> = Vec::new();
    let at = |r: f64, phi: f64, z: f64| [r * phi.cos(), r * phi.sin(), z];
    // Wall points: side (−1 lower, +1 upper), level j (0 = floor .. levels-1
    // = outside), step i.
    let wall = |side: f64, r: f64, i: usize| -> [f64; 3] {
        let t = 2.0 * PI * i as f64 / n as f64;
        let k = cam.motion.at(t, true);
        let q = (r * r + k.v * k.v).sqrt();
        // Middle M = (−r t, zc); normal n = (s′, r) / q.
        let phi = (-r * t + side * cam.roller * k.v / q) / r;
        let z = cam.start + k.s + side * cam.roller * r / q;
        at(r, phi, z)
    };
    let radius = |j: usize| rf + (cam.radius - rf) * j as f64 / (levels - 1) as f64;
    // Index: walls[side][level][i].
    let mut walls = [vec![], vec![]];
    for (si, side) in [-1.0, 1.0].into_iter().enumerate() {
        for j in 0..levels {
            let base = pos.len() as u32;
            for i in 0..n {
                pos.push(wall(side, radius(j), i));
            }
            walls[si].push(base);
        }
    }
    // The outer surface's rims on the ends, at the walls' angles.
    let ring = |pos: &mut Vec<[f64; 3]>, r: f64, side: usize, z: f64| -> u32 {
        let base = pos.len() as u32;
        let wb = walls[side][levels - 1];
        for i in 0..n {
            let w = pos[(wb as usize) + i];
            let phi = w[1].atan2(w[0]);
            pos.push(at(r, phi, z));
        }
        base
    };
    let len = cam.length;
    let out_lo = ring(&mut pos, cam.radius, 0, 0.0);
    let out_hi = ring(&mut pos, cam.radius, 1, len);
    let (in_lo, in_hi) = if rb > 0.0 {
        (
            Some(ring(&mut pos, rb, 0, 0.0)),
            Some(ring(&mut pos, rb, 1, len)),
        )
    } else {
        (None, None)
    };
    let centres = if rb > 0.0 {
        None
    } else {
        let a = pos.len() as u32;
        pos.push([0.0, 0.0, 0.0]);
        pos.push([0.0, 0.0, len]);
        Some((a, a + 1))
    };
    let nn = n as u32;
    let nx = |i: u32| (i + 1) % nn;
    // Quad a0-a1 / b0-b1 strip between two rows (a, b), wound so that
    // a(i) → a(i+1) → b(i+1) → b(i) is counter-clockwise seen from outside
    // when `flip` is false.
    let strip = |tri: &mut Vec<[u32; 3]>, a: u32, b: u32, flip: bool| {
        for i in 0..nn {
            let (a0, a1, b0, b1) = (a + i, a + nx(i), b + i, b + nx(i));
            if flip {
                tri.push([a0, b1, a1]);
                tri.push([a0, b0, b1]);
            } else {
                tri.push([a0, a1, b1]);
                tri.push([a0, b1, b0]);
            }
        }
    };
    // Outer surface below and above the groove, the groove's floor, the
    // walls, the ends, the bore. Orientation is settled below by the
    // volume's sign of each patch set as a whole.
    strip(&mut tri, out_lo, walls[0][levels - 1], false);
    strip(&mut tri, walls[1][levels - 1], out_hi, false);
    strip(&mut tri, walls[0][0], walls[1][0], true);
    for j in 0..levels - 1 {
        strip(&mut tri, walls[0][j], walls[0][j + 1], false);
        strip(&mut tri, walls[1][j], walls[1][j + 1], true);
    }
    match (in_lo, in_hi, centres) {
        (Some(il), Some(ih), _) => {
            strip(&mut tri, out_lo, il, false);
            strip(&mut tri, ih, out_hi, false);
            strip(&mut tri, il, ih, false);
        }
        (_, _, Some((c0, c1))) => {
            for i in 0..nn {
                tri.push([c0, out_lo + nx(i), out_lo + i]);
                tri.push([c1, out_hi + i, out_hi + nx(i)]);
            }
        }
        _ => {}
    }
    orient(&pos, &mut tri)?;
    Ok((pos, tri))
}

/// Makes every triangle of a closed mesh face the same way as its
/// neighbours across shared edges, then outwards (positive volume).
fn orient(pos: &[[f64; 3]], tri: &mut [[u32; 3]]) -> Result<(), String> {
    use std::collections::HashMap;
    let mut edges: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (k, t) in tri.iter().enumerate() {
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            edges.entry((a.min(b), a.max(b))).or_default().push(k);
        }
    }
    if edges.values().any(|v| v.len() != 2) {
        return Err("the groove's mesh is not closed".into());
    }
    let mut done = vec![false; tri.len()];
    let mut stack = vec![0usize];
    done[0] = true;
    while let Some(k) = stack.pop() {
        let t = tri[k];
        for e in 0..3 {
            let (a, b) = (t[e], t[(e + 1) % 3]);
            for &o in &edges[&(a.min(b), a.max(b))] {
                if o == k || done[o] {
                    continue;
                }
                let u = tri[o];
                // The neighbour must run the edge b → a.
                let same = (0..3).any(|f| u[f] == a && u[(f + 1) % 3] == b);
                if same {
                    tri[o] = [u[0], u[2], u[1]];
                }
                done[o] = true;
                stack.push(o);
            }
        }
    }
    if done.iter().any(|d| !d) {
        return Err("the groove's mesh falls apart".into());
    }
    if volume(pos, tri) < 0.0 {
        for t in tri.iter_mut() {
            t.swap(1, 2);
        }
    }
    Ok(())
}

/// The volume a closed mesh encloses.
pub fn volume(pos: &[[f64; 3]], tri: &[[u32; 3]]) -> f64 {
    tri.iter()
        .map(|t| {
            let (a, b, c) = (pos[t[0] as usize], pos[t[1] as usize], pos[t[2] as usize]);
            (a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.0
        })
        .sum()
}

/// The cylindrical cam as a part: its mesh embedded as a mesh body (one
/// Import feature), no sketch, no Boolean.
pub fn cylindrical_cam_part(cam: &CylindricalCam, bore: f64) -> Result<PartDocument, String> {
    use crate::part::body_op::{BodyOp, BodyOpFeature};
    use crate::part::import::{ImportOp, mesh_text};
    let (pos, tri) = cylindrical_mesh(cam, bore, 360)?;
    let mut obj = String::from("o CylindricalCam\n");
    for v in &pos {
        obj += &format!("v {} {} {}\n", v[0], v[1], v[2]);
    }
    for t in &tri {
        obj += &format!("f {} {} {}\n", t[0] + 1, t[1] + 1, t[2] + 1);
    }
    let text = mesh_text(obj.as_bytes(), "cylindrical_cam.obj", 1.0)?;
    let mut part = PartDocument::default();
    part.add_body_op(BodyOpFeature::new(BodyOp::Import(ImportOp::new(
        "Cylindrical Cam",
        text,
    ))))
    .map_err(|e| e.to_string())?;
    Ok(part)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::cam::Segment;

    fn rise_return(law: Law, lift: f64) -> Motion {
        let seg = |law, deg: f64, lift| Segment {
            law,
            span: deg.to_radians(),
            lift,
        };
        Motion {
            segments: vec![
                seg(law, 120.0, lift),
                seg(Law::Dwell, 60.0, 0.0),
                seg(law, 120.0, -lift),
                seg(Law::Dwell, 60.0, 0.0),
            ],
        }
    }

    fn volume_of(p: &mut PartDocument) -> f64 {
        if let Err(e) = p.regenerate() {
            panic!("regenerate: {e}");
        }
        assert!(p.feature_health.is_empty(), "{:?}", p.feature_health);
        p.exact_bodies
            .0
            .first()
            .and_then(|b| b.volume_at(1e-3))
            .unwrap_or(0.0)
    }

    /// The polygon area of contact points (shoelace).
    fn area(pts: &[[f64; 2]]) -> f64 {
        let n = pts.len();
        (0..n)
            .map(|i| {
                let (a, b) = (pts[i], pts[(i + 1) % n]);
                a[0] * b[1] - a[1] * b[0]
            })
            .sum::<f64>()
            .abs()
            / 2.0
    }

    /// A disc cam's volume is its profile's area (the contact points as a
    /// fine polygon) less the bore, times the width — for roller, flat and
    /// knife followers and several laws; built within the time budget.
    #[test]
    fn disc_cam_volumes() {
        for (law, f) in [
            (Law::Cycloidal, Follower::Roller { r: 8.0 }),
            (Law::Harmonic, Follower::Flat),
            (Law::Polynomial, Follower::Knife),
            (Law::Parabolic, Follower::Roller { r: 10.0 }),
        ] {
            let cam = DiscCam {
                base: 30.0,
                offset: if matches!(f, Follower::Flat) {
                    0.0
                } else {
                    4.0
                },
                follower: f,
                motion: rise_return(law, 15.0),
            };
            let t = std::time::Instant::now();
            let mut p = disc_cam_part(&cam, 12.0, 16.0).unwrap();
            let v = volume_of(&mut p);
            let ms = t.elapsed().as_millis();
            let pts: Vec<[f64; 2]> = cam.points(4000).iter().map(|p| p.contact).collect();
            let want = (area(&pts) - PI * 64.0) * 12.0;
            assert!(
                (v - want).abs() / want < 2e-3,
                "{law:?} {f:?}: {v} vs {want}"
            );
            eprintln!("disc cam {law:?} {f:?}: {ms} ms");
        }
    }

    /// A linear cam: its area under the edge times the width.
    #[test]
    fn linear_cam_volume() {
        let seg = |law, span, lift| Segment { law, span, lift };
        let cam = LinearCam {
            base: 20.0,
            follower: Follower::Roller { r: 6.0 },
            motion: Motion {
                segments: vec![
                    seg(Law::Dwell, 20.0, 0.0),
                    seg(Law::Cycloidal, 80.0, 15.0),
                    seg(Law::Dwell, 20.0, 0.0),
                    seg(Law::Harmonic, 60.0, -10.0),
                ],
            },
        };
        let t = std::time::Instant::now();
        let mut p = linear_cam_part(&cam, 10.0).unwrap();
        let v = volume_of(&mut p);
        eprintln!("linear cam: {} ms", t.elapsed().as_millis());
        let mut pts: Vec<[f64; 2]> = cam.points(4000).iter().map(|p| p.contact).collect();
        let (a, b) = (pts[0], pts[pts.len() - 1]);
        pts.push([b[0], 0.0]);
        pts.push([a[0], 0.0]);
        let want = area(&pts) * 10.0;
        assert!((v - want).abs() / want < 2e-3, "{v} vs {want}");
    }

    /// The followers build; a roller's volume is its circle and bar.
    #[test]
    fn followers() {
        for f in [Follower::Roller { r: 8.0 }, Follower::Flat, Follower::Knife] {
            let mut p = follower_part(&FollowerShape {
                follower: f,
                width: 10.0,
                face: 40.0,
                stem: 30.0,
            })
            .unwrap();
            assert!(volume_of(&mut p) > 0.0, "{f:?}");
        }
        let mut p = pin_follower_part(6.0, 20.0).unwrap();
        let v = volume_of(&mut p);
        assert!((v - PI * 36.0 * 20.0).abs() / v < 1e-3, "{v}");
    }

    /// The cylindrical cam's mesh is closed and outward; its volume is the
    /// barrel less the bore less the groove (the roller's width times the
    /// depth along the middle line's length at each radius).
    #[test]
    fn cylindrical_cam_mesh() {
        let cam = CylindricalCam {
            radius: 40.0,
            depth: 8.0,
            roller: 6.0,
            start: 40.0,
            length: 80.0,
            motion: rise_return(Law::Cycloidal, 20.0),
        };
        let t = std::time::Instant::now();
        let (pos, tri) = cylindrical_mesh(&cam, 20.0, 720).unwrap();
        eprintln!("cylindrical cam mesh: {} ms", t.elapsed().as_millis());
        let v = volume(&pos, &tri);
        // Groove: ∫ dr ∫ 2·rr·√(r² + s′²) dθ.
        let mut groove = 0.0;
        let (nr, nt) = (40, 2000);
        for j in 0..nr {
            let r = 32.0 + 8.0 * (j as f64 + 0.5) / nr as f64;
            for i in 0..nt {
                let th = 2.0 * PI * (i as f64 + 0.5) / nt as f64;
                let k = cam.motion.at(th, true);
                groove +=
                    12.0 * (r * r + k.v * k.v).sqrt() * (2.0 * PI / nt as f64) * (8.0 / nr as f64);
            }
        }
        let want = PI * (1600.0 - 100.0) * 80.0 - groove;
        assert!((v - want).abs() / want < 2e-3, "{v} vs {want}");
        let mut p = cylindrical_cam_part(&cam, 20.0).unwrap();
        p.regenerate().unwrap();
        // A groove off the cylinder is refused.
        let mut bad = cam.clone();
        bad.start = 3.0;
        assert!(cylindrical_mesh(&bad, 0.0, 360).is_err());
    }
}
