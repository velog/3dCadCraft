//! The parts the belt and chain generators place (spec
//! 6.2-design-calculators §3.8): grooved V-belt pulleys (one Revolve of the
//! groove section), toothed synchronous pulleys and roller chain sprockets
//! (one Extrude of the tooth outline), flat idlers, and the belt or chain as
//! a band round its path (one Extrude of the outline between its inner and
//! outer faces; Inventor's *Solid* belt, without teeth). No Boolean: each
//! part is one sketch and one feature. Every part's mid-plane is z = 0 (the
//! drive's plane) and its axis Z.

use std::f64::consts::PI;

use super::belt::{Path, SyncProfile, VSection};
use super::chain::ChainSize;
use crate::part::work::{UcsDef, WorkDef, WorkFeature};
use crate::part::{
    AxisRef, ExtentDirection, ExtrudeFeature, OriginPlane, PartDocument, ProfileRef,
    RevolveFeature, SketchOptions, SketchPlacement,
};
use crate::sketch::{Point2, PointId, Sketch};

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

fn new_part() -> PartDocument {
    PartDocument {
        exact_only: true,
        ..Default::default()
    }
}

/// Extrudes the region of sketch `k` holding `seed` by `width`, both ways
/// from the sketch plane.
fn extrude_region(
    part: &mut PartDocument,
    k: usize,
    seed: Point2,
    width: f64,
) -> Result<(), String> {
    let regions = part.sketches[k].sketch.regions();
    let r = regions
        .iter()
        .find(|r| r.contains(seed))
        .ok_or("the outline is not closed")?;
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(r, seed)], width);
    e.direction = ExtentDirection::Symmetric;
    part.add_extrude(k, e).map_err(|e| e.to_string())?;
    Ok(())
}

/// A closed polygon of sketch points.
fn polygon(sk: &mut Sketch, pts: &[Point2]) -> Result<(), String> {
    let ids: Vec<PointId> = pts.iter().map(|p| sk.add_point(*p)).collect();
    for i in 0..ids.len() {
        sk.add_line_between(ids[i], ids[(i + 1) % ids.len()])
            .map_err(err)?;
    }
    Ok(())
}

/// A grooved V-belt pulley of datum diameter `dd` for `belts` belts, a bore
/// of `bore` (0: none). The section on the XZ plane revolved about Z.
pub fn v_pulley(s: &VSection, dd: f64, belts: usize, bore: f64) -> Result<PartDocument, String> {
    if dd < s.min_diameter - 1e-9 {
        return Err(format!(
            "a {} pulley needs a datum diameter of at least {} mm",
            s.name, s.min_diameter
        ));
    }
    let half = s.groove_angle(dd) / 2.0;
    let rd = dd / 2.0;
    let ro = rd + s.above;
    let rbot = rd - s.below;
    let rb = bore / 2.0;
    if rb >= rbot - 2.0 {
        return Err(format!(
            "the bore (Ø{bore:.1}) leaves no rim under the grooves (Ø{:.1})",
            2.0 * rbot
        ));
    }
    let wt = s.datum_width / 2.0 + s.above * half.tan();
    let wb = s.datum_width / 2.0 - s.below * half.tan();
    if wb <= 0.0 {
        return Err("the groove's floor has no width".into());
    }
    let width = s.face_width(belts);
    let z0 = -width / 2.0;
    // (r, z) round the section: along the outside with every groove, then
    // down the far face, along the bore (or the axis) and up the near face.
    let mut pts = vec![Point2::new(rb.max(0.0), z0), Point2::new(ro, z0)];
    for k in 0..belts.max(1) {
        let zc = z0 + s.edge + k as f64 * s.groove_pitch;
        pts.push(Point2::new(ro, zc - wt));
        pts.push(Point2::new(rbot, zc - wb));
        pts.push(Point2::new(rbot, zc + wb));
        pts.push(Point2::new(ro, zc + wt));
    }
    pts.push(Point2::new(ro, -z0));
    pts.push(Point2::new(rb.max(0.0), -z0));
    revolve_section(&pts, Point2::new((rb + rbot) / 2.0, 0.0))
}

/// A flat pulley (an idler) of outside diameter `d` and face width `width`.
pub fn flat_pulley(d: f64, width: f64, bore: f64) -> Result<PartDocument, String> {
    if bore >= d - 2.0 || width <= 0.0 {
        return Err(format!(
            "a Ø{d:.1} × {width:.1} idler cannot take a Ø{bore:.1} bore"
        ));
    }
    let (rb, ro, h) = (bore / 2.0, d / 2.0, width / 2.0);
    revolve_section(
        &[
            Point2::new(rb, -h),
            Point2::new(ro, -h),
            Point2::new(ro, h),
            Point2::new(rb, h),
        ],
        Point2::new((rb + ro) / 2.0, 0.0),
    )
}

/// The section `pts` (x = radius, y = Z on the XZ plane) revolved a whole
/// turn about Z; `seed` lies inside it.
fn revolve_section(pts: &[Point2], seed: Point2) -> Result<PartDocument, String> {
    let mut part = new_part();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), &opts())
        .map_err(|e| e.to_string())?;
    // A section reaching the axis keeps its line on it (no bore).
    let pts: Vec<Point2> = pts.to_vec();
    polygon(&mut part.sketches[k].sketch, &pts)?;
    let regions = part.sketches[k].sketch.regions();
    let r = regions
        .iter()
        .find(|r| r.contains(seed))
        .ok_or("the pulley's section is not closed")?;
    let rev = RevolveFeature::new(vec![ProfileRef::of(r, seed)], AxisRef::Origin(2));
    part.add_revolve(k, rev).map_err(|e| e.to_string())?;
    Ok(part)
}

/// A toothed synchronous pulley of `teeth` for a belt `width` wide (the
/// pulley 2 mm wider), a bore of `bore`. The tooth gaps are schematic: an
/// arc as deep as the belt's tooth for round (HTD) profiles, a 40° trapezoid
/// for the inch series; the maker's pulley drawing has the exact form.
pub fn sync_pulley(
    pr: &SyncProfile,
    teeth: u32,
    width: f64,
    bore: f64,
) -> Result<PartDocument, String> {
    if teeth < pr.min_teeth.min(10) {
        return Err(format!(
            "a {} pulley needs at least {} teeth",
            pr.name, pr.min_teeth
        ));
    }
    let ro = pr.outside_diameter(teeth) / 2.0;
    let depth = pr.tooth * 1.05;
    let rb = bore / 2.0;
    if rb >= ro - depth - 1.0 {
        return Err(format!(
            "the bore (Ø{bore:.1}) leaves no rim under the teeth (Ø{:.1})",
            2.0 * (ro - depth)
        ));
    }
    let z = teeth as usize;
    let step = 2.0 * PI / z as f64;
    let gap = if pr.round { 0.6 } else { 0.5 } * pr.pitch;
    let delta = (gap / 2.0 / ro).asin();
    let mut part = new_part();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let at = |r: f64, t: f64| Point2::new(r * t.cos(), r * t.sin());
    let o = sk.add_point(Point2::origin());
    let mut first: Option<PointId> = None;
    let mut prev: Option<PointId> = None;
    for g in 0..z {
        let th = step * g as f64;
        let a = sk.add_point(at(ro, th - delta));
        let b = sk.add_point(at(ro, th + delta));
        let u = Point2::new(th.cos(), th.sin());
        let t = Point2::new(-th.sin(), th.cos());
        if pr.round {
            // The arc through a, the bottom and b.
            let c = gap; // chord
            let h = depth;
            let r = (c * c / 4.0 + h * h) / (2.0 * h);
            let mid = ro * delta.cos();
            let rc = mid - h + r;
            let cid = sk.add_point(Point2::new(u.x * rc, u.y * rc));
            sk.add_arc(cid, b, a).map_err(err)?;
        } else {
            let half_floor = gap / 2.0 - depth * 20f64.to_radians().tan();
            let rf = ro * delta.cos() - depth;
            let fa = sk.add_point(Point2::new(
                u.x * rf - t.x * half_floor,
                u.y * rf - t.y * half_floor,
            ));
            let fb = sk.add_point(Point2::new(
                u.x * rf + t.x * half_floor,
                u.y * rf + t.y * half_floor,
            ));
            sk.add_line_between(a, fa).map_err(err)?;
            sk.add_line_between(fa, fb).map_err(err)?;
            sk.add_line_between(fb, b).map_err(err)?;
        }
        if let Some(p) = prev {
            sk.add_arc(o, p, a).map_err(err)?;
        } else {
            first = Some(a);
        }
        prev = Some(b);
    }
    if let (Some(p), Some(f)) = (prev, first) {
        sk.add_arc(o, p, f).map_err(err)?;
    }
    if rb > 0.0 {
        sk.add_circle(Point2::origin(), rb).map_err(err)?;
    }
    let seed = at((rb + ro - depth) / 2.0, step / 2.0);
    extrude_region(&mut part, k, seed, width + 2.0)?;
    Ok(part)
}

/// Where circle (centre `c`, radius `rho`) meets the circle of radius `ra`
/// about the origin; `left` picks the point counter-clockwise of `c`.
fn meet(c: Point2, rho: f64, ra: f64, left: bool) -> Option<Point2> {
    let d = (c.x * c.x + c.y * c.y).sqrt();
    let a = (ra * ra - rho * rho + d * d) / (2.0 * d);
    let h2 = ra * ra - a * a;
    if h2 < 0.0 {
        return None;
    }
    let h = h2.sqrt();
    let u = Point2::new(c.x / d, c.y / d);
    let t = Point2::new(-u.y, u.x);
    let s = if left { h } else { -h };
    Some(Point2::new(u.x * a + t.x * s, u.y * a + t.y * s))
}

/// A roller chain sprocket of `teeth` for `strands`, a bore of `bore`:
/// each roller's seat an arc of 0.505 d1 about its pitch point, each flank
/// struck from the neighbouring roller's centre (Kimball and Barr §154), the
/// tips on the outside diameter.
pub fn sprocket(
    c: &ChainSize,
    teeth: u32,
    strands: u32,
    bore: f64,
) -> Result<PartDocument, String> {
    if teeth < 6 {
        return Err("a sprocket needs at least 6 teeth".into());
    }
    let z = teeth as usize;
    let step = 2.0 * PI / z as f64;
    let rp = c.pitch_diameter(teeth) / 2.0;
    let rs = 0.505 * c.roller;
    let rho = c.pitch - rs;
    let rb = bore / 2.0;
    let rf = rp - rs;
    if rb >= rf - 1.0 {
        return Err(format!(
            "the bore (Ø{bore:.1}) leaves no rim under the teeth (Ø{:.1})",
            2.0 * rf
        ));
    }
    let at = |r: f64, t: f64| Point2::new(r * t.cos(), r * t.sin());
    let centre = |k: usize| at(rp, step * k as f64);
    // The flanks of one tooth meet on its middle line: keep the tips below.
    let c0 = centre(0);
    let c1 = centre(1);
    let mid = step / 2.0;
    let apex = {
        // x along the middle line with |x·m − c1| = rho.
        let m = Point2::new(mid.cos(), mid.sin());
        let b = c1.x * m.x + c1.y * m.y;
        let q = rp * rp - rho * rho;
        b + (b * b - q).max(0.0).sqrt()
    };
    let ra = (c.outside_diameter(teeth) / 2.0).min(apex - 0.03 * c.pitch);
    let mut part = new_part();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let o = sk.add_point(Point2::origin());
    let toward = |from: Point2, to: Point2, d: f64| {
        let (dx, dy) = (to.x - from.x, to.y - from.y);
        let l = (dx * dx + dy * dy).sqrt();
        Point2::new(from.x + dx / l * d, from.y + dy / l * d)
    };
    let cids: Vec<PointId> = (0..z).map(|k| sk.add_point(centre(k))).collect();
    // Seat k runs from its point towards k + 1 round the inside to the
    // point towards k − 1.
    let mut fwd = Vec::with_capacity(z);
    let mut back = Vec::with_capacity(z);
    for (kk, &cid) in cids.iter().enumerate() {
        let ck = centre(kk);
        let p_next = sk.add_point(toward(ck, centre((kk + 1) % z), rs));
        let p_prev = sk.add_point(toward(ck, centre((kk + z - 1) % z), rs));
        sk.add_arc(cid, p_next, p_prev).map_err(err)?;
        fwd.push(p_next);
        back.push(p_prev);
    }
    let _ = c0;
    for kk in 0..z {
        let n = (kk + 1) % z;
        let ta =
            meet(centre(n), rho, ra, false).ok_or("the tooth's flank misses the tip circle")?;
        let tb =
            meet(centre(kk), rho, ra, true).ok_or("the tooth's flank misses the tip circle")?;
        let ia = sk.add_point(ta);
        let ib = sk.add_point(tb);
        sk.add_arc(cids[n], fwd[kk], ia).map_err(err)?;
        sk.add_arc(o, ia, ib).map_err(err)?;
        sk.add_arc(cids[kk], ib, back[n]).map_err(err)?;
    }
    if rb > 0.0 {
        sk.add_circle(Point2::origin(), rb).map_err(err)?;
    }
    let seed = at((rb + rf) / 2.0, 0.0);
    extrude_region(&mut part, k, seed, c.tooth_width(strands))?;
    Ok(part)
}

/// The belt (or chain) as a band round `path`: from `inner` to `outer` (mm
/// from the pitch line, outward positive), `width` wide about z = 0.
pub fn band(path: &Path, inner: f64, outer: f64, width: f64) -> Result<PartDocument, String> {
    if outer <= inner || width <= 0.0 {
        return Err("the belt needs a thickness and a width".into());
    }
    let loops = [path.offset(outer)?, path.offset(inner)?];
    let mut part = new_part();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    for lp in &loops {
        let n = lp.pulleys.len();
        let starts: Vec<PointId> = lp
            .spans
            .iter()
            .map(|s| sk.add_point(Point2::new(s.from[0], s.from[1])))
            .collect();
        let ends: Vec<PointId> = lp
            .spans
            .iter()
            .map(|s| sk.add_point(Point2::new(s.to[0], s.to[1])))
            .collect();
        for i in 0..n {
            sk.add_line_between(starts[i], ends[i]).map_err(err)?;
            // Round pulley i + 1 from where span i arrives to where span
            // i + 1 leaves.
            let j = (i + 1) % n;
            let c = lp.pulleys[j].center;
            let cid = sk.add_point(Point2::new(c[0], c[1]));
            if lp.sweeps[j] > 1e-9 {
                sk.add_arc(cid, ends[i], starts[j]).map_err(err)?;
            } else if lp.sweeps[j] < -1e-9 {
                sk.add_arc(cid, starts[j], ends[i]).map_err(err)?;
            } else {
                sk.add_line_between(ends[i], starts[j]).map_err(err)?;
            }
        }
    }
    // A point inside the band: the middle of the first span's section.
    let s = &path.spans[0];
    let m = [
        (s.from[0] + s.to[0]) / 2.0 + s.normal[0] * (inner + outer) / 2.0,
        (s.from[1] + s.to[1]) / 2.0 + s.normal[1] * (inner + outer) / 2.0,
    ];
    extrude_region(&mut part, k, Point2::new(m[0], m[1]), width)?;
    Ok(part)
}

/// A tensioner arm (spec 6.2-design-calculators §3.8, Rotation Driven): a
/// flat link `length` long between its pivot (the origin) and the pulley it
/// carries (on +X), `hub` wide at both ends, `thickness` thick, with a
/// `pivot_bore` and an `end_bore` hole. The body lies under z = 0 and two
/// coordinate systems `below` mm above it — `Pivot` over the origin and
/// `End` over the pulley's centre — seat it on its joint and the pulley on
/// it in the drive's plane, so the arm clears the pulley. One sketch and one
/// Extrude. Returns the part and the two coordinate systems' ids.
pub fn arm_part(
    length: f64,
    hub: f64,
    thickness: f64,
    pivot_bore: f64,
    end_bore: f64,
    below: f64,
) -> Result<(PartDocument, String, String), String> {
    let r = hub / 2.0;
    if length <= hub || thickness <= 0.0 || pivot_bore >= hub - 2.0 || end_bore >= hub - 2.0 {
        return Err(format!(
            "a tensioner arm {length:.1} mm long and {hub:.1} mm wide cannot be made"
        ));
    }
    let mut part = new_part();
    let k = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XY), &opts())
        .map_err(|e| e.to_string())?;
    let sk = &mut part.sketches[k].sketch;
    let c0 = sk.add_point(Point2::new(0.0, 0.0));
    let c1 = sk.add_point(Point2::new(length, 0.0));
    let a = sk.add_point(Point2::new(0.0, r));
    let b = sk.add_point(Point2::new(0.0, -r));
    let c = sk.add_point(Point2::new(length, -r));
    let d = sk.add_point(Point2::new(length, r));
    sk.add_line_between(b, c).map_err(err)?;
    sk.add_arc(c1, c, d).map_err(err)?;
    sk.add_line_between(d, a).map_err(err)?;
    sk.add_arc(c0, a, b).map_err(err)?;
    for (at, bore) in [(0.0, pivot_bore), (length, end_bore)] {
        if bore > 0.0 {
            sk.add_circle(Point2::new(at, 0.0), bore / 2.0)
                .map_err(err)?;
        }
    }
    let regions = part.sketches[k].sketch.regions();
    let seed = Point2::new(length / 2.0, 0.0);
    let reg = regions
        .iter()
        .find(|x| x.contains(seed))
        .ok_or("the arm's outline is not closed")?;
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(reg, seed)], thickness);
    e.direction = ExtentDirection::Flipped;
    part.add_extrude(k, e).map_err(|e| e.to_string())?;
    let mut ids = Vec::new();
    for x in [0.0, length] {
        let def = WorkDef::Ucs(UcsDef::Offsets {
            x,
            y: 0.0,
            z: below,
            rx: 0.0,
            ry: 0.0,
            rz: 0.0,
        });
        let mut w = WorkFeature::new(def);
        w.visible = false;
        ids.push(part.add_work(w).map_err(|e| e.to_string())?);
    }
    let end = ids.pop().unwrap_or_default();
    let pivot = ids.pop().unwrap_or_default();
    Ok((part, pivot, end))
}

/// What runs round the drive.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DriveKind {
    /// `belts` V-belts of a section side by side.
    VBelt {
        /// The section.
        section: &'static VSection,
        /// Belts side by side.
        belts: usize,
    },
    /// A synchronous belt of a profile and width.
    Sync {
        /// The profile.
        profile: &'static SyncProfile,
        /// Belt width, mm.
        width: f64,
    },
    /// A roller chain of a size and number of strands.
    Chain {
        /// The chain.
        size: &'static ChainSize,
        /// Strands.
        strands: u32,
    },
}

/// One pulley or sprocket of a drive, as the generator's list holds it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    /// Centre in the drive's plane, mm.
    pub center: [f64; 2],
    /// Datum diameter (V-belts), number of teeth (synchronous belts,
    /// chains), or outside diameter of a flat idler, mm.
    pub size: f64,
    /// A flat idler (no grooves or teeth).
    pub flat: bool,
    /// On the belt's back.
    pub back: bool,
    /// Bore diameter, mm (0: none).
    pub bore: f64,
}

/// A whole drive: what runs round it and its pulleys, the first driving.
#[derive(Clone, Debug, PartialEq)]
pub struct Drive {
    /// Belt or chain.
    pub kind: DriveKind,
    /// The pulleys in travel order.
    pub members: Vec<Member>,
}

impl Drive {
    /// The band's faces from the pitch line (inner, outer), mm, and its
    /// width.
    pub fn band_size(&self) -> (f64, f64, f64) {
        match self.kind {
            DriveKind::VBelt { section: s, belts } => {
                let outer = s.above;
                (
                    outer - s.height,
                    outer,
                    (belts.max(1) - 1) as f64 * s.groove_pitch + s.top,
                )
            }
            DriveKind::Sync { profile: p, width } => (-p.pld, p.thickness - p.tooth - p.pld, width),
            DriveKind::Chain { size: c, strands } => (
                -c.plate / 2.0,
                c.plate / 2.0,
                (strands.max(1) - 1) as f64 * c.strand_pitch + 1.6 * c.inner_width,
            ),
        }
    }

    /// Member `i`'s pitch radius: its pitch circle, or a flat idler's
    /// surface plus the belt's face that runs on it, mm.
    pub fn pitch_radius(&self, i: usize) -> f64 {
        let m = &self.members[i];
        if m.flat {
            let (inner, outer, _) = self.band_size();
            return m.size / 2.0 + if m.back { outer } else { -inner };
        }
        match self.kind {
            DriveKind::VBelt { .. } => m.size / 2.0,
            DriveKind::Sync { profile, .. } => profile.pitch_diameter(m.size.round() as u32) / 2.0,
            DriveKind::Chain { size, .. } => size.pitch_diameter(m.size.round() as u32) / 2.0,
        }
    }

    /// The pulleys of the belt's path.
    pub fn pulleys(&self) -> Vec<super::belt::Pulley> {
        (0..self.members.len())
            .map(|i| super::belt::Pulley {
                center: self.members[i].center,
                radius: self.pitch_radius(i),
                back: self.members[i].back,
            })
            .collect()
    }

    /// The belt's path.
    pub fn path(&self) -> Result<Path, String> {
        super::belt::path(&self.pulleys())
    }

    /// The teeth of each member (0 for V-pulleys and idlers).
    pub fn teeth(&self) -> Vec<u32> {
        self.members
            .iter()
            .map(|m| match self.kind {
                DriveKind::VBelt { .. } => 0,
                _ if m.flat => 0,
                _ => m.size.round() as u32,
            })
            .collect()
    }

    /// How many turns member `i` makes per turn of the driver (negative:
    /// the other way round).
    pub fn ratio(&self, i: usize) -> f64 {
        let t = self.teeth();
        let r = if t[0] > 0 && t[i] > 0 {
            f64::from(t[0]) / f64::from(t[i])
        } else {
            self.pitch_radius(0) / self.pitch_radius(i)
        };
        if self.members[i].back { -r } else { r }
    }

    /// Member `i`'s part.
    pub fn member_part(&self, i: usize) -> Result<PartDocument, String> {
        let m = &self.members[i];
        let (_, _, band_w) = self.band_size();
        if m.flat {
            return flat_pulley(m.size, band_w + 4.0, m.bore);
        }
        match self.kind {
            DriveKind::VBelt { section, belts } => v_pulley(section, m.size, belts, m.bore),
            DriveKind::Sync { profile, width } => {
                sync_pulley(profile, m.size.round() as u32, width, m.bore)
            }
            DriveKind::Chain { size, strands } => {
                sprocket(size, m.size.round() as u32, strands, m.bore)
            }
        }
    }

    /// The belt's (chain's) part: a band round the path.
    pub fn belt_part(&self) -> Result<PartDocument, String> {
        let (inner, outer, w) = self.band_size();
        band(&self.path()?, inner, outer, w)
    }
}

#[cfg(test)]
mod tests {
    use super::super::belt::{Pulley, path, sync_profile, v_section};
    use super::super::chain::chain;
    use super::*;

    fn volume(p: &mut PartDocument) -> f64 {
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

    #[test]
    fn v_pulley_by_pappus() {
        let s = v_section("SPA").unwrap();
        let t = std::time::Instant::now();
        let mut p = v_pulley(s, 125.0, 2, 24.0).unwrap();
        let v = volume(&mut p);
        let ms = t.elapsed().as_millis();
        // Section area × 2π × centroid radius, by the shoelace formula.
        let half = s.groove_angle(125.0) / 2.0;
        let (rd, w) = (62.5, s.face_width(2));
        let ro = rd + s.above;
        let full = PI * (ro * ro - 144.0) * w;
        let wt = s.datum_width / 2.0 + s.above * half.tan();
        let wb = s.datum_width / 2.0 - s.below * half.tan();
        let depth = s.above + s.below;
        // Each groove removes a trapezoid ring.
        let area = (wt + wb) * depth;
        let rc = ro - depth * (2.0 * wb + wt) / (3.0 * (wt + wb));
        let groove = 2.0 * area * 2.0 * PI * rc;
        assert!(
            ((v - (full - groove)) / v).abs() < 2e-3,
            "{v} vs {}",
            full - groove
        );
        assert!(
            ms < 2000 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
            "{ms} ms"
        );
    }

    #[test]
    fn sync_pulley_and_sprocket_build() {
        let pr = sync_profile("5M").unwrap();
        let mut p = sync_pulley(pr, 24, 15.0, 10.0).unwrap();
        let v = volume(&mut p);
        let ro = pr.outside_diameter(24) / 2.0;
        let disc = PI * (ro * ro - 25.0) * 17.0;
        assert!(v < disc && v > 0.8 * disc, "{v} {disc}");
        let pr = sync_profile("XL").unwrap();
        let mut p = sync_pulley(pr, 18, 9.5, 6.0).unwrap();
        assert!(volume(&mut p) > 0.0);
        let c = chain("08B").unwrap();
        let t = std::time::Instant::now();
        let mut s = sprocket(c, 19, 1, 20.0).unwrap();
        let v = volume(&mut s);
        let ms = t.elapsed().as_millis();
        let ra = c.outside_diameter(19) / 2.0;
        let rf = c.bottom_diameter(19) / 2.0;
        let w = c.tooth_width(1);
        assert!(
            v < PI * (ra * ra - 100.0) * w && v > PI * (rf * rf - 100.0) * w,
            "{v}"
        );
        assert!(
            ms < 3000 || std::env::var_os("CADCRAFT3D_NO_BUDGETS").is_some(),
            "{ms} ms"
        );
    }

    #[test]
    fn belt_band_volume() {
        let p = path(&[
            Pulley::new([0.0, 0.0], 50.0),
            Pulley::new([300.0, 0.0], 80.0),
        ])
        .unwrap();
        let mut b = band(&p, -6.0, 2.0, 10.0).unwrap();
        let v = volume(&mut b);
        // Length of the middle line × thickness × width.
        let mid = p.offset(-2.0).unwrap().length();
        assert!(
            ((v - mid * 8.0 * 10.0) / v).abs() < 1e-3,
            "{v} vs {}",
            mid * 80.0
        );
        // A back-side idler bends the band the other way.
        let mut idler = Pulley::new([150.0, 40.0], 20.0);
        idler.back = true;
        let p = path(&[
            Pulley::new([0.0, 0.0], 50.0),
            Pulley::new([300.0, 0.0], 80.0),
            idler,
        ])
        .unwrap();
        let mut b = band(&p, -1.0, 1.0, 5.0).unwrap();
        let v = volume(&mut b);
        assert!(((v - p.length() * 2.0 * 5.0) / v).abs() < 1e-3, "{v}");
    }
}
