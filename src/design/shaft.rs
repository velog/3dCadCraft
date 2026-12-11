//! The shaft generator's geometry (spec 6.2-design-calculators §3.1): sections
//! from the start (z = 0) along +Z, each a cylinder, a cone or a polygon, with
//! chamfers and fillets at their ends and retaining-ring grooves along them.
//!
//! The part is one stepped body of revolution (`BodyOp::Axial`): the sections'
//! meridian as turned runs, polygons as runs of their own, joined by planar
//! faces — no Boolean, so a shaft of many sections builds in milliseconds.
//! Faces are `<feature id>:<role>` with roles by section number (`S1`,
//! `S1:Chamfer`, `S2:Fillet`, `S2:Groove1:Floor`, the caps `Start` / `End`),
//! the same at every size.

use serde::{Deserialize, Serialize};

use crate::kernel::Point3;
use crate::part::axial::{AxialOp, AxialRun, AxialSeg, AxialShape};
use crate::part::hole::{ThreadFeature, ThreadSpec};
use crate::part::standards::{ISO_METRIC, Standards};
use crate::part::work::{WorkDef, WorkFeature, WorkPlaneDef};
use crate::part::{
    BodyOp, BodyOpFeature, ExtentDirection, ExtrudeFeature, Operation, OriginPlane, PartDocument,
    PartError, PlaneRef, ProfileRef, SketchOptions, SketchPlacement,
};
use crate::sketch::Point2;

/// The shape of one section.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum SectionShape {
    /// A cylinder of diameter `d`.
    Cylinder {
        /// Diameter.
        d: f64,
    },
    /// A cone from `d1` at its start to `d2` at its end.
    Cone {
        /// Diameter at the start.
        d1: f64,
        /// Diameter at the end.
        d2: f64,
    },
    /// A regular polygon of `sides` sides on a circle of diameter `d`
    /// (Inventor's *Diameter Circumscribed*).
    Polygon {
        /// Number of sides.
        sides: u32,
        /// Circumscribed diameter.
        d: f64,
    },
}

/// What an end of a section carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum EdgeFeature {
    /// A plain edge.
    #[default]
    None,
    /// A 45° chamfer of this size, on the larger section's edge.
    Chamfer(f64),
    /// A fillet of this radius in the corner at the foot of a step.
    Fillet(f64),
}

/// A retaining-ring groove in a cylinder: its start `at` from the section's
/// start, its width and its depth.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct RingGroove {
    /// Distance of the groove's first side from the section's start.
    pub at: f64,
    /// Width (the ring's thickness plus play).
    pub width: f64,
    /// Depth below the cylinder.
    pub depth: f64,
    /// A relief groove (undercut) at a shoulder rather than a ring's groove;
    /// the same geometry, named `Relief<n>`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub relief: bool,
}

/// One section of the shaft.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Section {
    /// Its shape.
    pub shape: SectionShape,
    /// Its length along the axis.
    pub length: f64,
    /// The feature at its start.
    #[serde(default)]
    pub start: EdgeFeature,
    /// The feature at its end.
    #[serde(default)]
    pub end: EdgeFeature,
    /// Retaining-ring grooves (cylinders only).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub grooves: Vec<RingGroove>,
    /// A parallel key's groove along the section (its DIN 6885 size follows from
    /// the diameter, `design::key`): its length, centred. Not modelled yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keyway: Option<f64>,
    /// An ISO metric coarse thread over the whole cylinder (a cosmetic
    /// thread of the part, `M<d>`).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub thread: bool,
    /// A wrench opening: two flats across the cylinder (cylinders only).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wrench: Option<Wrench>,
}

/// A wrench opening (Inventor's Wrench): two flats parallel to the shaft's YZ
/// plane, `width` apart across the axis (the spanner size), `length` long
/// from `at` along the section.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Wrench {
    /// Width across the flats (the spanner size s).
    pub width: f64,
    /// Distance of the flats' start from the section's start.
    pub at: f64,
    /// Length of the flats along the axis.
    pub length: f64,
}

impl Wrench {
    /// A spanner size for a cylinder of diameter `d`, `len` long: the flats
    /// about a sixth of the diameter deep each (s ≈ 0.83 d, rounded down to
    /// a whole millimetre), over the middle 60 % of the section.
    pub fn proposed(d: f64, len: f64) -> Wrench {
        let length = (len * 0.6).floor().max(1.0).min(len);
        Wrench {
            width: (d * 0.83).floor().max(1.0).min(d * 0.95),
            at: ((len - length) / 2.0).max(0.0),
            length,
        }
    }
}

/// The kind of a section, for changing a section's shape in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionKind {
    /// A cylinder.
    Cylinder,
    /// A cone.
    Cone,
    /// A polygon.
    Polygon,
}

impl Section {
    /// A cylinder D × L.
    pub fn cylinder(d: f64, length: f64) -> Section {
        Section {
            shape: SectionShape::Cylinder { d },
            length,
            start: EdgeFeature::None,
            end: EdgeFeature::None,
            grooves: Vec::new(),
            keyway: None,
            thread: false,
            wrench: None,
        }
    }

    /// Its kind.
    pub fn kind(&self) -> SectionKind {
        match self.shape {
            SectionShape::Cylinder { .. } => SectionKind::Cylinder,
            SectionShape::Cone { .. } => SectionKind::Cone,
            SectionShape::Polygon { .. } => SectionKind::Polygon,
        }
    }

    /// Changes the section to kind `kind` keeping its sizes: a cylinder's
    /// diameter becomes both of a cone's (the second a fifth smaller) or a
    /// polygon's corner circle (six sides); a cone becomes a cylinder of its
    /// first diameter. What only a cylinder carries (grooves, keyway, thread,
    /// wrench flats) goes when it stops being one.
    pub fn set_kind(&mut self, kind: SectionKind) {
        if kind == self.kind() {
            return;
        }
        let d = match self.shape {
            SectionShape::Cylinder { d } | SectionShape::Polygon { d, .. } => d,
            SectionShape::Cone { d1, .. } => d1,
        };
        self.shape = match kind {
            SectionKind::Cylinder => SectionShape::Cylinder { d },
            SectionKind::Cone => SectionShape::Cone {
                d1: d,
                d2: (d * 0.8).round().max(1.0),
            },
            SectionKind::Polygon => SectionShape::Polygon { sides: 6, d },
        };
        if kind != SectionKind::Cylinder {
            self.grooves.clear();
            self.keyway = None;
            self.thread = false;
            self.wrench = None;
        }
    }

    /// A cone D1 → D2 × L.
    pub fn cone(d1: f64, d2: f64, length: f64) -> Section {
        Section {
            shape: SectionShape::Cone { d1, d2 },
            ..Section::cylinder(d1, length)
        }
    }

    /// A polygon of `sides` on a circle of `d`, × L.
    pub fn polygon(sides: u32, d: f64, length: f64) -> Section {
        Section {
            shape: SectionShape::Polygon { sides, d },
            ..Section::cylinder(d, length)
        }
    }

    /// Diameters at its start and its end. A polygon's is the diameter of the
    /// largest circle inside it (what carries load, and what a step meets).
    pub fn diameters(&self) -> (f64, f64) {
        match self.shape {
            SectionShape::Cylinder { d } => (d, d),
            SectionShape::Cone { d1, d2 } => (d1, d2),
            SectionShape::Polygon { sides, d } => {
                let din = d * (std::f64::consts::PI / f64::from(sides.max(3))).cos();
                (din, din)
            }
        }
    }

    /// How fast its radius grows along the axis (dr/dz): 0 but for a cone.
    pub fn slope(&self) -> f64 {
        let (d1, d2) = self.diameters();
        if self.length > 0.0 {
            (d2 - d1) / 2.0 / self.length
        } else {
            0.0
        }
    }

    /// The diameter at `s` from its start (a groove's floor counts).
    pub fn diameter_at(&self, s: f64) -> f64 {
        let (d1, d2) = self.diameters();
        let t = if self.length > 0.0 {
            (s / self.length).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let d = d1 + (d2 - d1) * t;
        let groove = self
            .grooves
            .iter()
            .filter(|g| s >= g.at && s <= g.at + g.width)
            .map(|g| g.depth)
            .fold(0.0, f64::max);
        let d = d - 2.0 * groove;
        // Across the flats of a wrench opening the section is taken as the
        // circle inscribed in them (on the safe side: the two segments left
        // outside it carry a little too).
        match self.wrench {
            Some(w) if s >= w.at && s <= w.at + w.length => d.min(w.width),
            _ => d,
        }
    }

    /// A short description for lists: `Cylinder 40 × 100 mm`.
    pub fn label(&self) -> String {
        match self.shape {
            SectionShape::Cylinder { d } => {
                format!("Cylinder {} × {} mm", num(d), num(self.length))
            }
            SectionShape::Cone { d1, d2 } => {
                format!("Cone {}/{} × {} mm", num(d1), num(d2), num(self.length))
            }
            SectionShape::Polygon { sides, d } => {
                format!("Polygon {sides} × {} × {} mm", num(d), num(self.length))
            }
        }
    }
}

fn num(v: f64) -> String {
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A bore into one end of the shaft: a cylindrical hole on the axis.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bore {
    /// Its diameter.
    pub d: f64,
    /// How deep it goes from the end.
    pub depth: f64,
}

/// A shaft: its sections from the start.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShaftDesign {
    /// The sections in order along +Z.
    pub sections: Vec<Section>,
    /// A bore into the start (left) end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bore_left: Option<Bore>,
    /// A bore into the end (right) end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bore_right: Option<Bore>,
    /// A hole of this diameter through the whole shaft, on its axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub through_hole: Option<f64>,
}

impl ShaftDesign {
    /// Split Selected Section (Inventor's Shaft Generator): section `k`
    /// becomes two of half its length, the first keeping its start's edge
    /// feature, the second its end's; a cone's middle diameter is the mean of
    /// its ends; ring grooves go to the half they lie in, a keyway stays on
    /// the first half when it fits there. Refuses (nothing changes) a groove
    /// across the middle or a keyway longer than half the section.
    pub fn split(&mut self, k: usize) -> Result<(), String> {
        let s = self
            .sections
            .get(k)
            .ok_or_else(|| format!("no section {}", k + 1))?
            .clone();
        let half = s.length / 2.0;
        if half <= 0.0 {
            return Err(format!("section {}: it has no length", k + 1));
        }
        if s.grooves
            .iter()
            .any(|g| g.at < half - 1e-9 && g.at + g.width > half + 1e-9)
        {
            return Err(format!("section {}: a groove crosses its middle", k + 1));
        }
        if s.keyway.is_some_and(|l| l > half + 1e-9) {
            return Err(format!(
                "section {}: the keyway is longer than half the section",
                k + 1
            ));
        }
        if s.wrench
            .is_some_and(|w| w.at < half - 1e-9 && w.at + w.length > half + 1e-9)
        {
            return Err(format!(
                "section {}: the wrench flats cross its middle",
                k + 1
            ));
        }
        let (sa, sb) = match s.shape {
            SectionShape::Cone { d1, d2 } => {
                let m = (d1 + d2) / 2.0;
                (
                    SectionShape::Cone { d1, d2: m },
                    SectionShape::Cone { d1: m, d2 },
                )
            }
            other => (other, other),
        };
        let a = Section {
            shape: sa,
            length: half,
            start: s.start,
            end: EdgeFeature::None,
            grooves: s.grooves.iter().filter(|g| g.at < half).copied().collect(),
            keyway: s.keyway,
            thread: s.thread,
            wrench: s.wrench.filter(|w| w.at + w.length <= half + 1e-9),
        };
        let b = Section {
            shape: sb,
            length: half,
            start: EdgeFeature::None,
            end: s.end,
            grooves: s
                .grooves
                .iter()
                .filter(|g| g.at >= half)
                .map(|g| RingGroove {
                    at: g.at - half,
                    ..*g
                })
                .collect(),
            keyway: None,
            thread: s.thread,
            wrench: s.wrench.filter(|w| w.at >= half - 1e-9).map(|w| Wrench {
                at: w.at - half,
                ..w
            }),
        };
        self.sections[k] = a;
        self.sections.insert(k + 1, b);
        Ok(())
    }

    /// Inventor's starting shaft: four cylinders with chamfers at both ends.
    pub fn starter() -> ShaftDesign {
        let mut s = vec![
            Section::cylinder(30.0, 40.0),
            Section::cylinder(40.0, 60.0),
            Section::cylinder(50.0, 20.0),
            Section::cylinder(40.0, 60.0),
        ];
        s[0].start = EdgeFeature::Chamfer(1.0);
        if let Some(last) = s.last_mut() {
            last.end = EdgeFeature::Chamfer(1.0);
        }
        ShaftDesign {
            sections: s,
            ..ShaftDesign::default()
        }
    }

    /// Total length.
    pub fn length(&self) -> f64 {
        self.sections.iter().map(|s| s.length).sum()
    }

    /// Where each section starts.
    pub fn starts(&self) -> Vec<f64> {
        let mut z = 0.0;
        self.sections
            .iter()
            .map(|s| {
                let a = z;
                z += s.length;
                a
            })
            .collect()
    }

    /// The section at `z` and the distance into it.
    pub fn section_at(&self, z: f64) -> Option<(usize, f64)> {
        let mut a = 0.0;
        for (k, s) in self.sections.iter().enumerate() {
            if z <= a + s.length + 1e-9 {
                return Some((k, (z - a).max(0.0)));
            }
            a += s.length;
        }
        None
    }

    /// The load-carrying diameter at `z` (grooves count, chamfers do not).
    pub fn diameter_at(&self, z: f64) -> f64 {
        self.section_at(z)
            .map_or(0.0, |(k, s)| self.sections[k].diameter_at(s))
    }

    /// The bore's diameter at `z` (0: solid there).
    pub fn inner_at(&self, z: f64) -> f64 {
        let len = self.length();
        let left = self.bore_left.filter(|b| z <= b.depth).map_or(0.0, |b| b.d);
        let right = self
            .bore_right
            .filter(|b| z >= len - b.depth)
            .map_or(0.0, |b| b.d);
        left.max(right).max(self.through_hole.unwrap_or(0.0))
    }

    /// The bores with the end they start from (false: the start).
    pub fn bores(&self) -> impl Iterator<Item = (bool, Bore)> + '_ {
        [(false, self.bore_left), (true, self.bore_right)]
            .into_iter()
            .filter_map(|(end, b)| b.map(|b| (end, b)))
    }

    /// How far section `k`'s start (false) or end (true) feature reaches into
    /// it along the axis, as the meridian builds it: a chamfer of the larger
    /// side of a step or of a shaft end, the fillet at the foot of a step
    /// (moved to the concave side, `corner`). 0 where nothing is built.
    pub fn edge_extent(&self, k: usize, end: bool) -> f64 {
        let Some(s) = self.sections.get(k) else {
            return 0.0;
        };
        if matches!(s.shape, SectionShape::Polygon { .. }) {
            return 0.0;
        }
        let turned = |q: &Section| !matches!(q.shape, SectionShape::Polygon { .. });
        let size = |e: EdgeFeature| match e {
            EdgeFeature::Chamfer(c) | EdgeFeature::Fillet(c) => c,
            EdgeFeature::None => 0.0,
        };
        let chamfer = |e: EdgeFeature| match e {
            EdgeFeature::Chamfer(c) => c,
            _ => 0.0,
        };
        if end {
            match self.sections.get(k + 1).filter(|q| turned(q)) {
                None => chamfer(s.end),
                Some(q) => {
                    let (r2, rq) = (s.diameters().1 / 2.0, q.diameters().0 / 2.0);
                    let (e, _, _) = corner(r2, rq, s.end, q.start);
                    corner_back(r2, rq, e, s.slope())
                }
            }
        } else {
            match k
                .checked_sub(1)
                .map(|i| &self.sections[i])
                .filter(|p| turned(p))
            {
                None => chamfer(s.start),
                Some(p) => {
                    let (rp, rn) = (p.diameters().1 / 2.0, s.diameters().0 / 2.0);
                    let (_, st, _) = corner(rp, rn, p.end, s.start);
                    if rp > rn + 1e-9 {
                        match st {
                            EdgeFeature::Fillet(f) => fillet_reach(f, s.slope(), false),
                            other => size(other),
                        }
                    } else if rp < rn - 1e-9 {
                        chamfer(st)
                    } else {
                        0.0
                    }
                }
            }
        }
    }

    /// Checks the sizes; the error names the section (1-based).
    pub fn validate(&self) -> Result<(), String> {
        if self.sections.is_empty() {
            return Err("add a section first".into());
        }
        for (k, s) in self.sections.iter().enumerate() {
            let n = k + 1;
            if s.length.is_nan() || s.length <= 0.0 {
                return Err(format!("section {n}: the length must be positive"));
            }
            let (d1, d2) = s.diameters();
            if !(d1 > 0.0 && d2 > 0.0) {
                return Err(format!("section {n}: the diameter must be positive"));
            }
            if let SectionShape::Polygon { sides, .. } = s.shape
                && sides < 3
            {
                return Err(format!("section {n}: a polygon needs at least 3 sides"));
            }
            // A round section next to a polygon must clear its corners or stay
            // inside its flats, where they meet (after a chamfer of the round
            // side's edge there); two polygons must nest.
            if k > 0 {
                let p = &self.sections[k - 1];
                let chamfer = |e: EdgeFeature| match e {
                    EdgeFeature::Chamfer(c) => 2.0 * c,
                    _ => 0.0,
                };
                let meets = [
                    (p, s, s.diameters().0 - chamfer(s.start)),
                    (s, p, p.diameters().1 - chamfer(p.end)),
                ];
                for (poly, round, r) in meets {
                    if let SectionShape::Polygon { d, .. } = poly.shape
                        && !matches!(round.shape, SectionShape::Polygon { .. })
                    {
                        let inner = poly.diameters().0;
                        if r > inner - 1e-3 && r < d + 1e-3 {
                            return Err(format!(
                                "section {n}: where a round section meets a polygon (after its chamfer) \
                                 it must be larger than the corners ({d:.2} mm) or smaller than the \
                                 flats ({inner:.2} mm)"
                            ));
                        }
                    }
                }
                if let (SectionShape::Polygon { d: da, .. }, SectionShape::Polygon { d: db, .. }) =
                    (p.shape, s.shape)
                {
                    let (corners, flats) = if da <= db {
                        (da, s.diameters().0)
                    } else {
                        (db, p.diameters().0)
                    };
                    if corners > flats - 1e-3 {
                        return Err(format!(
                            "section {n}: two polygons side by side must nest: the smaller one's \
                             corners (Ø{corners:.2} mm) inside the larger one's flats \
                             (Ø{flats:.2} mm); make equal ones one section"
                        ));
                    }
                }
            }
            for g in &s.grooves {
                if !matches!(s.shape, SectionShape::Cylinder { .. }) {
                    return Err(format!("section {n}: grooves go into cylinders only"));
                }
                if !(g.width > 0.0 && g.depth > 0.0) || g.depth >= d1 / 2.0 {
                    return Err(format!(
                        "section {n}: a groove needs a width and a depth below the radius"
                    ));
                }
                if g.at < 0.0 || g.at + g.width > s.length {
                    return Err(format!("section {n}: a groove lies outside the section"));
                }
                // A groove and a chamfer or fillet on the same stretch would
                // run the outline back on itself.
                let (a0, a1) = (self.edge_extent(k, false), self.edge_extent(k, true));
                if g.at < a0 - 1e-9 || g.at + g.width > s.length - a1 + 1e-9 {
                    let side = if g.at < a0 - 1e-9 { "left" } else { "right" };
                    return Err(format!(
                        "section {n}: a groove overlaps the chamfer or fillet at its {side} end \
                         (a relief takes the edge's place: remove one of them)"
                    ));
                }
            }
            // A groove right at a step's shoulder on the larger side ends where
            // the fillet at the foot of the step begins at the latest.
            for g in &s.grooves {
                let r = d1 / 2.0;
                let turned = |q: &Section| !matches!(q.shape, SectionShape::Polygon { .. });
                let foot = if g.at <= 1e-9 {
                    k.checked_sub(1)
                        .map(|i| &self.sections[i])
                        .filter(|p| turned(p))
                        .and_then(|p| {
                            let rp = p.diameters().1 / 2.0;
                            match corner(rp, r, p.end, s.start).0 {
                                EdgeFeature::Fillet(f) if rp < r => {
                                    Some(rp + fillet_tangent(f, p.slope(), true))
                                }
                                _ => None,
                            }
                        })
                } else {
                    None
                };
                let foot = foot.or_else(|| {
                    if g.at + g.width < s.length - 1e-9 {
                        return None;
                    }
                    let q = self.sections.get(k + 1).filter(|q| turned(q))?;
                    let rq = q.diameters().0 / 2.0;
                    match corner(r, rq, s.end, q.start).1 {
                        EdgeFeature::Fillet(f) if rq < r => {
                            Some(rq + fillet_tangent(f, q.slope(), false))
                        }
                        _ => None,
                    }
                });
                if let Some(top) = foot
                    && r - g.depth < top - 1e-9
                {
                    return Err(format!(
                        "section {n}: a groove at the step reaches into the fillet at its foot \
                         (the groove's floor must stay at or above Ø{:.2} mm)",
                        2.0 * top
                    ));
                }
            }
            for e in [s.start, s.end] {
                if let EdgeFeature::Chamfer(c) | EdgeFeature::Fillet(c) = e
                    && !(c > 0.0 && c < s.length)
                {
                    return Err(format!(
                        "section {n}: a chamfer or fillet must be shorter than the section"
                    ));
                }
            }
            if s.thread {
                let SectionShape::Cylinder { d } = s.shape else {
                    return Err(format!("section {n}: threads go on cylinders only"));
                };
                let name = format!("M{}", num(d));
                if ThreadSpec::from_table(Standards::global(), ISO_METRIC, &name, false).is_none() {
                    return Err(format!(
                        "section {n}: there is no ISO metric coarse thread {name}: \
                         give the cylinder a thread's diameter"
                    ));
                }
            }
            if let Some(l) = s.keyway {
                if !matches!(s.shape, SectionShape::Cylinder { .. }) {
                    return Err(format!("section {n}: keyways go into cylinders only"));
                }
                let k =
                    crate::design::key::size_for(d1).map_err(|e| format!("section {n}: {e}"))?;
                if !(l > k.b && l <= s.length) {
                    return Err(format!(
                        "section {n}: the keyway must be longer than its width ({} mm) and fit the section",
                        k.b
                    ));
                }
            }
            if let Some(w) = s.wrench {
                let SectionShape::Cylinder { d } = s.shape else {
                    return Err(format!("section {n}: wrench flats go on cylinders only"));
                };
                if !(w.width > 0.0 && w.width < d - 1e-6) {
                    return Err(format!(
                        "section {n}: the width across the flats must be below the diameter (Ø{})",
                        num(d)
                    ));
                }
                if w.length.is_nan()
                    || w.length <= 0.0
                    || w.at < -1e-9
                    || w.at + w.length > s.length + 1e-9
                {
                    return Err(format!(
                        "section {n}: the wrench flats need a length within the section"
                    ));
                }
                let over = |a: f64, b: f64| a < w.at + w.length - 1e-9 && b > w.at + 1e-9;
                if s.grooves.iter().any(|g| over(g.at, g.at + g.width)) {
                    return Err(format!("section {n}: the wrench flats overlap a groove"));
                }
                if let Some(l) = s.keyway {
                    let k0 = (s.length - l) / 2.0;
                    if over(k0, k0 + l) {
                        return Err(format!("section {n}: the wrench flats overlap the keyway"));
                    }
                }
                if s.thread {
                    return Err(format!(
                        "section {n}: a threaded section cannot have wrench flats"
                    ));
                }
            }
        }
        let len = self.length();
        for (end, b) in self.bores() {
            let side = if end { "right" } else { "left" };
            if !(b.d > 0.0 && b.depth > 0.0 && b.depth <= len + 1e-9) {
                return Err(format!(
                    "the {side} bore needs a diameter and a depth within the shaft"
                ));
            }
            let (a, z1) = if end {
                (len - b.depth, len)
            } else {
                (0.0, b.depth)
            };
            self.wall_holds(b.d, a, z1).map_err(|z| {
                format!(
                    "the {side} bore (Ø{}) breaks through the wall at z = {z:.1} mm",
                    num(b.d)
                )
            })?;
            if let Some(t) = self.through_hole
                && b.d <= t + 1e-9
            {
                return Err(format!(
                    "the {side} bore (Ø{}) must be wider than the through hole (Ø{})",
                    num(b.d),
                    num(t)
                ));
            }
        }
        if let Some(t) = self.through_hole {
            if t.is_nan() || t <= 0.0 {
                return Err("the through hole needs a diameter".into());
            }
            self.wall_holds(t, 0.0, len).map_err(|z| {
                format!(
                    "the through hole (Ø{}) breaks through the wall at z = {z:.1} mm",
                    num(t)
                )
            })?;
        }
        if let (Some(l), Some(r)) = (self.bore_left, self.bore_right)
            && l.depth + r.depth > len + 1e-9
            && (l.d - r.d).abs() > 1e-9
        {
            return Err("the two bores overlap with different diameters".into());
        }
        Ok(())
    }

    /// Whether a hole of diameter `d` on the axis from `z0` to `z1` leaves a
    /// wall everywhere (grooves, keyways and wrench flats count); else the
    /// first `z` where it breaks through.
    fn wall_holds(&self, d: f64, z0: f64, z1: f64) -> Result<(), f64> {
        let steps = 64;
        let mut zs: Vec<f64> = (0..=steps)
            .map(|i| z0 + (z1 - z0) * f64::from(i) / f64::from(steps))
            .collect();
        // Grooves and flats narrower than a step are found at their middles.
        let starts = self.starts();
        for (k, s) in self.sections.iter().enumerate() {
            for g in &s.grooves {
                zs.push(starts[k] + g.at + g.width / 2.0);
            }
            if let Some(w) = s.wrench {
                zs.push(starts[k] + w.at + w.length / 2.0);
            }
        }
        for z in zs
            .into_iter()
            .filter(|z| *z >= z0 - 1e-9 && *z <= z1 + 1e-9)
        {
            let mut outer = self.diameter_at(z);
            if let Some((k, at)) = self.section_at(z) {
                let s = &self.sections[k];
                let (d0, _) = s.diameters();
                if let (Some(l), Ok(key)) = (s.keyway, crate::design::key::size_for(d0)) {
                    let k0 = (s.length - l) / 2.0;
                    if at >= k0 && at <= k0 + l {
                        outer = outer.min(d0 - 2.0 * key.t1);
                    }
                }
            }
            if d >= outer - 1e-6 {
                return Err(z);
            }
        }
        Ok(())
    }

    /// The design with its first section `d` across at the start (a shaft
    /// seated in a picked hole or on a picked cylinder): every diameter moves
    /// by the same amount when that keeps the design valid (the steps keep
    /// their heights), else only the first section changes. Errors when
    /// neither is valid (nothing changes).
    pub fn fitted_to(&self, d: f64) -> Result<ShaftDesign, String> {
        let first = self
            .sections
            .first()
            .ok_or("add a section first")?
            .diameters()
            .0;
        if d.is_nan() || d <= 0.0 {
            return Err("the picked diameter must be positive".into());
        }
        let delta = d - first;
        if delta.abs() < 1e-9 {
            return Ok(self.clone());
        }
        let grow = |s: &mut Section, delta: f64| {
            s.shape = match s.shape {
                SectionShape::Cylinder { d } => SectionShape::Cylinder { d: d + delta },
                SectionShape::Cone { d1, d2 } => SectionShape::Cone {
                    d1: d1 + delta,
                    d2: d2 + delta,
                },
                SectionShape::Polygon { sides, d } => {
                    // The inscribed circle moves by `delta`.
                    let c = (std::f64::consts::PI / f64::from(sides.max(3))).cos();
                    SectionShape::Polygon {
                        sides,
                        d: d + delta / c,
                    }
                }
            };
            if let Some(w) = s.wrench.as_mut() {
                w.width += delta;
            }
        };
        let mut all = self.clone();
        for s in &mut all.sections {
            grow(s, delta);
        }
        let first_err = match all.validate() {
            Ok(()) => return Ok(all),
            Err(e) => e,
        };
        let mut one = self.clone();
        if let Some(s) = one.sections.first_mut() {
            grow(s, delta);
        }
        one.validate().map(|()| one).map_err(|_| first_err)
    }

    /// The stepped body's definition (see the module doc for its face roles).
    pub fn axial_op(&self) -> Result<AxialOp, String> {
        self.validate()?;
        let mut runs: Vec<AxialRun> = Vec::new();
        let mut chain: Option<([f64; 2], Vec<AxialSeg>)> = None;
        let starts = self.starts();
        let n = self.sections.len();
        for (k, s) in self.sections.iter().enumerate() {
            let tag = format!("S{}", k + 1);
            let z0 = starts[k];
            let z1 = z0 + s.length;
            if let SectionShape::Polygon { sides, d } = s.shape {
                if let Some((from, segs)) = chain.take() {
                    runs.push(turned(from, segs, &format!("{tag}:Shoulder")));
                }
                let across = d * (std::f64::consts::PI / f64::from(sides)).cos();
                runs.push(AxialRun {
                    shape: AxialShape::Hexagon {
                        across,
                        z0,
                        z1,
                        role: tag.clone(),
                        sides,
                        start_cone: None,
                        end_cone: None,
                    },
                    after: Some(if k + 1 == n {
                        "End".into()
                    } else {
                        format!("S{}:Shoulder", k + 2)
                    }),
                });
                continue;
            }
            let (d1, d2) = s.diameters();
            let (r1, r2) = (d1 / 2.0, d2 / 2.0);
            // The previous section's end radius, when it was turned (a step).
            let prev = (k > 0)
                .then(|| &self.sections[k - 1])
                .filter(|p| !matches!(p.shape, SectionShape::Polygon { .. }));
            let (from, segs) = chain.get_or_insert_with(|| {
                // A new chain: at the shaft's start, or after a polygon.
                match (k, s.start) {
                    (0, EdgeFeature::Chamfer(c)) => ([r1 - c, z0], Vec::new()),
                    _ => ([r1, z0], Vec::new()),
                }
            });
            if k == 0 {
                if let EdgeFeature::Chamfer(c) = s.start {
                    segs.push(line(r1, z0 + c, &format!("{tag}:Chamfer")));
                }
            } else if let Some(p) = prev {
                let rp = p.diameters().1 / 2.0;
                let slopes = (p.slope(), s.slope());
                step(segs, (rp, r1), z0, (p.end, s.start), slopes, &tag, k);
            } else if segs.is_empty() {
                // After a polygon: a chamfer of this section's start.
                if let EdgeFeature::Chamfer(c) = s.start {
                    *from = [r1 - c, z0];
                    segs.push(line(r1, z0 + c, &format!("{tag}:Chamfer")));
                }
            }
            for (g, gr) in s.grooves.iter().enumerate() {
                let gt = if gr.relief {
                    format!("{tag}:Relief{}", g + 1)
                } else {
                    format!("{tag}:Groove{}", g + 1)
                };
                let (a, b) = (z0 + gr.at, z0 + gr.at + gr.width);
                segs.push(line(r1, a, &tag));
                segs.push(line(r1 - gr.depth, a, &format!("{gt}:Side1")));
                segs.push(line(r1 - gr.depth, b, &format!("{gt}:Floor")));
                segs.push(line(r1, b, &format!("{gt}:Side2")));
            }
            // The section's end: the shaft's end, a polygon next, or a step (the
            // next section draws the step).
            let next_turned = self
                .sections
                .get(k + 1)
                .is_some_and(|q| !matches!(q.shape, SectionShape::Polygon { .. }));
            let chamfer_here = !next_turned || k + 1 == n;
            match s.end {
                EdgeFeature::Chamfer(c) if chamfer_here => {
                    let rc = r2 + (r1 - r2) * c / s.length;
                    segs.push(line(rc, z1 - c, &tag));
                    segs.push(line(r2 - c, z1, &format!("{tag}:EndChamfer")));
                }
                _ if next_turned && k + 1 < n => {
                    // The step: the corner's own features need the point before it.
                    let q = &self.sections[k + 1];
                    let rq = q.diameters().0 / 2.0;
                    let (end, _, _) = corner(r2, rq, s.end, q.start);
                    let back = corner_back(r2, rq, end, s.slope());
                    let rb = r2 + (r1 - r2) * back / s.length;
                    segs.push(line(rb, z1 - back, &tag));
                }
                _ => segs.push(line(r2, z1, &tag)),
            }
            if (k + 1 == n || !next_turned)
                && let Some((from, segs)) = chain.take()
            {
                let after = if k + 1 == n {
                    "End".to_owned()
                } else {
                    format!("S{}:Shoulder", k + 2)
                };
                runs.push(turned(from, segs, &after));
            }
        }
        // A groove at the shaft's very start or end, or beside a polygon: its
        // side lies in the plane of the disc or the planar face joining the
        // runs, which came back over it (the solid failed, or the bore into that
        // end found nothing to cut). That face takes its place.
        for run in &mut runs {
            let AxialShape::Turned { from, segs } = &mut run.shape else {
                continue;
            };
            while segs.len() > 1
                && segs[0].arc.is_none()
                && (segs[0].to[1] - from[1]).abs() <= 1e-12
            {
                *from = segs.remove(0).to;
            }
            while segs.len() > 1 {
                let n = segs.len();
                let a = segs[n - 2].to;
                if (segs[n - 1].to[1] - a[1]).abs() > 1e-12 || segs[n - 1].arc.is_some() {
                    break;
                }
                segs.pop();
            }
        }
        Ok(AxialOp {
            runs,
            first_cap: Some("Start".into()),
            ..AxialOp::default()
        })
    }
}

/// How far before a step the larger side's chamfer or the corner fillet starts.
/// The features of the corner between a section's `end` and the next one's
/// `start`, moved to where they can be: a fillet only fits the concave foot of
/// a step, so a fillet given on the larger side goes there; the second value
/// says whether the fillet came from the other side (its name follows the side
/// that asked for it).
fn corner(
    r_end: f64,
    r_next: f64,
    end: EdgeFeature,
    start: EdgeFeature,
) -> (EdgeFeature, EdgeFeature, bool) {
    if r_end < r_next {
        if let (EdgeFeature::None, EdgeFeature::Fillet(f)) = (end, start) {
            return (EdgeFeature::Fillet(f), EdgeFeature::None, true);
        }
    } else if r_end > r_next
        && let (EdgeFeature::Fillet(f), EdgeFeature::None) = (end, start)
    {
        return (EdgeFeature::None, EdgeFeature::Fillet(f), true);
    }
    (end, start, false)
}

/// How far from the corner a fillet of radius `f` touches the two lines meeting
/// there, square to the shoulder and along a section of slope `s` (dr/dz): at
/// the end of that section before a step up (`up`), or at its start after a
/// step down. `f` for a cylinder; a cone leans the corner open or shut.
fn fillet_tangent(f: f64, s: f64, up: bool) -> f64 {
    let n = s.hypot(1.0);
    f * if up { n - s } else { n + s }
}

/// How far along the axis that fillet reaches into its section.
fn fillet_reach(f: f64, s: f64, up: bool) -> f64 {
    fillet_tangent(f, s, up) / s.hypot(1.0)
}

/// `slope`: the section's dr/dz (a fillet on a cone touches it farther or nearer).
fn corner_back(r_end: f64, r_next: f64, end: EdgeFeature, slope: f64) -> f64 {
    if r_end > r_next {
        // Stepping down: this section is the larger, its edge may be chamfered.
        match end {
            EdgeFeature::Chamfer(c) => c,
            _ => 0.0,
        }
    } else if r_end < r_next {
        // Stepping up: the corner at this section's end is concave.
        match end {
            EdgeFeature::Fillet(f) => fillet_reach(f, slope, true),
            EdgeFeature::Chamfer(f) => f,
            EdgeFeature::None => 0.0,
        }
    } else {
        0.0
    }
}

/// The step between a section ending at radius `rp` and the next starting at
/// `rn`, at height `z`. The previous segment ended `corner_back` before `z`.
/// `slopes`: dr/dz of the previous section and of this one, so a fillet at
/// the foot of the step is tangent to a cone as well as to the shoulder.
fn step(
    segs: &mut Vec<AxialSeg>,
    (rp, rn): (f64, f64),
    z: f64,
    (end, start): (EdgeFeature, EdgeFeature),
    (slope_p, slope_n): (f64, f64),
    tag: &str,
    k: usize,
) {
    let prev = format!("S{k}");
    if (rp - rn).abs() < 1e-9 {
        return;
    }
    let (end, start, moved) = corner(rp, rn, end, start);
    // The fillet's name: the section that asked for it.
    let (down_fillet, up_fillet) = if moved {
        (prev.clone(), tag.to_owned())
    } else {
        (tag.to_owned(), prev.clone())
    };
    if rp > rn {
        // Down: the convex edge of the previous (larger) section, then the
        // shoulder, then the concave foot of this one.
        if let EdgeFeature::Chamfer(c) = end {
            segs.push(line(rp - c, z, &format!("{prev}:EndChamfer")));
        }
        match start {
            EdgeFeature::Fillet(f) => {
                // Tangent to the shoulder and to this section's side.
                let t = fillet_tangent(f, slope_n, false);
                let n = slope_n.hypot(1.0);
                segs.push(line(rn + t, z, &format!("{tag}:Shoulder")));
                segs.push(arc(
                    rn + slope_n * t / n,
                    z + t / n,
                    [rn + t, z + f],
                    &format!("{down_fillet}:Fillet"),
                ));
            }
            EdgeFeature::Chamfer(c) => {
                segs.push(line(rn + c, z, &format!("{tag}:Shoulder")));
                segs.push(line(rn, z + c, &format!("{tag}:Chamfer")));
            }
            EdgeFeature::None => segs.push(line(rn, z, &format!("{tag}:Shoulder"))),
        }
    } else {
        // Up: the concave corner at the previous section's end, the shoulder,
        // the convex edge of this (larger) section.
        match end {
            EdgeFeature::Fillet(f) => {
                // It starts where the previous side ended (`corner_back`).
                let t = fillet_tangent(f, slope_p, true);
                segs.push(arc(
                    rp + t,
                    z,
                    [rp + t, z - f],
                    &format!("{up_fillet}:Fillet"),
                ));
            }
            EdgeFeature::Chamfer(c) => {
                segs.push(line(rp + c, z, &format!("{prev}:EndChamfer")));
            }
            EdgeFeature::None => {}
        }
        match start {
            EdgeFeature::Chamfer(c) => {
                segs.push(line(rn - c, z, &format!("{tag}:Shoulder")));
                segs.push(line(rn, z + c, &format!("{tag}:Chamfer")));
            }
            _ => segs.push(line(rn, z, &format!("{tag}:Shoulder"))),
        }
    }
}

fn line(r: f64, z: f64, role: &str) -> AxialSeg {
    AxialSeg {
        to: [r, z],
        arc: None,
        role: role.to_owned(),
    }
}

/// A concave corner's quarter circle: clockwise in (r, z) seen with r to the
/// right and z up.
fn arc(r: f64, z: f64, centre: [f64; 2], role: &str) -> AxialSeg {
    AxialSeg {
        to: [r, z],
        arc: Some((centre, false)),
        role: role.to_owned(),
    }
}

fn turned(from: [f64; 2], segs: Vec<AxialSeg>, after: &str) -> AxialRun {
    // A groove at a section's very start or end repeats a point, goes on along
    // the shoulder, or comes back along it (a groove beside a step or beside a
    // groove of the next section): drop segments of no length and join radial
    // lines at one height into one, the way it finally goes. A meridian running
    // back on itself made a face of no thickness, and the solid failed the
    // Euler–Poincaré check.
    let mut out: Vec<AxialSeg> = Vec::with_capacity(segs.len());
    let start_of = |out: &[AxialSeg], i: usize| if i == 0 { from } else { out[i - 1].to };
    for s in segs {
        let last = out.last().map_or(from, |p| p.to);
        if (s.to[0] - last[0]).hypot(s.to[1] - last[1]) <= 1e-9 {
            continue;
        }
        let radial = |a: [f64; 2], b: [f64; 2]| (b[1] - a[1]).abs() <= 1e-12;
        if let Some(p) = out.last()
            && p.arc.is_none()
            && s.arc.is_none()
        {
            let p0 = start_of(&out, out.len() - 1);
            if radial(p0, p.to) && radial(last, s.to) {
                // Walls in line keep their own section names only when they do
                // not overlap; one radial line from p's start to s's end.
                let same_way = (p.to[0] - p0[0]) * (s.to[0] - p0[0]) > 0.0;
                if (s.to[0] - p0[0]).abs() <= 1e-9 {
                    out.pop();
                    continue;
                }
                let role = if same_way {
                    p.role.clone()
                } else {
                    s.role.clone()
                };
                if let Some(p) = out.last_mut() {
                    p.to = s.to;
                    p.role = role;
                }
                continue;
            }
        }
        out.push(s);
    }
    AxialRun {
        shape: AxialShape::Turned { from, segs: out },
        after: Some(after.to_owned()),
    }
}

/// The shaft as a part of its own (one `Axial` feature about Z, starting at the
/// origin). Errors leave nothing made.
pub fn part(design: &ShaftDesign) -> Result<PartDocument, String> {
    let op = design.axial_op()?;
    let mut part = PartDocument {
        exact_only: true,
        generator: Some(crate::design::Generator::Shaft {
            design: design.clone(),
            loads: None,
        }),
        ..Default::default()
    };
    let id = part
        .add_body_op(BodyOpFeature::new(BodyOp::Axial(op)))
        .map_err(|e: PartError| e.to_string())?;
    let starts = design.starts();
    let opts = SketchOptions {
        auto_project_origin: false,
        auto_reference_edges: false,
        ..Default::default()
    };
    for (k, s) in design.sections.iter().enumerate() {
        if let (Some(l), SectionShape::Cylinder { d }) = (s.keyway, s.shape) {
            keyway_cut(&mut part, d, starts[k] + s.length / 2.0, l, &opts)
                .map_err(|e| format!("section {}: the keyway: {e}", k + 1))?;
        }
    }
    for (k, s) in design.sections.iter().enumerate() {
        if let (Some(w), SectionShape::Cylinder { d }) = (s.wrench, s.shape) {
            // Past the section's end where nothing beside it reaches the
            // flats' planes (a shaft end, a thinner neighbour): no tool face
            // flush with an end face.
            let clear = |q: Option<&Section>| {
                q.is_none_or(|q| {
                    let (a, b) = q.diameters();
                    let r = match q.shape {
                        SectionShape::Polygon { d, .. } => d,
                        _ => a.max(b),
                    } / 2.0;
                    r <= w.width / 2.0 + 1e-6
                })
            };
            let before = if w.at <= 1e-9 && clear(k.checked_sub(1).map(|i| &design.sections[i])) {
                1.0
            } else {
                0.0
            };
            let after = if w.at + w.length >= s.length - 1e-9 && clear(design.sections.get(k + 1)) {
                1.0
            } else {
                0.0
            };
            let z0 = starts[k] + w.at - before;
            let z1 = starts[k] + w.at + w.length + after;
            wrench_cut(&mut part, d, w.width, z0, z1, &opts)
                .map_err(|e| format!("section {}: the wrench flats: {e}", k + 1))?;
        }
    }
    let len = design.length();
    for (end, b) in design.bores() {
        bore_cut(&mut part, &b, end, len, &opts)
            .map_err(|e| format!("the {} bore: {e}", if end { "right" } else { "left" }))?;
    }
    if let Some(t) = design.through_hole {
        bore_cut(
            &mut part,
            // Past the far end: a cap flush with it left a skin.
            &Bore {
                d: t,
                depth: len + 1.0,
            },
            false,
            len,
            &opts,
        )
        .map_err(|e| format!("the through hole: {e}"))?;
    }
    for (k, s) in design.sections.iter().enumerate() {
        if !s.thread {
            continue;
        }
        let SectionShape::Cylinder { d } = s.shape else {
            return Err(format!("section {}: threads go on cylinders", k + 1));
        };
        let name = format!("M{}", num(d));
        let spec = ThreadSpec::from_table(Standards::global(), ISO_METRIC, &name, false)
            .ok_or_else(|| format!("section {}: no ISO metric thread {name}", k + 1))?;
        let role = format!("{id}:S{}", k + 1);
        let z = starts[k] + s.length / 2.0;
        let hint = Point3::new(d / 2.0, 0.0, z);
        let face = part
            .body
            .faces()
            .find(|(_, f)| f.name.as_deref() == Some(role.as_str()))
            .and_then(|(fid, _)| crate::part::shell::face_ref(&part.body, fid, Some(hint)))
            .ok_or_else(|| format!("section {}: its cylinder was not found", k + 1))?;
        part.add_thread(ThreadFeature::new(face, spec))
            .map_err(|e| e.to_string())?;
    }
    Ok(part)
}

/// The parallel key's groove of a cylinder of diameter `d` (DIN 6885 form A:
/// rounded ends, width b, depth t1 below the top line), `l` long, centred at
/// `zc`, on the +X side: a slot sketched on a plane square to X at the
/// groove's floor and cut outwards (Extrude Cut past the cylinder).
fn keyway_cut(
    part: &mut PartDocument,
    d: f64,
    zc: f64,
    l: f64,
    opts: &SketchOptions,
) -> Result<(), String> {
    let k = crate::design::key::size_for(d)?;
    let floor = d / 2.0 - k.t1;
    let w = part
        .add_work(hidden_work(WorkDef::Plane(WorkPlaneDef::Offset {
            base: PlaneRef::Origin(OriginPlane::YZ),
            distance: floor,
        })))
        .map_err(|e| e.to_string())?;
    let i = part
        .create_sketch(
            SketchPlacement {
                plane: PlaneRef::Work(w),
                ..Default::default()
            },
            opts,
        )
        .map_err(|e| e.to_string())?;
    let pl = part.sketches[i].sketch.plane.clone();
    let e1 = pl.project(&Point3::new(floor, 0.0, zc - l / 2.0));
    let e2 = pl.project(&Point3::new(floor, 0.0, zc + l / 2.0));
    part.sketches[i]
        .sketch
        .add_slot_overall(Point2::new(e1.x, e1.y), Point2::new(e2.x, e2.y), k.b)
        .map_err(|e| e.to_string())?;
    let mid = pl.project(&Point3::new(floor, 0.0, zc));
    cut_region(
        part,
        i,
        Point2::new(mid.x, mid.y),
        k.t1 + 1.0,
        pl.normal.x < 0.0,
    )
}

/// The two flats of a wrench opening on a cylinder of diameter `d`: a
/// rectangle each side of the axis on the XZ plane, from `width / 2` out past
/// the cylinder and from `z0` to `z1`, cut through both ways (symmetric).
fn wrench_cut(
    part: &mut PartDocument,
    d: f64,
    width: f64,
    z0: f64,
    z1: f64,
    opts: &SketchOptions,
) -> Result<(), String> {
    let i = part
        .create_sketch(SketchPlacement::on_origin_plane(OriginPlane::XZ), opts)
        .map_err(|e| e.to_string())?;
    let pl = part.sketches[i].sketch.plane.clone();
    let out = d / 2.0 + 1.0;
    let mut seeds = Vec::new();
    for side in [1.0, -1.0] {
        let a = pl.project(&Point3::new(side * width / 2.0, 0.0, z0));
        let b = pl.project(&Point3::new(side * out, 0.0, z1));
        part.sketches[i]
            .sketch
            .add_rectangle_two_point(Point2::new(a.x, a.y), Point2::new(b.x, b.y))
            .map_err(|e| e.to_string())?;
        let m = pl.project(&Point3::new(
            side * (width / 2.0 + out) / 2.0,
            0.0,
            (z0 + z1) / 2.0,
        ));
        seeds.push(Point2::new(m.x, m.y));
    }
    let regions = part.sketches[i].sketch.regions();
    let profiles = seeds
        .iter()
        .map(|&seed| {
            regions
                .iter()
                .find(|r| r.contains(seed))
                .map(|r| ProfileRef::of(r, seed))
                .ok_or("its outline is not closed")
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut e = ExtrudeFeature::new(profiles, d + 2.0);
    e.operation = Operation::Cut;
    e.direction = ExtentDirection::Symmetric;
    part.add_extrude(i, e).map_err(|e| e.to_string())?;
    Ok(())
}

/// A bore: a circle on the end's plane cut `depth` into the shaft.
fn bore_cut(
    part: &mut PartDocument,
    b: &Bore,
    end: bool,
    len: f64,
    opts: &SketchOptions,
) -> Result<(), String> {
    let placement = if end {
        let w = part
            .add_work(hidden_work(WorkDef::Plane(WorkPlaneDef::Offset {
                base: PlaneRef::Origin(OriginPlane::XY),
                distance: len,
            })))
            .map_err(|e| e.to_string())?;
        SketchPlacement {
            plane: PlaneRef::Work(w),
            ..Default::default()
        }
    } else {
        SketchPlacement::on_origin_plane(OriginPlane::XY)
    };
    let i = part
        .create_sketch(placement, opts)
        .map_err(|e| e.to_string())?;
    let pl = part.sketches[i].sketch.plane.clone();
    let c = pl.project(&Point3::new(0.0, 0.0, if end { len } else { 0.0 }));
    let c = Point2::new(c.x, c.y);
    part.sketches[i]
        .sketch
        .add_circle(c, b.d / 2.0)
        .map_err(|e| e.to_string())?;
    // Into the shaft: -Z from the end, +Z from the start.
    let into = if end { -1.0 } else { 1.0 };
    cut_region(part, i, c, b.depth, pl.normal.z * into < 0.0)
}

/// Extrude Cut of the region of sketch `i` round `seed`, `dist` along the
/// sketch's normal (`flip`: against it).
fn cut_region(
    part: &mut PartDocument,
    i: usize,
    seed: Point2,
    dist: f64,
    flip: bool,
) -> Result<(), String> {
    let regions = part.sketches[i].sketch.regions();
    let r = regions
        .iter()
        .find(|r| r.contains(seed))
        .ok_or("its outline is not closed")?;
    let mut e = ExtrudeFeature::new(vec![ProfileRef::of(r, seed)], dist);
    e.operation = Operation::Cut;
    if flip {
        e.direction = ExtentDirection::Flipped;
    }
    part.add_extrude(i, e).map_err(|e| e.to_string())?;
    Ok(())
}

fn hidden_work(def: WorkDef) -> WorkFeature {
    let mut w = WorkFeature::new(def);
    w.visible = false;
    w
}

/// Volume of the design's solid of revolution (polygons as their own prism),
/// chamfers and fillets left out: the calculation's mass model.
pub fn volume(design: &ShaftDesign) -> f64 {
    let pi = std::f64::consts::PI;
    design
        .sections
        .iter()
        .map(|s| match s.shape {
            SectionShape::Cylinder { d } => {
                let grooves: f64 = s
                    .grooves
                    .iter()
                    .map(|g| pi / 4.0 * (d * d - (d - 2.0 * g.depth).powi(2)) * g.width)
                    .sum();
                let key = s
                    .keyway
                    .and_then(|l| crate::design::key::size_for(d).ok().map(|k| (l, k)))
                    .map_or(0.0, |(l, k)| keyway_volume(d, k.b, k.t1, l));
                let flats = s.wrench.map_or(0.0, |w| {
                    2.0 * segment_area(d / 2.0, w.width / 2.0) * w.length
                });
                pi / 4.0 * d * d * s.length - grooves - key - flats
            }
            SectionShape::Cone { d1, d2 } => pi / 12.0 * s.length * (d1 * d1 + d1 * d2 + d2 * d2),
            SectionShape::Polygon { sides, d } => {
                let n = f64::from(sides);
                let r = d / 2.0;
                0.5 * n * r * r * (2.0 * pi / n).sin() * s.length
            }
        })
        .sum::<f64>()
        - design
            .bores()
            .map(|(_, b)| pi / 4.0 * b.d * b.d * b.depth)
            .sum::<f64>()
        - design.through_hole.map_or(0.0, |t| {
            // Beside the bores, which are wider and took their stretch already.
            let bored: f64 = design.bores().map(|(_, b)| b.depth).sum();
            pi / 4.0 * t * t * (design.length() - bored).max(0.0)
        })
}

/// The area of a circle of radius `r` beyond a chord `c` from its centre.
pub fn segment_area(r: f64, c: f64) -> f64 {
    if c >= r {
        return 0.0;
    }
    let h = (r * r - c * c).max(0.0).sqrt();
    r * r * (c / r).acos() - c * h
}

/// What a rounded-end keyway of width `b`, depth `t1` (below the top line)
/// and length `l` takes from a cylinder of diameter `d`: the height of the
/// cylinder above the flat floor, integrated over the slot (a rectangle of
/// l - b and a disc of b), by Simpson's rule across the width.
pub fn keyway_volume(d: f64, b: f64, t1: f64, l: f64) -> f64 {
    let r = d / 2.0;
    let h = |y: f64| ((r * r - y * y).max(0.0).sqrt() - (r - t1)).max(0.0);
    let n = 200;
    let step = b / f64::from(n);
    let (mut strip, mut disc) = (0.0, 0.0);
    for i in 0..=n {
        let y = -b / 2.0 + step * f64::from(i);
        let w = if i == 0 || i == n {
            1.0
        } else if i % 2 == 1 {
            4.0
        } else {
            2.0
        };
        strip += w * h(y);
        disc += w * h(y) * 2.0 * ((b / 2.0).powi(2) - y * y).max(0.0).sqrt();
    }
    (strip * (l - b) + disc) * step / 3.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn split_selected_section() {
        let mut d = ShaftDesign::starter();
        let n = d.sections.len();
        let len = d.length();
        d.sections[1].grooves.push(RingGroove {
            at: 40.0,
            width: 2.0,
            depth: 1.0,
            relief: false,
        });
        d.split(1).unwrap();
        assert_eq!(d.sections.len(), n + 1);
        assert!((d.length() - len).abs() < 1e-9);
        assert_eq!(d.sections[1].grooves.len(), 0);
        assert_eq!(d.sections[2].grooves[0].at, 10.0);
        // A cone halves at its mean diameter.
        let mut c = ShaftDesign {
            sections: vec![Section {
                shape: SectionShape::Cone { d1: 20.0, d2: 40.0 },
                ..Section::cylinder(20.0, 50.0)
            }],
            ..ShaftDesign::default()
        };
        c.split(0).unwrap();
        assert_eq!(
            c.sections[0].shape,
            SectionShape::Cone { d1: 20.0, d2: 30.0 }
        );
        assert_eq!(
            c.sections[1].shape,
            SectionShape::Cone { d1: 30.0, d2: 40.0 }
        );
        // A groove across the middle refuses and changes nothing.
        let mut g = ShaftDesign::starter();
        g.sections[1].grooves.push(RingGroove {
            at: 29.0,
            width: 2.0,
            depth: 1.0,
            relief: false,
        });
        let before = g.clone();
        assert!(g.split(1).is_err());
        assert_eq!(g, before);
    }

    use super::*;

    fn built(d: &ShaftDesign) -> PartDocument {
        let mut p = match part(d) {
            Ok(p) => p,
            Err(e) => panic!("shaft: {e}"),
        };
        if let Err(e) = p.regenerate() {
            panic!("regenerate: {e}");
        }
        assert!(
            p.feature_health.is_empty(),
            "health: {:?}",
            p.feature_health
        );
        p
    }

    fn solid_volume(p: &PartDocument) -> f64 {
        p.exact_bodies
            .0
            .first()
            .and_then(|b| b.volume_at(1e-3))
            .unwrap_or(0.0)
    }

    /// One cylinder: π/4 d² L, with its caps and wall named.
    #[test]
    fn a_cylinder_is_a_cylinder() {
        let d = ShaftDesign {
            sections: vec![Section::cylinder(20.0, 50.0)],
            ..ShaftDesign::default()
        };
        let p = built(&d);
        let v = solid_volume(&p);
        let want = std::f64::consts::PI / 4.0 * 400.0 * 50.0;
        assert!((v - want).abs() / want < 2e-3, "{v} vs {want}");
    }

    /// Steps with chamfers and a fillet, a groove, a cone and a hexagon:
    /// every combination builds, and the volume matches the sections' (the
    /// chamfers and the fillet take a little).
    #[test]
    fn stepped_shaft_builds() {
        let mut d = ShaftDesign::starter();
        d.sections[1].start = EdgeFeature::Fillet(1.5);
        d.sections[2].end = EdgeFeature::Chamfer(1.0);
        d.sections[3].grooves.push(RingGroove {
            at: 30.0,
            width: 1.6,
            depth: 1.0,
            relief: false,
        });
        d.sections[1].grooves.push(RingGroove {
            at: 56.0,
            width: 2.0,
            depth: 0.4,
            relief: true,
        });
        d.sections[0].thread = true;
        d.sections.push(Section::cone(40.0, 34.0, 20.0));
        d.sections.push(Section::polygon(6, 30.0, 15.0));
        let p = built(&d);
        let v = solid_volume(&p);
        let want = volume(&d);
        assert!((want - v).abs() / want < 0.01, "{v} vs {want}");
        let names: Vec<String> = p.body.faces().filter_map(|(_, f)| f.name.clone()).collect();
        for role in [
            "Start",
            "End",
            "S2:Fillet",
            "S4:Groove1:Floor",
            "S2:Relief1:Floor",
            "S6:1",
        ] {
            assert!(
                names.iter().any(|n| n.ends_with(&format!(":{role}"))),
                "{role} missing in {names:?}"
            );
        }
    }

    /// A polygon first and in the middle.
    #[test]
    fn polygons_anywhere() {
        let d = ShaftDesign {
            sections: vec![
                Section::polygon(4, 30.0, 10.0),
                Section::cylinder(20.0, 30.0),
                Section::polygon(6, 24.0, 10.0),
                Section::cylinder(20.0, 30.0),
            ],
            ..ShaftDesign::default()
        };
        let p = built(&d);
        let v = solid_volume(&p);
        let want = volume(&d);
        assert!((v - want).abs() / want < 3e-3, "{v} vs {want}");
    }

    /// Every corner treatment next to a relief at the step, stepping up and
    /// down: the meridian never runs back on itself and the body builds with
    /// its sections' volume (the owner's relief after a chamfered step gave an
    /// invalid solid).
    #[test]
    fn reliefs_beside_every_corner() {
        let edges = [
            EdgeFeature::None,
            EdgeFeature::Chamfer(1.0),
            EdgeFeature::Fillet(1.0),
        ];
        let relief = RingGroove {
            at: 0.0,
            width: 2.5,
            depth: 0.4,
            relief: true,
        };
        let mut cases = Vec::new();
        for (da, db) in [(30.0, 40.0), (40.0, 30.0)] {
            for end in edges {
                for start in edges {
                    for relief_in_b in [true, false] {
                        let mut a = Section::cylinder(da, 40.0);
                        let mut b = Section::cylinder(db, 40.0);
                        a.end = end;
                        b.start = start;
                        if relief_in_b {
                            b.grooves.push(relief);
                        } else {
                            a.grooves.push(RingGroove { at: 37.5, ..relief });
                        }
                        cases.push(vec![a, b]);
                    }
                }
            }
        }
        // The shaft's own ends and a polygon's sides.
        let mut first = Section::cylinder(30.0, 40.0);
        first.start = EdgeFeature::Chamfer(1.0);
        first.grooves.push(relief);
        cases.push(vec![first.clone()]);
        let mut last = Section::cylinder(30.0, 40.0);
        last.end = EdgeFeature::Chamfer(1.0);
        last.grooves.push(RingGroove { at: 37.5, ..relief });
        cases.push(vec![Section::polygon(6, 40.0, 10.0), first, last]);
        let mut failed = Vec::new();
        let mut refused = 0;
        for sections in cases {
            let d = ShaftDesign {
                sections,
                ..ShaftDesign::default()
            };
            let case = format!("{:?}", d.sections);
            let plain = d
                .sections
                .iter()
                .all(|s| s.start == EdgeFeature::None && s.end == EdgeFeature::None);
            if let Err(e) = d.validate() {
                if plain || !e.contains("overlaps") {
                    failed.push(format!("{case}: {e}"));
                }
                refused += 1;
                continue;
            }
            // The meridian never runs back along the axis.
            let op = d.axial_op().unwrap();
            for run in &op.runs {
                if let AxialShape::Turned { from, segs } = &run.shape {
                    let mut z = from[1];
                    for sg in segs {
                        if sg.to[1] < z - 1e-9 {
                            failed.push(format!("{case}: back to z {} from {z}", sg.to[1]));
                        }
                        z = sg.to[1];
                    }
                }
            }
            let mut p = match part(&d) {
                Ok(p) => p,
                Err(e) => {
                    failed.push(format!("{case}: {e}"));
                    continue;
                }
            };
            if let Err(e) = p.regenerate() {
                failed.push(format!("{case}: {e}"));
                continue;
            }
            if !p.feature_health.is_empty() {
                failed.push(format!("{case}: {:?}", p.feature_health));
                continue;
            }
            let v = solid_volume(&p);
            let want = volume(&d);
            if (v - want).abs() / want > 0.01 {
                failed.push(format!("{case}: volume {v} vs {want}"));
            }
        }
        assert!(failed.is_empty(), "{failed:#?}");
        // Some combinations do overlap (a chamfer of the larger side, a fillet
        // at the foot) and those are refused, not built inside out.
        assert!(refused >= 6, "{refused}");
    }

    /// A DIN 6885 keyway (Ø40: 12 × 8, t1 5) and bores at both ends take
    /// what they should: the slot's volume under the cylinder, π/4 d² depth.
    #[test]
    fn keyways_and_bores_are_cut() {
        let mut d = ShaftDesign::starter();
        d.sections[1].keyway = Some(45.0);
        d.bore_left = Some(Bore {
            d: 12.0,
            depth: 30.0,
        });
        d.bore_right = Some(Bore {
            d: 16.0,
            depth: 25.0,
        });
        let p = built(&d);
        let v = solid_volume(&p);
        let want = volume(&d);
        let key = keyway_volume(40.0, 12.0, 5.0, 45.0);
        assert!(key > 2000.0 && key < 12.0 * 5.0 * 45.0, "{key}");
        assert!((v - want).abs() / want < 3e-3, "{v} vs {want}");
        // Without them the solid is that much larger.
        let plain = solid_volume(&built(&ShaftDesign::starter()));
        let bores = std::f64::consts::PI / 4.0 * (144.0 * 30.0 + 256.0 * 25.0);
        assert!(
            ((plain - v) - (key + bores)).abs() < 0.01 * (key + bores),
            "{} vs {}",
            plain - v,
            key + bores
        );
        // A bore through the wall is refused.
        d.bore_left = Some(Bore {
            d: 30.5,
            depth: 30.0,
        });
        assert!(d.validate().is_err());
    }

    #[test]
    fn bad_sizes_are_refused() {
        let mut d = ShaftDesign::starter();
        d.sections[0].grooves.push(RingGroove {
            at: 1.0,
            width: 1.0,
            depth: 20.0,
            relief: false,
        });
        assert!(part(&d).is_err());
        assert!(part(&ShaftDesign::default()).is_err());
    }

    #[test]
    fn diameters_along() {
        let d = ShaftDesign::starter();
        assert_eq!(d.length(), 180.0);
        assert_eq!(d.diameter_at(10.0), 30.0);
        assert_eq!(d.diameter_at(50.0), 40.0);
        assert_eq!(d.diameter_at(110.0), 50.0);
    }

    fn groove(at: f64, width: f64, depth: f64, relief: bool) -> RingGroove {
        RingGroove {
            at,
            width,
            depth,
            relief,
        }
    }

    fn shaft(sections: Vec<Section>) -> ShaftDesign {
        ShaftDesign {
            sections,
            ..ShaftDesign::default()
        }
    }

    /// Every arc of the meridian starts and ends on its circle (the kernel takes
    /// the radius from the start), and every fillet is tangent to the lines it
    /// joins.
    fn arcs_close(op: &AxialOp) {
        for run in &op.runs {
            let AxialShape::Turned { from, segs } = &run.shape else {
                continue;
            };
            let mut last = *from;
            for (i, s) in segs.iter().enumerate() {
                if let Some((c, _)) = s.arc {
                    let r0 = (last[0] - c[0]).hypot(last[1] - c[1]);
                    let r1 = (s.to[0] - c[0]).hypot(s.to[1] - c[1]);
                    assert!((r0 - r1).abs() < 1e-9, "{}: {r0} vs {r1}", s.role);
                    // Tangent to the segment before: the radius is square to it.
                    let before = if i == 0 { None } else { Some(i - 1) };
                    if let Some(b) = before {
                        let p0 = if b == 0 { *from } else { segs[b - 1].to };
                        let t = [last[0] - p0[0], last[1] - p0[1]];
                        let rad = [last[0] - c[0], last[1] - c[1]];
                        let dot = (t[0] * rad[0] + t[1] * rad[1]) / t[0].hypot(t[1]) / r0;
                        assert!(dot.abs() < 1e-9, "{}: not tangent ({dot})", s.role);
                    }
                }
                last = s.to;
            }
        }
    }

    #[test]
    fn a_fillet_beside_a_cone_is_tangent_to_it() {
        // Owner's report class: a cone narrowing into a step up with a fillet at
        // its foot gave an arc whose start was off its circle; the kernel refused.
        for (d1, d2) in [(30.0, 24.0), (24.0, 30.0)] {
            for f in [1.0, 2.5] {
                let mut a = Section::cone(d1, d2, 30.0);
                a.end = EdgeFeature::Fillet(f);
                let up = shaft(vec![a, Section::cylinder(40.0, 30.0)]);
                arcs_close(&up.axial_op().unwrap_or_else(|e| panic!("{e}")));
                let p = built(&up);
                let plain = built(&shaft(vec![
                    Section::cone(d1, d2, 30.0),
                    Section::cylinder(40.0, 30.0),
                ]));
                // The fillet fills the concave corner.
                assert!(solid_volume(&p) > solid_volume(&plain));
                // A step down into a cone, the fillet at the cone's start.
                let mut b = Section::cone(d2, d1, 30.0);
                b.start = EdgeFeature::Fillet(f);
                let down = shaft(vec![Section::cylinder(50.0, 30.0), b]);
                arcs_close(&down.axial_op().unwrap_or_else(|e| panic!("{e}")));
                built(&down);
            }
        }
    }

    #[test]
    fn grooves_meeting_across_sections_build() {
        // The Euler-Poincaré failure: the first groove's side went out to the
        // cylinder and the next one's came straight back (a face of no thickness).
        let mut a = Section::cylinder(24.0, 30.0);
        a.grooves.push(groove(27.0, 3.0, 1.0, false));
        let mut b = Section::cylinder(24.0, 45.0);
        b.grooves.push(groove(0.0, 1.1, 1.0, false));
        let p = built(&shaft(vec![a, b]));
        let pi = std::f64::consts::PI;
        let expected = pi * 12.0 * 12.0 * 75.0 - pi * (12.0 * 12.0 - 11.0 * 11.0) * 4.1;
        let v = solid_volume(&p);
        assert!((v - expected).abs() < expected * 1e-4, "{v} vs {expected}");
    }

    #[test]
    fn a_relief_at_a_step_meets_the_fillet_at_its_foot() {
        // The relief's floor exactly where the fillet ends: the shoulder between
        // them has no width left (the second Euler-Poincaré failure).
        let mut b = Section::cylinder(24.0, 45.0);
        b.start = EdgeFeature::Fillet(1.5);
        b.grooves.push(groove(0.0, 1.6, 0.5, true));
        let d = shaft(vec![Section::cylinder(20.0, 45.0), b.clone()]);
        built(&d);
        // Deeper than the fillet's top: refused, nothing built.
        b.grooves[0].depth = 1.0;
        let deep = shaft(vec![Section::cylinder(20.0, 45.0), b]);
        let e = deep.validate().err().unwrap_or_default();
        assert!(e.contains("fillet at its foot"), "{e}");
        // The same at a step down, the groove at the larger section's end.
        let mut a = Section::cylinder(24.0, 45.0);
        a.grooves.push(groove(43.4, 1.6, 0.5, true));
        let mut c = Section::cylinder(20.0, 45.0);
        c.start = EdgeFeature::Fillet(1.5);
        built(&shaft(vec![a.clone(), c.clone()]));
        a.grooves[0].depth = 1.0;
        assert!(shaft(vec![a, c]).validate().is_err());
    }

    #[test]
    fn grooves_at_the_ends_and_beside_polygons_build() {
        // The bore into a grooved end found nothing to cut; grooves beside a
        // polygon made the kernel's Boolean fail.
        let mut a = Section::cylinder(16.0, 45.0);
        a.grooves.push(groove(43.9, 1.1, 1.0, false));
        let mut d = shaft(vec![a]);
        d.bore_right = Some(Bore { d: 4.0, depth: 5.0 });
        built(&d);
        let mut s = Section::cylinder(24.0, 30.0);
        s.grooves.push(groove(0.0, 2.0, 1.0, false));
        let mut d = shaft(vec![s]);
        d.bore_left = Some(Bore {
            d: 6.0,
            depth: 10.0,
        });
        built(&d);
        let mut a = Section::cylinder(40.0, 12.0);
        a.grooves.push(groove(10.9, 1.1, 1.0, false));
        let mut c = Section::cylinder(16.0, 12.0);
        c.grooves.push(groove(0.0, 1.1, 0.5, false));
        built(&shaft(vec![a, Section::polygon(6, 24.0, 30.0), c]));
    }

    #[test]
    fn what_cannot_be_built_is_refused_by_the_panel() {
        // A thread of no table size.
        let mut s = Section::cylinder(13.0, 20.0);
        s.thread = true;
        assert!(shaft(vec![s]).validate().is_err());
        let mut s = Section::cylinder(12.0, 20.0);
        s.thread = true;
        assert!(shaft(vec![s]).validate().is_ok());
        // Polygons side by side that do not nest, and equal ones.
        assert!(
            shaft(vec![
                Section::polygon(4, 30.0, 10.0),
                Section::polygon(4, 40.0, 10.0)
            ])
            .validate()
            .is_err()
        );
        assert!(
            shaft(vec![
                Section::polygon(6, 30.0, 10.0),
                Section::polygon(6, 30.0, 10.0)
            ])
            .validate()
            .is_err()
        );
        let nested = shaft(vec![
            Section::polygon(6, 20.0, 10.0),
            Section::polygon(6, 40.0, 10.0),
        ]);
        assert!(nested.validate().is_ok());
        built(&nested);
        // A round section that clears the corners, but not after its chamfer.
        let mut r = Section::cylinder(42.0, 20.0);
        r.start = EdgeFeature::Chamfer(2.5);
        assert!(
            shaft(vec![Section::polygon(6, 40.0, 10.0), r])
                .validate()
                .is_err()
        );
    }
    /// A through hole takes π/4 d² L (beside a wider bore, its stretch
    /// only); one too wide or no wider than a bore is refused.
    #[test]
    fn a_through_hole_goes_through() {
        let mut d = ShaftDesign::starter();
        d.through_hole = Some(10.0);
        let v = solid_volume(&built(&d));
        let plain = solid_volume(&built(&ShaftDesign::starter()));
        let hole = std::f64::consts::PI / 4.0 * 100.0 * 180.0;
        assert!(
            ((plain - v) - hole).abs() < 0.01 * hole,
            "{} vs {hole}",
            plain - v
        );
        assert!((v - volume(&d)).abs() / v < 3e-3, "{v} vs {}", volume(&d));
        assert!((d.inner_at(90.0) - 10.0).abs() < 1e-12);
        d.bore_right = Some(Bore {
            d: 16.0,
            depth: 25.0,
        });
        let v = solid_volume(&built(&d));
        assert!((v - volume(&d)).abs() / v < 3e-3, "{v} vs {}", volume(&d));
        d.bore_right = Some(Bore {
            d: 8.0,
            depth: 25.0,
        });
        assert!(d.validate().is_err());
        d.bore_right = None;
        d.through_hole = Some(30.0);
        assert!(d.validate().is_err());
    }

    /// Wrench flats take two circle segments over their length, at the
    /// middle of a section and at the shaft's end; the calculation sees the
    /// circle between the flats; bad sizes are refused.
    #[test]
    fn wrench_flats_are_cut() {
        for (k, w) in [
            (
                1,
                Wrench {
                    width: 34.0,
                    at: 10.0,
                    length: 30.0,
                },
            ),
            (
                0,
                Wrench {
                    width: 24.0,
                    at: 0.0,
                    length: 15.0,
                },
            ),
            (
                3,
                Wrench {
                    width: 32.0,
                    at: 40.0,
                    length: 20.0,
                },
            ),
        ] {
            let mut d = ShaftDesign::starter();
            d.sections[k].wrench = Some(w);
            d.validate().unwrap_or_else(|e| panic!("{e}"));
            let v = solid_volume(&built(&d));
            let want = volume(&d);
            assert!((v - want).abs() / want < 3e-3, "{k}: {v} vs {want}");
            let z = d.starts()[k] + w.at + w.length / 2.0;
            assert!((d.diameter_at(z) - w.width).abs() < 1e-12);
        }
        assert!((segment_area(1.0, 0.0) - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
        let mut d = ShaftDesign::starter();
        d.sections[1].wrench = Some(Wrench {
            width: 41.0,
            at: 0.0,
            length: 10.0,
        });
        assert!(d.validate().is_err());
        d.sections[1].wrench = Some(Wrench {
            width: 30.0,
            at: 55.0,
            length: 10.0,
        });
        assert!(d.validate().is_err());
        d.sections[1].wrench = Some(Wrench::proposed(40.0, 60.0));
        assert!(d.validate().is_ok());
        d.sections[1].keyway = Some(45.0);
        assert!(d.validate().is_err());
    }

    /// A picked Ø24 hole: the starter's diameters all move by −6 (steps
    /// kept); a thread that would lose its table size keeps the others.
    #[test]
    fn the_shaft_fits_a_picked_diameter() {
        let d = ShaftDesign::starter()
            .fitted_to(24.0)
            .unwrap_or_else(|e| panic!("{e}"));
        let ds: Vec<f64> = d.sections.iter().map(|s| s.diameters().0).collect();
        assert_eq!(ds, vec![24.0, 34.0, 44.0, 34.0]);
        let mut t = ShaftDesign::starter();
        t.sections[3].shape = SectionShape::Cylinder { d: 36.0 };
        t.sections[3].thread = true;
        let f = t.fitted_to(25.0).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(f.sections[0].diameters().0, 25.0);
        assert_eq!(f.sections[3].diameters().0, 36.0);
        assert!(ShaftDesign::starter().fitted_to(-1.0).is_err());
    }

    /// Changing a section's kind keeps its size and drops what only a
    /// cylinder carries.
    #[test]
    fn a_section_changes_kind() {
        let mut s = Section::cylinder(40.0, 60.0);
        s.keyway = Some(40.0);
        s.wrench = Some(Wrench::proposed(40.0, 60.0));
        s.set_kind(SectionKind::Cone);
        assert_eq!(s.shape, SectionShape::Cone { d1: 40.0, d2: 32.0 });
        assert!(s.keyway.is_none() && s.wrench.is_none());
        s.set_kind(SectionKind::Polygon);
        assert_eq!(s.shape, SectionShape::Polygon { sides: 6, d: 40.0 });
        s.set_kind(SectionKind::Cylinder);
        assert_eq!(s.shape, SectionShape::Cylinder { d: 40.0 });
    }
}
