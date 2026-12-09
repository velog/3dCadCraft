//! **Repair Bodies** (`docs/spec/7.7d-repair-bodies.md`, Inventor's repair environment), GUI-free:
//! [`find_errors`] checks bodies (imported ones first of all) for what keeps them from being
//! good solids — free edges with a gap to another surface, openings, edges run twice the same
//! way, edges of more than two faces, faces with no surface to draw, tiny edges, a failed Euler
//! check — and sorts each body into Inventor's health classes ([`Health`]). Every finding names
//! its edges (arena ids of the display body it was found on) and faces (persistent names), so
//! the GUI lights it; [`stitch_op`] turns the selection into the Stitch feature that joins its
//! surfaces within a tolerance (rule 5: the part changes only through that feature).

use std::collections::HashMap;

use super::copy_object::{CopyObjectOp, CopyOutput, CopySelect};
use super::surface_op::{ExtendOp, PatchOp, StitchOp, SurfEdge};
use super::{BodyOp, BodyOpFeature, FaceRef, PartDocument};
use crate::kernel::{BRep, EdgeId, FaceId, Point3, Real, Sense, TessellationOptions, VertexId};

/// Two free edges farther apart than this (mm) are no gap but an opening (as the Stitch panel's
/// Find Remaining Free Edges reads them).
pub const GAP_LIMIT: Real = 1.0;

/// An edge shorter than this (mm) is a tiny edge: its two vertices should be one.
pub const SHORT_EDGE: Real = 1e-4;

/// The kinds of error Find Errors reports, in the order of its folders (Inventor's error
/// reference names where one fits).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ErrorKind {
    /// A free edge with another body's or loop's free edge near it: the surfaces are not
    /// stitched (Inventor: gaps between surfaces).
    Gap,
    /// A loop of free edges with nothing near (Inventor: holes in surfaces).
    Opening,
    /// An edge run twice the same way by the faces of one shell (Inventor: face orientation).
    FaceOrientation,
    /// An edge used by more than two faces (Inventor: modeling uncertainty).
    NonManifold,
    /// A face whose surface gives nothing to draw (Inventor: irregular surfaces).
    IrregularSurface,
    /// An edge shorter than [`SHORT_EDGE`] (Inventor: duplicate vertices).
    DuplicateVertices,
    /// A closed body that fails the Euler-Poincare check (Inventor: modeling uncertainty).
    Topology,
}

impl ErrorKind {
    /// Every kind, in folder order.
    pub const ALL: [ErrorKind; 7] = [
        ErrorKind::Gap,
        ErrorKind::Opening,
        ErrorKind::FaceOrientation,
        ErrorKind::NonManifold,
        ErrorKind::IrregularSurface,
        ErrorKind::DuplicateVertices,
        ErrorKind::Topology,
    ];

    /// The folder's title.
    pub fn folder(self) -> &'static str {
        match self {
            ErrorKind::Gap => "Gaps between surfaces",
            ErrorKind::Opening => "Holes in surfaces",
            ErrorKind::FaceOrientation => "Face orientation",
            ErrorKind::NonManifold => "Modeling uncertainty (non-manifold edges)",
            ErrorKind::IrregularSurface => "Irregular surfaces",
            ErrorKind::DuplicateVertices => "Duplicate vertices",
            ErrorKind::Topology => "Modeling uncertainty (topology)",
        }
    }

    /// The repair command that fixes it (the panel's tab), as a hint after the row.
    pub fn repair(self) -> &'static str {
        match self {
            ErrorKind::Gap => "Stitch",
            ErrorKind::Opening => "Boundary Patch",
            ErrorKind::FaceOrientation => "Reverse Normal",
            ErrorKind::NonManifold | ErrorKind::Topology => "Unstitch",
            ErrorKind::IrregularSurface => "Extract Loop + Boundary Trim",
            ErrorKind::DuplicateVertices => "Heal Errors",
        }
    }
}

/// How bad a finding is for the body it is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// The body cannot become a solid until it is mended, but its geometry is sound.
    Quality,
    /// May fail later modelling operations.
    Check,
    /// Must be repaired.
    Error,
}

/// A body's state after Find Errors (Inventor's repair node icons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Health {
    /// Nothing found.
    Healthy,
    /// No error, but the body is open: it cannot become a solid yet (gaps, openings).
    PassesQuality,
    /// Something that may fail later operations (tiny edges).
    NeedsChecking,
    /// An error that needs repair.
    Errors,
    /// A mesh body: triangles with no topology to check.
    NotChecked,
}

impl Health {
    /// The text shown beside the body.
    pub fn label(self) -> &'static str {
        match self {
            Health::Healthy => "Healthy",
            Health::PassesQuality => "Passes quality (open: cannot become a solid yet)",
            Health::NeedsChecking => "Requires further checking",
            Health::Errors => "Contains errors",
            Health::NotChecked => "Not checked (mesh body)",
        }
    }
}

/// One error found.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// What it is.
    pub kind: ErrorKind,
    /// How bad it is in its body.
    pub severity: Severity,
    /// The body's name.
    pub body: String,
    /// The edges involved (ids of the display body Find Errors ran on).
    pub edges: Vec<EdgeId>,
    /// The faces involved (persistent names).
    pub faces: Vec<String>,
    /// Where it is (for the glyph and Find in Window).
    pub at: Point3,
    /// The gap's width or the edge's length (mm), where one applies.
    pub size: Option<Real>,
    /// One line on it.
    pub text: String,
    /// The other body of a gap (its persistent name), so the GUI can name it as the browser
    /// does.
    pub other: Option<String>,
}

/// Find Errors' result for one body.
#[derive(Clone, Debug, PartialEq)]
pub struct BodyReport {
    /// The body's name.
    pub body: String,
    /// A surface body (open), not a solid.
    pub surface: bool,
    /// Its state.
    pub health: Health,
    /// What was found, in folder order.
    pub findings: Vec<Finding>,
}

impl BodyReport {
    /// The findings of one kind.
    pub fn of(&self, kind: ErrorKind) -> impl Iterator<Item = &Finding> {
        self.findings.iter().filter(move |f| f.kind == kind)
    }
}

/// The bodies Repair Bodies offers: imported ones first, then the others (any base body can be
/// checked, as in Inventor).
pub fn candidates(part: &PartDocument) -> Vec<String> {
    let imports = super::recognize::import_ids(part);
    let is_import = |n: &str| {
        imports.iter().any(|i| {
            n == i
                || n.strip_prefix(i.as_str())
                    .is_some_and(|r| r.starts_with('#'))
        })
    };
    let mut names: Vec<String> = part
        .body
        .solids()
        .filter_map(|(_, s)| s.name.clone())
        .filter(|n| !part.hidden_bodies.contains(n))
        .collect();
    names.dedup();
    names.sort_by_key(|n| !is_import(n));
    names
}

/// A free edge: its body, its connected group of free edges, its face, its samples.
struct Free {
    body: usize,
    group: usize,
    edge: EdgeId,
    face: Option<String>,
    pts: Vec<Point3>,
    middle: Point3,
    lo: Point3,
    hi: Point3,
}

/// Checks the bodies named `names` (all bodies when empty) of `body`.
pub fn find_errors(body: &BRep, names: &[String]) -> Vec<BodyReport> {
    let opts = TessellationOptions::default();
    let chosen: Vec<(usize, String, bool, bool)> = body
        .solids()
        .filter_map(|(_, s)| {
            let n = s.name.clone()?;
            (names.is_empty() || names.contains(&n)).then_some((n, s.open, s.mesh))
        })
        .fold(Vec::new(), |mut v, (n, open, mesh)| {
            if !v
                .iter()
                .any(|(_, m, ..): &(usize, String, bool, bool)| *m == n)
            {
                v.push((v.len(), n, open, mesh));
            }
            v
        });
    let mut reports: Vec<BodyReport> = chosen
        .iter()
        .map(|(_, n, open, _)| BodyReport {
            body: n.clone(),
            surface: *open,
            health: Health::Healthy,
            findings: Vec::new(),
        })
        .collect();
    let mut free: Vec<Free> = Vec::new();
    let mut groups = 0usize;
    for (bi, name, open, mesh) in &chosen {
        if *mesh {
            reports[*bi].health = Health::NotChecked;
            continue;
        }
        let solids: Vec<_> = body
            .solids()
            .filter(|(_, s)| s.name.as_deref() == Some(name.as_str()))
            .collect();
        // Edge uses over the whole body (faces' loops), and per shell for the senses.
        let mut uses: HashMap<EdgeId, Vec<FaceId>> = HashMap::new();
        let mut senses: HashMap<EdgeId, (u32, u32)> = HashMap::new();
        let mut faces: Vec<FaceId> = Vec::new();
        for (_, s) in &solids {
            for sh in &s.shells {
                for &f in &sh.faces {
                    faces.push(f);
                    let Some(face) = body.face(f) else { continue };
                    for lp in std::iter::once(&face.outer).chain(&face.inner) {
                        for ce in &lp.coedges {
                            uses.entry(ce.edge).or_default().push(f);
                            let e = senses.entry(ce.edge).or_default();
                            match ce.sense {
                                Sense::Same => e.0 += 1,
                                Sense::Reversed => e.1 += 1,
                            }
                        }
                    }
                }
            }
        }
        let face_name = |f: &FaceId| body.face(*f).and_then(|x| x.name.clone());
        let report = &mut reports[*bi];
        let mut edges: Vec<EdgeId> = uses.keys().copied().collect();
        edges.sort();
        // Free edges grouped by shared vertices (a loop round an opening is one group).
        let mut free_here: Vec<EdgeId> = Vec::new();
        for &e in &edges {
            let fs = &uses[&e];
            let pts = body.sample_edge(e, &opts).unwrap_or_default();
            let middle = super::select::polyline_middle(&pts).unwrap_or(Point3::origin());
            let names: Vec<String> = fs.iter().filter_map(face_name).collect();
            let length: Real = pts.windows(2).map(|w| (w[1] - w[0]).norm()).sum();
            let closed = body.edge(e).is_some_and(|x| x.start == x.end);
            if !closed && pts.len() >= 2 && length < SHORT_EDGE {
                report.findings.push(Finding {
                    kind: ErrorKind::DuplicateVertices,
                    severity: Severity::Check,
                    body: name.clone(),
                    edges: vec![e],
                    faces: names.clone(),
                    at: middle,
                    size: Some(length),
                    text: format!("Edge {length:.2e} mm long: its two vertices should be one"),
                    other: None,
                });
            }
            if fs.len() > 2 {
                report.findings.push(Finding {
                    kind: ErrorKind::NonManifold,
                    severity: Severity::Error,
                    body: name.clone(),
                    edges: vec![e],
                    faces: names.clone(),
                    at: middle,
                    size: None,
                    text: format!("Edge shared by {} faces", fs.len()),
                    other: None,
                });
            } else if fs.len() == 2 && senses.get(&e).is_some_and(|&(a, b)| a != 1 || b != 1) {
                report.findings.push(Finding {
                    kind: ErrorKind::FaceOrientation,
                    severity: Severity::Error,
                    body: name.clone(),
                    edges: vec![e],
                    faces: names.clone(),
                    at: middle,
                    size: None,
                    text: format!(
                        "{} and {} run the edge the same way: one of them faces inwards",
                        names.first().map_or("a face", String::as_str),
                        names.get(1).map_or("its neighbour", String::as_str)
                    ),
                    other: None,
                });
            } else if fs.len() == 1 && !closed_seam(body, e, fs[0]) {
                free_here.push(e);
            }
        }
        // Groups of free edges joined by vertices.
        let mut parent: HashMap<VertexId, VertexId> = HashMap::new();
        fn root(p: &mut HashMap<VertexId, VertexId>, v: VertexId) -> VertexId {
            let mut r = v;
            while let Some(&q) = p.get(&r) {
                if q == r {
                    break;
                }
                r = q;
            }
            p.insert(v, r);
            r
        }
        for &e in &free_here {
            if let Some(x) = body.edge(e) {
                let (a, b) = (root(&mut parent, x.start), root(&mut parent, x.end));
                parent.insert(a, b);
                parent.entry(b).or_insert(b);
            }
        }
        let mut group_of: HashMap<VertexId, usize> = HashMap::new();
        for &e in &free_here {
            let Some(x) = body.edge(e) else { continue };
            let r = root(&mut parent, x.start);
            let g = *group_of.entry(r).or_insert_with(|| {
                groups += 1;
                groups - 1
            });
            let pts = body.sample_edge(e, &opts).unwrap_or_default();
            let middle = super::select::polyline_middle(&pts).unwrap_or(Point3::origin());
            let (lo, hi) = bounds(&pts);
            free.push(Free {
                body: *bi,
                group: g,
                edge: e,
                face: uses[&e].first().and_then(face_name),
                pts,
                middle,
                lo,
                hi,
            });
        }
        for &f in &faces {
            if body.face_is_undrawable(f, &opts) {
                let at = body
                    .face(f)
                    .and_then(|x| x.outer.coedges.first())
                    .and_then(|ce| body.sample_edge(ce.edge, &opts).ok())
                    .and_then(|p| p.first().copied())
                    .unwrap_or(Point3::origin());
                let n = face_name(&f);
                report.findings.push(Finding {
                    kind: ErrorKind::IrregularSurface,
                    severity: Severity::Error,
                    body: name.clone(),
                    edges: Vec::new(),
                    faces: n.iter().cloned().collect(),
                    at,
                    size: None,
                    text: format!(
                        "{}: its surface gives nothing to draw within its boundary",
                        n.as_deref().unwrap_or("A face")
                    ),
                    other: None,
                });
            }
        }
        if !*open && !solids.iter().any(|(_, s)| s.mesh) {
            let explained = report
                .findings
                .iter()
                .any(|f| f.severity == Severity::Error)
                || !free_here.is_empty();
            for (id, _) in &solids {
                if let Err(e) = body.validate_solid(*id)
                    && !explained
                {
                    report.findings.push(Finding {
                        kind: ErrorKind::Topology,
                        severity: Severity::Error,
                        body: name.clone(),
                        edges: Vec::new(),
                        faces: Vec::new(),
                        at: Point3::origin(),
                        size: None,
                        text: e.to_string(),
                        other: None,
                    });
                }
            }
        }
    }
    // Gaps: a free edge's middle near a free edge of another group (another loop, another
    // body) within GAP_LIMIT; the rest of each group is an opening.
    let mut near: Vec<Option<(Real, usize)>> = vec![None; free.len()];
    for (i, a) in free.iter().enumerate() {
        for (j, b) in free.iter().enumerate() {
            if a.group == b.group && a.body == b.body {
                continue;
            }
            let m = &a.middle;
            if (0..3).any(|k| m[k] < b.lo[k] - GAP_LIMIT || m[k] > b.hi[k] + GAP_LIMIT) {
                continue;
            }
            let d = distance_to_polyline(m, &b.pts);
            if d <= GAP_LIMIT && near[i].is_none_or(|(best, _)| d < best) {
                near[i] = Some((d, j));
            }
        }
    }
    let mut opened: HashMap<(usize, usize), Vec<usize>> = HashMap::new();
    for (i, a) in free.iter().enumerate() {
        let closed_body = !reports[a.body].surface;
        match near[i] {
            Some((d, j)) => {
                let b = &free[j];
                let other = reports[b.body].body.clone();
                let text = if d <= 1e-6 {
                    format!("Not stitched to {other}")
                } else {
                    format!("Gap of {d:.4} mm to {other}")
                };
                let mut faces: Vec<String> = a.face.iter().cloned().collect();
                faces.extend(b.face.iter().cloned());
                let body = reports[a.body].body.clone();
                reports[a.body].findings.push(Finding {
                    kind: ErrorKind::Gap,
                    severity: if closed_body {
                        Severity::Error
                    } else {
                        Severity::Quality
                    },
                    body,
                    edges: vec![a.edge],
                    faces,
                    at: a.middle,
                    size: Some(d),
                    text,
                    other: Some(other.clone()),
                });
            }
            None => opened.entry((a.body, a.group)).or_default().push(i),
        }
    }
    let mut opened: Vec<((usize, usize), Vec<usize>)> = opened.into_iter().collect();
    opened.sort_by_key(|(k, _)| *k);
    for ((bi, _), members) in opened {
        let closed_body = !reports[bi].surface;
        let pts: Vec<Point3> = members
            .iter()
            .flat_map(|&i| free[i].pts.iter().copied())
            .collect();
        let (lo, hi) = bounds(&pts);
        let span = (hi - lo).norm();
        let mut faces: Vec<String> = Vec::new();
        for &i in &members {
            if let Some(f) = &free[i].face
                && !faces.contains(f)
            {
                faces.push(f.clone());
            }
        }
        let n = members.len();
        let body = reports[bi].body.clone();
        reports[bi].findings.push(Finding {
            kind: ErrorKind::Opening,
            severity: if closed_body {
                Severity::Error
            } else {
                Severity::Quality
            },
            body,
            edges: members.iter().map(|&i| free[i].edge).collect(),
            faces,
            at: free[members[0]].middle,
            size: Some(span),
            text: format!("Opening: {n} free edge(s), {span:.2} mm across"),
            other: None,
        });
    }
    for r in &mut reports {
        r.findings.sort_by_key(|f| f.kind);
        if r.health == Health::NotChecked {
            continue;
        }
        let worst = r.findings.iter().map(|f| f.severity).max();
        r.health = match worst {
            Some(Severity::Error) => Health::Errors,
            Some(Severity::Check) => Health::NeedsChecking,
            Some(Severity::Quality) => Health::PassesQuality,
            None if r.surface => Health::PassesQuality,
            None => Health::Healthy,
        };
    }
    reports
}

/// Whether a face's only use of edge `e` is a seam it runs both ways (a closed face meeting
/// itself): no free edge.
fn closed_seam(body: &BRep, e: EdgeId, f: FaceId) -> bool {
    body.face(f).is_some_and(|face| {
        std::iter::once(&face.outer)
            .chain(&face.inner)
            .flat_map(|lp| &lp.coedges)
            .filter(|ce| ce.edge == e)
            .count()
            >= 2
    })
}

fn bounds(pts: &[Point3]) -> (Point3, Point3) {
    let mut lo = Point3::new(Real::MAX, Real::MAX, Real::MAX);
    let mut hi = Point3::new(Real::MIN, Real::MIN, Real::MIN);
    for p in pts {
        lo = lo.inf(p);
        hi = hi.sup(p);
    }
    (lo, hi)
}

fn distance_to_polyline(q: &Point3, pts: &[Point3]) -> Real {
    if let [one] = pts {
        return (one - q).norm();
    }
    pts.windows(2)
        .map(|w| {
            let ab = w[1] - w[0];
            let t = ((q - w[0]).dot(&ab) / ab.norm_squared().max(1e-24)).clamp(0.0, 1.0);
            (w[0] + ab * t - q).norm()
        })
        .fold(Real::MAX, Real::min)
}

/// Analyze Selected Bodies of Heal Errors: how many gaps the tolerance `tol` (mm) closes, and
/// how many stay wider.
pub fn gaps_within(reports: &[BodyReport], tol: Real) -> (usize, usize) {
    let gaps = reports
        .iter()
        .flat_map(|r| r.of(ErrorKind::Gap))
        .filter_map(|f| f.size);
    gaps.fold(
        (0, 0),
        |(a, b), d| if d <= tol { (a + 1, b) } else { (a, b + 1) },
    )
}

/// The widest gap of the reports (mm): Stitch's tolerance must be above it to close them all.
pub fn widest_gap(reports: &[BodyReport]) -> Option<Real> {
    reports
        .iter()
        .flat_map(|r| r.of(ErrorKind::Gap))
        .filter_map(|f| f.size)
        .fold(None, |m: Option<Real>, d| Some(m.map_or(d, |m| m.max(d))))
}

/// Stitch of the repair: the surface bodies among `names` sewn within `tol` (mm); a closed
/// result becomes a solid unless `keep_surface` (Maintain as Surface).
pub fn stitch_op(
    body: &BRep,
    names: &[String],
    tol: Real,
    keep_surface: bool,
) -> Result<StitchOp, String> {
    let surfaces: Vec<String> = names
        .iter()
        .filter(|n| super::select::body_is_surface(body, n))
        .cloned()
        .collect();
    if surfaces.len() < 2 {
        return Err(if names.is_empty() {
            "select the bodies to repair first".into()
        } else {
            format!(
                "Stitch joins two or more surface bodies; the selection has {}",
                surfaces.len()
            )
        });
    }
    let op = StitchOp {
        surfaces,
        tolerance: tol,
        keep_surface,
    };
    op.validate()?;
    Ok(op)
}

/// The texts of a gap name the other body by `label` (the browser's name for it), not by its
/// persistent name.
pub fn relabel(reports: &mut [BodyReport], label: impl Fn(&str) -> String) {
    for f in reports.iter_mut().flat_map(|r| r.findings.iter_mut()) {
        let Some(o) = f.other.as_deref() else {
            continue;
        };
        let shown = label(o);
        if let Some(head) = f.text.strip_suffix(o) {
            f.text = format!("{head}{shown}");
        }
    }
}

/// Unstitch: the faces `faces` taken out of their quilt or solid into surface bodies of their
/// own (faces picked side by side stay together in one); the body keeps the rest, open where
/// they were. It is Copy Object of the faces with Delete Original, so the part changes only
/// through that feature.
pub fn unstitch_op(faces: Vec<FaceRef>) -> Result<CopyObjectOp, String> {
    if faces.is_empty() {
        return Err("select the faces to take out of their body".into());
    }
    let op = CopyObjectOp {
        select: CopySelect::Face,
        faces,
        bodies: Vec::new(),
        output: CopyOutput::Surface,
        delete_original: true,
    };
    op.validate()?;
    Ok(op)
}

/// Transfer Surface: the faces `faces` moved out of their bodies into one new composite (a
/// Copy Object with Delete Original), then, with a `target` surface body, stitched to it
/// within `tol` (Maintain as Surface: `keep_surface`). Both features are added to `part`, which
/// is left as it was when either fails (the caller works on a copy: one Undo step).
pub fn transfer(
    part: &mut PartDocument,
    faces: Vec<FaceRef>,
    target: Option<&str>,
    keep_surface: bool,
    tol: Real,
) -> Result<(), String> {
    if faces.is_empty() {
        return Err("select the faces to transfer".into());
    }
    if let Some(t) = target
        && !super::select::body_is_surface(&part.body, t)
    {
        return Err(format!(
            "{} is a solid: faces are transferred to a surface body or a new composite",
            part.body_display_name(t)
        ));
    }
    let before = part.clone();
    let copy = CopyObjectOp {
        select: CopySelect::Face,
        faces,
        bodies: Vec::new(),
        output: CopyOutput::Composite,
        delete_original: true,
    };
    let result = (|| -> Result<(), String> {
        let id = part
            .add_body_op(BodyOpFeature::new(BodyOp::CopyObject(copy)))
            .map_err(|e| e.to_string())?;
        if let Some(t) = target {
            let op = StitchOp {
                surfaces: vec![t.to_owned(), id],
                tolerance: tol,
                keep_surface,
            };
            op.validate()?;
            part.add_body_op(BodyOpFeature::new(BodyOp::Stitch(op)))
                .map_err(|e| e.to_string())?;
        }
        Ok(())
    })();
    if result.is_err() {
        *part = before;
    }
    result
}

/// Boundary Patch of the repair: a patch in the loop of free edges `edges`; `stitch` (Stitch to
/// the body) sews it to the surface the loop bounds, which becomes a solid when that closes it.
pub fn patch_op(edges: Vec<SurfEdge>, stitch: bool) -> Result<PatchOp, String> {
    if edges.is_empty() {
        return Err("select the free edges round an opening".into());
    }
    let op = PatchOp {
        edges,
        sketch: None,
        profile: None,
        solid: stitch,
        tangent: None,
        smooth: false,
        guides: Vec::new(),
    };
    op.validate()?;
    Ok(op)
}

/// Extend Faces: the edges `edges` of a surface moved out by `distance` (mm) along it.
pub fn extend_op(edges: Vec<SurfEdge>, distance: Real) -> Result<ExtendOp, String> {
    if edges.is_empty() {
        return Err("click the surface edges to extend".into());
    }
    let op = ExtendOp {
        edges,
        distance,
        to: None,
    };
    op.validate()?;
    Ok(op)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box is a healthy solid; the same box with its top face taken out is a surface body
    /// with one opening of four free edges (it passes quality: open, no error).
    #[test]
    fn a_box_is_healthy_and_a_box_without_its_top_is_open() {
        let mut b = BRep::new();
        let s = b
            .make_box_named(Point3::origin(), Point3::new(10.0, 20.0, 5.0), "Box1")
            .expect("box");
        b.name_solid(s, "Box1");
        let r = find_errors(&b, &[]);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].health, Health::Healthy, "{:?}", r[0].findings);

        let mut open = b.clone();
        open.open_up(s, &["Box1:Top".to_owned()]);
        let r = find_errors(&open, &["Box1".to_owned()]);
        assert_eq!(r[0].health, Health::PassesQuality);
        let holes: Vec<&Finding> = r[0].of(ErrorKind::Opening).collect();
        assert_eq!(holes.len(), 1, "{:?}", r[0].findings);
        assert_eq!(holes[0].edges.len(), 4);
        assert!((holes[0].size.unwrap_or(0.0) - 10.0f64.hypot(20.0)).abs() < 1e-6);
        assert_eq!(r[0].of(ErrorKind::Gap).count(), 0);
        assert_eq!(r[0].of(ErrorKind::FaceOrientation).count(), 0);
    }

    /// Stitch needs two surface bodies.
    #[test]
    fn stitch_refuses_fewer_than_two_surfaces() {
        let mut b = BRep::new();
        let s = b
            .make_box_named(Point3::origin(), Point3::new(1.0, 1.0, 1.0), "Box1")
            .expect("box");
        b.name_solid(s, "Box1");
        assert!(stitch_op(&b, &[], 0.01, false).is_err());
        assert!(stitch_op(&b, &["Box1".into()], 0.01, false).is_err());
    }

    #[test]
    fn gaps_are_counted_against_the_tolerance() {
        let f = |d: Real| Finding {
            kind: ErrorKind::Gap,
            severity: Severity::Quality,
            body: "A".into(),
            edges: Vec::new(),
            faces: Vec::new(),
            at: Point3::origin(),
            size: Some(d),
            text: String::new(),
            other: None,
        };
        let r = vec![BodyReport {
            body: "A".into(),
            surface: true,
            health: Health::PassesQuality,
            findings: vec![f(0.0), f(0.003), f(0.2)],
        }];
        assert_eq!(gaps_within(&r, 0.004), (2, 1));
        assert_eq!(widest_gap(&r), Some(0.2));
    }
}
