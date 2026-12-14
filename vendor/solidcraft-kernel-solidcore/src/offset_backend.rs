//! Shell, offset faces, draft and thicken through SMLib: the body goes to SMLib as its schema 4
//! record, tagged as operand 0, SMLib runs the operation, and the result comes back with SMLib's own
//! history, renumbered into the body's and the result's face and edge order (as
//! `crate::smlib_boolean` does for booleans). Where the evaluation's validation mode checks
//! each step, a result SMLib's own check refuses is an error, never a body
//! (`crate::validation`).
//!
//! SMLib's tags travel through the copies its offset makes, so a shell's inner wall and a
//! thickened sheet's moved copy carry the tag of the face they were made from, and SMLib reads
//! both that face and its copy as pieces of it (Split). Which is which is a matter of where they
//! lie: the copy is the operation's distance from the face, the face itself on it. So a result
//! face farther from its tagged face than half that distance is recorded as its offset
//! ([`FaceOrigin::Offset`]), and its edges as where its faces meet. A face SMLib makes new along
//! a sheet's open edge (a thickened sheet's wall) is recorded as made in place of that edge.

use solidcraft_geom::prelude::*;
use std::collections::{BTreeMap, BTreeSet};

use solidcore_record::Vec3;
use solidcraft_smlib::history::Order;
use solidcraft_smlib::{Brep, CheckLevel, Error as SmError};

use crate::body::Body;
use crate::history::{Change, EdgeOrigin, FaceOrigin, History};
use crate::native::{body_from_smlib_ordered, smlib_body_ordered};
use crate::{KernelError, Result, record};

fn failed(op: &str, what: &str, e: impl crate::Cause) -> KernelError {
    crate::smlib_error(format!("SMLib {op}: {what}"), e)
}

/// The error for SMLib's refusal of `op`, in the words of the operation; `wall` is its wall's
/// thickness, where it has one.
pub(crate) fn refused(op: &str, wall: Option<f64>, e: SmError) -> KernelError {
    crate::failure::translated(e, |e| match e {
        // Offset Face has no wall: what it moves in is the picked face. Both are the room test's
        // answer without its sizes (solidcore-ops' `bare_room`): no cavity shown, which is not a
        // proof that there is none, so they say "may", as `no_room_words` does.
        SmError::NoRoom if op == "offset faces" => KernelError::Invalid(format!(
            "{op}: the face may move in too far: no room could be shown inside the body behind it; try a smaller distance"
        )),
        SmError::NoRoom => {
            KernelError::Invalid(format!("{op}: the wall may be too thick: no room for a cavity could be shown inside the body; try a thinner wall"))
        }
        // How much room the wall needs and how much the kernel found (#27213).
        SmError::WallLeavesNoRoom { wall, needs, deepest, unproved } => KernelError::Invalid(no_room_words(op, wall, needs, deepest, unproved)),
        // The walls just meet: thinner they stay apart, thicker they cross and merge.
        SmError::WallsTouch => {
            let wall = wall.map(|t| format!(" {t} mm")).unwrap_or_default();
            KernelError::Invalid(format!(
                "{op}: the{wall} walls would meet along a line (between a hole and the side, for example), which leaves no solid there; \
                 use a thinner or thicker wall, or move the feature"
            ))
        }
        // A pad's or hole's corner on the edge of its face (#18568).
        SmError::OutlineTouches { at: [x, y, z], .. } => KernelError::Invalid(format!(
            "{op}: a corner of a pad or hole touches the edge of its face at ({x:.4}, {y:.4}, {z:.4}), so the walls offset from them would meet at a point, \
             which the {op} does not build; move the feature clear of the edge"
        )),
        // solidcore's one construction: a face curves tighter than the wall is thick.
        SmError::WallFolds { largest, at } => KernelError::WallFolds { op: op.to_string(), largest, at },
        // A face the drafted face runs into without meeting it, a hole's wall near the side
        // (#19686): the draft trims only the faces around the drafted one.
        SmError::DraftCutsThrough { at: [x, y, z], depth } => KernelError::Invalid(format!(
            "{op}: the drafted face would cut through the face at ({}, {}, {}), which reaches at least {} mm past it \
             without meeting it (a hole's or pocket's wall near the side); a draft only extends or trims the faces around \
             the drafted face: use a smaller draft angle, or move that face farther from the drafted one",
            crate::blend::trimmed_mm(x),
            crate::blend::trimmed_mm(y),
            crate::blend::trimmed_mm(z),
            crate::blend::trimmed_mm(depth)
        )),
        SmError::NoMatch { point } => KernelError::Invalid(format!("{op}: no face at selection point {}", point + 1)),
        SmError::Ambiguous { point } => KernelError::Invalid(format!("{op}: selection point {} is as near to two faces", point + 1)),
        SmError::Unsupported => KernelError::Failed(format!("not supported yet: SMLib {op} for this geometry")),
        // A face the operation cannot handle, named for what it is (a draft's face that is neither
        // a plane nor a cone or cylinder, #18541).
        SmError::Refused(solidcore_ops::Error::Unsupported(why)) => KernelError::Failed(format!("not supported yet: {op}: {why}")),
        // Name limits already certified by the kernel; otherwise offer only qualitative
        // advice. Keep other operations' translations and the source failure code.
        SmError::Refused(solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::Collapses { radius, .. }, .. })
        | SmError::RefusedWithDiagnostic {
            refusal: solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::Collapses { radius, .. }, .. },
            ..
        } if op == "offset faces" => {
            KernelError::Invalid(format!("{op}: the moved surface would collapse; the distance must be less than {radius} mm in magnitude"))
        }
        SmError::Refused(solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::PastSide { largest }, .. })
        | SmError::RefusedWithDiagnostic {
            refusal: solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::PastSide { largest }, .. },
            ..
        } if op == "offset faces" => KernelError::Invalid(format!(
            "{op}: the face would move past the curved face beside it; keep the distance below {largest} mm in magnitude"
        )),
        SmError::Refused(solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::FaceCloses { largest }, .. })
        | SmError::RefusedWithDiagnostic {
            refusal: solidcore_ops::Error::OffsetRefused { why: solidcore_ops::OffsetRefusal::FaceCloses { largest }, .. },
            ..
        } if op == "offset faces" => {
            KernelError::Invalid(format!("{op}: the face would close between its neighbours; keep the distance below {largest} mm in magnitude"))
        }
        SmError::Refused(solidcore_ops::Error::OffsetRefused {
            why:
                why @ (solidcore_ops::OffsetRefusal::FacesApart
                | solidcore_ops::OffsetRefusal::LoopsCross { .. }
                | solidcore_ops::OffsetRefusal::EdgeVanishes),
            ..
        })
        | SmError::RefusedWithDiagnostic {
            refusal:
                solidcore_ops::Error::OffsetRefused {
                    why:
                        why @ (solidcore_ops::OffsetRefusal::FacesApart
                        | solidcore_ops::OffsetRefusal::LoopsCross { .. }
                        | solidcore_ops::OffsetRefusal::EdgeVanishes),
                    ..
                },
            ..
        } if op == "offset faces" => KernelError::Invalid(format!("{op}: {why}; a smaller distance may work")),
        // A drafted cone or cylinder whose angle closes it within the face, or whose neutral plane
        // lies at or past its apex (#22807): a geometric refusal, not an unsupported feature.
        SmError::Refused(solidcore_ops::Error::OffsetRefused {
            why: why @ (solidcore_ops::OffsetRefusal::DraftConeCloses | solidcore_ops::OffsetRefusal::DraftNeutralPlanePastApex),
            ..
        }) => KernelError::Invalid(format!("{op}: {why}")),
        SmError::Refused(solidcore_ops::Error::OffsetRefused { why: why @ solidcore_ops::OffsetRefusal::SectionOrderLost { .. }, .. }) => {
            KernelError::Invalid(format!("{op}: {why}"))
        }
        // A tangent blend that cannot follow the moved faces, in solidcore's words (#18575).
        SmError::BlendsNotFollowed { exact: false, why } => KernelError::Failed(format!("not supported yet: SMLib {op}: {why}")),
        SmError::BlendsNotFollowed { exact: true, why } => {
            KernelError::Failed(format!("SMLib {op}: SMLib cannot build this exactly in the input's geometry: {why}"))
        }
        SmError::NoEffect => KernelError::Failed(format!("SMLib made no change: the {op} reported success but moved no face onto its new surface")),
        e => failed(op, "operation", e),
    })
}

/// The refusal of `op`'s wall of `wall` mm that leaves no cavity: how far in from the faces it
/// is offset from a point of the body had to be shown to be (`needs`: the wall and half the
/// kernel's resolution) and what the kernel's search found (`deepest`, not a proof; `unproved`:
/// a point that deep found whose distance the kernel could not prove), in mm. The kernel decides
/// which; this only words it. The heading is the same for all three: the search not showing a
/// cavity is no proof that there is none (solidcore's own words: the room test could not certify
/// a cavity), so the wall only may be too thick, and a thinner wall is what to try.
fn no_room_words(op: &str, wall: f64, needs: f64, deepest: Option<f64>, unproved: bool) -> String {
    let mm = crate::blend::trimmed_mm;
    let found = match deepest {
        Some(d) if unproved => format!("; a point {} mm in was found, but its distance from the faces could not be proved", mm(d)),
        Some(d) => format!("; the deepest point the search found is {} mm in", mm(d)),
        None => "; the search reached no point inside the body".to_string(),
    };
    format!(
        "{op}: the wall may be too thick: no room for a cavity could be shown inside the body: a wall of {} mm needs a point \
         more than {} mm in from the faces the wall follows (the wall and half the kernel's resolution){found}; try a thinner wall",
        mm(wall),
        mm(needs)
    )
}

/// How far a selection point may be from the face it picks: the kernel's own picking reach.
fn pick_tolerance(b: &Body) -> f64 {
    b.size() * 1e-3 + 1e-6
}

/// The pick reach widened by the display chord deviation: a near-rim click picks the
/// nearest exact trimmed face, including on a curved wall.
pub(crate) fn exact_pick_reach(b: &Body) -> f64 {
    2.0 * pick_tolerance(b)
}

fn points(p: &[Vec3]) -> Vec<[f64; 3]> {
    p.iter().map(|v| [v.x, v.y, v.z]).collect()
}

/// Runs `op` on `b` in SMLib, tagged as operand 0, and brings the result back with SMLib's
/// history over `[b]` (none where an order cannot be matched). `wall`: the operation's wall
/// thickness, for its refusals. SMLib's check of the result runs here when the evaluation's
/// validation mode checks each step, and is left to the feature's end when it checks each
/// feature (`crate::validation`), as for booleans, blends and sweeps (#17601).
pub(crate) fn run(
    name: &str,
    b: &Body,
    wall: Option<f64>,
    op: impl FnOnce(&Brep) -> std::result::Result<Brep, SmError>,
) -> Result<(Body, Option<History>)> {
    run_ordered(name, b, wall, |tagged, _| op(tagged))
}

/// Like [`run`], also passing the operand's SMLib-to-record [`Order`]
/// so the operation can name edges directly by SMLib index.
pub(crate) fn run_ordered(
    name: &str,
    b: &Body,
    wall: Option<f64>,
    op: impl FnOnce(&Brep, Option<&Order>) -> std::result::Result<Brep, SmError>,
) -> Result<(Body, Option<History>)> {
    b.require_brep(name)?;
    let (sb, ob) = smlib_body_ordered(b)?;
    let tagged = sb.tagged(0).map_err(|e| failed(name, "tag", e))?;
    let r = op(&tagged, ob.as_ref()).map_err(|e| refused(name, wall, e))?;
    finish_run(name, b, &sb, ob, r)
}

/// Bring a tagged operation's result back, with its checked geometry and native origins.
fn finish_run(name: &str, b: &Body, sb: &Brep, ob: Option<Order>, r: Brep) -> Result<(Body, Option<History>)> {
    use crate::validation::Step;
    let step = crate::validation::step();
    let (mut body, or) = body_from_smlib_ordered(&r)?;
    let history_for = |or: Option<Order>| -> Result<Option<History>> {
        Ok(match (&ob, or) {
            (Some(ob), Some(or)) => r.history().map_err(|e| failed(name, "history", e))?.history(std::slice::from_ref(ob), &or).map(Some).unwrap_or_else(|e| {
                log::debug!(target: "smlib", "{name} history: {e}");
                None
            }),
            _ => None,
        })
    };
    let mut history = history_for(or)?;
    if step == Step::Check
        && let crate::validation::DecodedCheck::Refused(detail) = crate::validation::check_decoded(&format!("SMLib {name}"), body.kernel_record())?
    {
        let input = sb.check(CheckLevel::All);
        // With its history, so what the step carried over untouched may keep the warnings its
        // input came with (solidcore#3653).
        let with_history = history.is_some().then(|| body.clone().with_checked_history(history.clone(), &crate::record::counts(&[b])));
        if !crate::validation::accepts_inherited(with_history.as_ref(), &detail, std::slice::from_ref(&input), &[b]) {
            let input = input.is_ok_and(|c| !c.is_valid());
            // 3DCadCraft: a fitted offset whose closed net rows overshoot their seam by a few nm
            // is taken with the seams closed when that record passes the check.
            if let Some((record, order)) = straightened_export(&r)? {
                body = Body::from_smlib_record(record)?;
                history = history_for(Some(order))?;
            } else {
                let what = if input { "SMLib's check refuses the result (the body already fails it)" } else { "SMLib's check refuses the result" };
                return Err(failed(name, what, detail));
            }
        }
    }
    let body = if step == Step::Defer { body.left_unchecked(&format!("SMLib {name}"), &[b]) } else { body };
    Ok((body, history))
}

/// Resolve the original picks against the trimmed faces and carry their indices into SMLib.
/// A round wall stored in pieces opens whole, including when the pick falls on its seam.
fn shell_open_faces(b: &Body, sb: &Brep, order: Option<&Order>, open: &[Vec3]) -> Result<Vec<usize>> {
    if open.is_empty() {
        return Ok(Vec::new());
    }
    // An import that re-shared topology can have different numbering. Pick on its own
    // canonical record in that case, preserving intentional Split Face boundaries.
    let canonical;
    let (body, order) = match order {
        Some(order) => (b, order),
        None => {
            let probe = sb.try_clone().map_err(|e| failed("shell", "copy for face order", e))?;
            let (record, order) = probe.to_native_ordered().map_err(|e| failed("shell", "face order", e))?;
            canonical = (Body::from_smlib_record(record)?.with_split_lines(b.splits.clone()), order);
            (&canonical.0, &canonical.1)
        }
    };
    let reach = exact_pick_reach(b);
    let mut picked = Vec::new();
    for &p in open {
        let face = body.face_within(p, reach)?.ok_or_else(|| KernelError::Invalid(format!("no face at {p}")))?;
        if !picked.contains(&face) {
            picked.push(face);
        }
    }
    let mut opened = crate::offset::with_same_surface(body, &picked);
    if !order.faces.is_empty() {
        for face in &mut opened {
            *face = order.faces.iter().position(|f| f == face).ok_or_else(|| KernelError::Failed("shell: missing selected face".into()))?;
        }
    }
    Ok(opened)
}

/// The widest gap at the seam of a closed row or column of a control net taken for a fitter's slip
/// (mm, [`straighten_nets`]): a thousandth of the finest fitting tolerance a thicken or offset
/// asks for (0.01 mm).
const NET_SLIP: f64 = 1e-5;

/// `r`'s export with its nets' seams closed ([`straighten_nets`]), with the order of SMLib's faces
/// and edges, where that changed something and SMLib's check accepts the result imported again
/// with its splines as they are (3DCadCraft addition). SMLib's fitted offset of a swept tube came
/// back with rows round the tube whose last control point overshoots the first by up to 2.6e-6 mm:
/// the step closing the row points back against the row's first step (0.037 mm), which its check
/// (test #5, a net that doubles back) refuses.
fn straightened_export(r: &Brep) -> Result<Option<(solidcore_record::brep::Brep, solidcraft_smlib::history::Order)>> {
    // A result that cannot be exported cannot be a body either: that is the error.
    let (mut record, order) = r.to_native_ordered().map_err(|e| KernelError::Failed(e.to_string()))?;
    if !straighten_nets(&mut record) {
        return Ok(None);
    }
    let Ok(again) = Brep::from_record_keeping_splines(&record, true) else { return Ok(None) };
    Ok(again.check(CheckLevel::All).is_ok_and(|c| c.is_valid()).then_some((record, order)))
}

/// Each B-spline net of `r` with the seams of its closed rows and columns closed: where a line's
/// two end points are less than [`NET_SLIP`] apart and the step from its last point to its first
/// turns back (more than 170 degrees, the angle SMLib's check refuses) against the line's first or
/// last step, at least a hundred times longer, both end points go to their middle. Each moves
/// less than half the gap, so the surface by less than that. Whether anything moved.
fn straighten_nets(r: &mut solidcore_record::brep::Brep) -> bool {
    use solidcore_record::brep::Surface;
    let mut moved = false;
    for f in &mut r.faces {
        match &mut f.surface {
            Surface::Spline { points, .. } => {
                let mut net: Vec<Vec<Vec3>> = points.iter().map(|row| row.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect()).collect();
                if straighten(&mut net) {
                    moved = true;
                    for (row, out) in net.iter().zip(points.iter_mut()) {
                        for (p, o) in row.iter().zip(out.iter_mut()) {
                            *o = [p.x, p.y, p.z];
                        }
                    }
                }
            }
            Surface::RationalSpline { homogeneous, .. } => {
                if homogeneous.iter().flatten().any(|h| !(h[3].is_finite() && h[3] != 0.0)) {
                    continue;
                }
                let mut net: Vec<Vec<Vec3>> = homogeneous.iter().map(|row| row.iter().map(|h| Vec3::new(h[0] / h[3], h[1] / h[3], h[2] / h[3])).collect()).collect();
                if straighten(&mut net) {
                    moved = true;
                    for (row, out) in net.iter().zip(homogeneous.iter_mut()) {
                        for (p, o) in row.iter().zip(out.iter_mut()) {
                            let w = o[3];
                            *o = [p.x * w, p.y * w, p.z * w, w];
                        }
                    }
                }
            }
            _ => {}
        }
    }
    moved
}

/// [`straighten_nets`] on one net of Euclidean points, rows then columns.
fn straighten(net: &mut [Vec<Vec3>]) -> bool {
    let cols = net.first().map_or(0, Vec::len);
    if net.iter().any(|row| row.len() != cols) {
        return false;
    }
    let mut moved = false;
    for row in net.iter_mut() {
        moved |= straighten_line(row);
    }
    for j in 0..cols {
        let mut line: Vec<Vec3> = net.iter().filter_map(|row| row.get(j).copied()).collect();
        if straighten_line(&mut line) {
            moved = true;
            for (row, q) in net.iter_mut().zip(line) {
                if let Some(p) = row.get_mut(j) {
                    *p = q;
                }
            }
        }
    }
    moved
}

/// [`straighten_nets`] on one row or column.
fn straighten_line(line: &mut [Vec3]) -> bool {
    let n = line.len();
    let (Some(&first), Some(&second), Some(&before), Some(&last)) = (line.first(), line.get(1), n.checked_sub(2).and_then(|i| line.get(i)), line.last()) else {
        return false;
    };
    if n < 3 {
        return false;
    }
    let gap = first - last;
    let lg = gap.len();
    if !(lg > 0.0 && lg < NET_SLIP) {
        return false;
    }
    let back = (170f64).to_radians().cos();
    let turns_back = |step: Vec3| {
        let ls = step.len();
        ls >= 100.0 * lg && gap.dot(step) < back * lg * ls
    };
    if !(turns_back(second - first) || turns_back(last - before)) {
        return false;
    }
    let mid = (first + last) * 0.5;
    if let Some(p) = line.first_mut() {
        *p = mid;
    }
    if let Some(p) = line.last_mut() {
        *p = mid;
    }
    true
}

/// [`crate::shell`] through SMLib: walls of `thickness` inside, open at the selected faces.
pub(crate) fn shell(b: &Body, open: &[Vec3], thickness: f64) -> Result<Body> {
    if !(thickness.is_finite() && thickness > 1e-6) {
        return Err(KernelError::Invalid("shell thickness must be positive".into()));
    }
    b.require_brep("shell")?;
    let (sb, order) = smlib_body_ordered(b)?;
    let opened = shell_open_faces(b, &sb, order.as_ref(), open)?;
    let tagged = sb.tagged(0).map_err(|e| failed("shell", "tag", e))?;
    let seen = std::cell::RefCell::new(None);
    // Each wall tried is checked as it is built, whatever the evaluation checks: a wall that
    // builds is one SMLib's check accepts, so the first wall stands or falls by it and a thinner
    // wall the refusal names does build. The kernel's shell gives its result by the topology test
    // alone (the plain call's contract), so this check is the one the result gets.
    let attempt = |t: f64| {
        crate::validation::validating(crate::Validation::EachStep, || {
            let result = tagged.shell_faces(&opened, -t).map_err(|e| {
                *seen.borrow_mut() = Some(e.clone());
                refused("shell", Some(t), e)
            })?;
            finish_run("shell", b, &sb, order.clone(), result)
        })
        .0
    };
    let (r, h) = match attempt(thickness) {
        Ok(done) => done,
        Err(first) => {
            let code = crate::failure::code_for(&first);
            let failure = seen.borrow().clone();
            // A fast run's refusal that the evaluation drops for a certified run of the same
            // shell needs no hint: each wall tried is a whole shell, and the certified run's
            // refusal, the one shown, tries them itself. A fast run says its hint depends on its
            // rigor, left or tried, so the evaluation neither keeps nor settles that refusal
            // whatever its kind.
            let error = match failure {
                // A fold the kernel bounds (the smallest radius the face curves at on the
                // wall's side) is refused at once with that bound, as a fillet names the
                // largest radius that fits: trying thinner walls instead cost a whole shell
                // each, minutes on a dense body (T-5017: 16 minutes after a 4 s refusal).
                Some(f) if fold_bound(&f, thickness).is_some() => first,
                Some(f) if shell_may_be_thinner(&f) && crate::rigor::certified_retry_follows() => {
                    crate::rigor::worded_by_rigor();
                    first
                }
                Some(f) if shell_may_be_thinner(&f) => {
                    if crate::rigor::rigor() == crate::rigor::Rigor::Fast {
                        crate::rigor::worded_by_rigor();
                    }
                    thinner_shell_hint(thickness, &f, first, |t| attempt(t).is_ok())
                }
                _ => first,
            };
            return Err(crate::failure::remember(error, code));
        }
    };
    let h = h.and_then(|h| with_offsets(&r, b, h, thickness));
    Ok(r.with_checked_history(h, &record::counts(&[b])))
}

/// The largest wall a fold refusal names for a wall of `thickness`: the smallest radius the
/// face curves at on the wall's side, where the kernel names one under the wall. `None` for
/// any other refusal, or a fold without that bound.
pub(crate) fn fold_bound(e: &SmError, thickness: f64) -> Option<f64> {
    match e {
        SmError::WallFolds { largest: Some(l), .. } if l.is_finite() && *l >= 0.0 && *l < thickness => Some(*l),
        _ => None,
    }
}

/// A refusal a thinner wall can cure: a fold, or a result that is not a solid.
fn shell_may_be_thinner(e: &SmError) -> bool {
    matches!(e, SmError::WallFolds { .. } | SmError::NotSolid | SmError::Refused(_) | SmError::RefusedWithDiagnostic { .. } | SmError::Status(_))
}

/// The walls tried under a refused one of `thickness`: from just under the wall the kernel
/// names as the largest (when it names one) down to half of it, else half and a quarter of the wall.
/// Three tries at most: each is a whole shell, and the dialog previews every edit.
pub(crate) fn thinner_walls(thickness: f64, largest: Option<f64>) -> Vec<f64> {
    let (base, steps): (f64, &[f64]) = match largest.filter(|l| l.is_finite() && *l > 0.0 && *l < thickness) {
        Some(l) => (l, &[0.95, 0.75, 0.5]),
        None => (thickness, &[0.5, 0.25]),
    };
    // Rounded to the micrometre first, so the wall tried is the wall the message names.
    steps.iter().map(|k| (base * k * 1e6).round() / 1e6).filter(|w| *w > 1e-6 && *w < thickness).collect()
}

/// The refusal of a shell of `thickness` with a hint that has been tried: the first of the
/// thinner walls that `builds` is the one named, so the wall the message offers does work. Where
/// none builds and the kernel refused the wall for folding, a face curving tighter than the wall
/// is thick, the message says the wall is not the obstacle. Any other cause is the kernel's own
/// refusal, `first`, kept as it is: a result that is not a solid at every wall is not a property
/// of the wall or of how the faces curve, and saying it is would blame valid input.
pub(crate) fn thinner_shell_hint(thickness: f64, failure: &SmError, first: KernelError, mut builds: impl FnMut(f64) -> bool) -> KernelError {
    let largest = match failure {
        SmError::WallFolds { largest, .. } => *largest,
        _ => None,
    };
    let walls = thinner_walls(thickness, largest);
    let t = crate::blend::trimmed_mm(thickness);
    if let Some(w) = walls.into_iter().find(|w| builds(*w)) {
        let w = crate::blend::trimmed_mm(w);
        let why = shell_refusal_cause(failure);
        return KernelError::Invalid(format!("shell: a wall of {t} mm does not fit: {why}; a wall of {w} mm builds"));
    }
    match first {
        KernelError::Invalid(_) | KernelError::Failed(_) | KernelError::Wrapper { .. } | KernelError::WallFolds { .. }
            if matches!(failure, SmError::WallFolds { .. }) =>
        {
            KernelError::Invalid(format!(
                "shell: a wall of {t} mm does not fit, and no thinner wall builds either, so the wall is not the obstacle: \
             a face of the body curves too tightly to offset inwards, or the body has faces too small or too many to offset into a solid \
             (a curve cut as many tiny flat pieces, for example); round the tight bend or rebuild the body with smoother faces"
            ))
        }
        other => other,
    }
}

/// Why the kernel refused a shell's wall, in the words of the cause it gives (#18284, #18239):
/// a fold only where it says the wall folds, an edge of the offset that closes to nothing
/// where it says so (a thin crest), and a result that is not a solid only where its check
/// says that. A refusal with no cause the shell can name says only that the kernel refused
/// it, never a cause it did not give.
fn shell_refusal_cause(failure: &SmError) -> String {
    use solidcore_ops::{Error as Ops, OffsetRefusal as Why, Unsoundness};
    const NOT_SOLID: &str = "the walls offset from this body do not close into a solid";
    let refusal = match failure {
        SmError::WallFolds { .. } => return "a face curves tighter than the wall is thick, so its offset would fold".into(),
        SmError::NotSolid => return NOT_SOLID.into(),
        SmError::Refused(r) | SmError::RefusedWithDiagnostic { refusal: r, .. } => r,
        _ => return "the kernel cannot offset this body's faces into that wall".into(),
    };
    let mm = crate::blend::trimmed_mm;
    match refusal {
        Ops::NotSolid => NOT_SOLID.into(),
        r if r.not_solid_test().is_some() => NOT_SOLID.into(),
        Ops::OffsetRefused { why, .. } => match why {
            Why::Unsound { what: Unsoundness::NotManifoldSolid } => NOT_SOLID.into(),
            Why::EdgeVanishes => "an edge of the wall closes to nothing, where the wall is as thick as the part is there \
                                  (a thin crest or ridge, for example)"
                .into(),
            Why::LoopGapUncertified => "a gap in the outline of a face's offset cannot be bridged within tolerance".into(),
            Why::TangentGapUncertified => "where an open face is tangent to a round, an end of the step between them falls off its edge \
                                           (a hole or a boss that crosses the round's edge on the open face, for example)"
                .into(),
            Why::Collapses { radius, .. } => {
                format!("a face's offset collapses onto a line or point, as the face curves with a radius of {} mm", mm(*radius))
            }
            Why::WallsMeetAcross { largest, .. } => format!(
                "the wall reaches half the width between two opposite faces (of a boss, for example); a wall there must be thinner than {} mm",
                mm(*largest)
            ),
            Why::LoopsCross { crossing } => format!("the outlines of a face's offset cross in a way the shell cannot resolve: {crossing}"),
            // the kernel's statement only in words: its own, never a cause read into it
            Why::Phrase { .. } => "the kernel cannot offset this body's faces into that wall".into(),
            why => format!("the kernel refuses the offset: {why}"),
        },
        other => format!("the kernel refuses the offset: {other}"),
    }
}

/// [`crate::offset_faces`] through SMLib: the faces `chosen` (indices in `b`'s face order)
/// moved `distance` along their outward normals. The moved faces are the faces themselves,
/// moved (Modified).
pub(crate) fn offset_faces(b: &Body, chosen: &[usize], distance: f64) -> Result<Body> {
    let at = face_points("offset faces", b, chosen)?;
    let tol = pick_tolerance(b);
    let pts = points(&at);
    let (r, h) = run("offset faces", b, None, |s| s.offset_faces(&pts, tol, distance))?;
    Ok(moved_faces(r, h, b, chosen))
}

fn moved_faces(r: Body, history: Option<History>, input: &Body, chosen: &[usize]) -> Body {
    let h = history.map(|mut h| {
        for f in &mut h.faces {
            if f.change == Change::Kept && f.origins.iter().any(|o| matches!(o, FaceOrigin::Face { face, .. } if chosen.contains(face))) {
                f.change = Change::Modified;
            }
        }
        h
    });
    r.with_checked_history(h, &[(input.face_count(), input.edge_count())])
}

/// Retrim a single support. Resolve the pick on the original body, without healing away
/// split faces, and carry that exact face into the tagged copy in its native order.
pub fn transform_face(b: &Body, at: Vec3, translate: Vec3, origin: Vec3, axis: Vec3, angle: f64) -> Result<Body> {
    const NAME: &str = "transform face";
    let _span = solidcraft_profile::span("kernel", "transform_face");
    b.require_brep(NAME)?;
    let tolerance = exact_pick_reach(b);
    let chosen = b.face_within(at, tolerance)?.ok_or_else(|| KernelError::Invalid(format!("no face at {at}")))?;
    let (sb, ob) = smlib_body_ordered(b)?;
    let order = ob.ok_or_else(|| KernelError::Failed("transform face: cannot match the body's face order".into()))?;
    let index = if order.faces.is_empty() {
        chosen
    } else {
        order.faces.iter().position(|&face| face == chosen).ok_or_else(|| KernelError::Failed("transform face: missing selected face".into()))?
    };
    let pick = solidcraft_smlib::PickedFace { index, at: at.into(), tolerance };
    let tagged = sb.tagged(0).map_err(|e| failed(NAME, "tag", e))?;
    let (r, changed) = tagged.transform_face(pick, translate.into(), origin.into(), axis.into(), angle).map_err(|e| refused(NAME, None, e))?;
    if !changed {
        solidcraft_smlib::trace::exported(&r, b.record());
        return Ok(b.unchanged_step());
    }
    let (r, h) = finish_run(NAME, b, &sb, Some(order), r)?;
    Ok(moved_faces(r, h, b, &[chosen]).with_split_lines(b.splits.clone()).inherit_regularization_protection(b))
}

/// How many times [`thicken`] halves a sheet's spline faces whose wall comes out too large.
const MAX_HALVINGS: usize = 2;

/// [`crate::thicken`] through SMLib: the sheet `b` grown by `thickness` along its faces'
/// normals, or half each way when `symmetric`. Open sheets grow side walls along their rim;
/// closed single-shell sheets become hollow two-shell solids.
/// SMLib fits a free-form face's offset with a net that can outgrow what the evaluator takes
/// (a tube swept along a spline, 430 × 9 control points, thickened outward: 864 × 415, past 2^18
/// points); then the sheet's spline faces are halved and the halves thickened, each fitted on its
/// own ([`thicken_halved`]).
pub(crate) fn thicken(b: &Body, thickness: f64, symmetric: bool) -> Result<Body> {
    thicken_within(b, thickness, symmetric, MAX_HALVINGS)
}

fn thicken_within(b: &Body, thickness: f64, symmetric: bool, halvings: usize) -> Result<Body> {
    match thicken_once(b, thickness, symmetric) {
        Err(e) if halvings > 0 && too_large(&e) => thicken_halved(b, thickness, symmetric, halvings - 1).map_err(|_| e),
        other => other,
    }
}

/// Whether `e` says a spline surface has more control points than the evaluator takes
/// (`solidcraft_geom`'s `TooLarge`, reported through the export of SMLib's result).
fn too_large(e: &KernelError) -> bool {
    let text = e.to_string();
    text.contains("a spline surface of") && text.contains("points")
}

/// [`thicken`] of `b` with each spline face cut in two by the plane of its iso curve half way
/// along the direction with more control points (that curve must be flat: a swept section), the
/// halves thickened, and the history composed back onto `b`'s faces and edges (3DCadCraft
/// addition).
fn thicken_halved(b: &Body, thickness: f64, symmetric: bool, halvings: usize) -> Result<Body> {
    let r = b.record();
    let mut cut = b.clone();
    let mut inner: Option<History> = None;
    for f in 0..r.faces.len() {
        let Some(plane) = r.faces.get(f).and_then(middle_plane) else { continue };
        // The faces of `cut` that are face f of `b`: before any split, f itself.
        let faces: Vec<usize> = match &inner {
            None => vec![f],
            Some(h) => h
                .faces
                .iter()
                .enumerate()
                .filter(|(_, p)| p.origins.iter().any(|o| matches!(o, FaceOrigin::Face { face, .. } if *face as usize == f)))
                .map(|(i, _)| i)
                .collect(),
        };
        let split = crate::splitface::split_faces_with_map(&cut, &faces, &crate::splitface::SplitTool::Plane(plane))?.0;
        let h = split.history().cloned().ok_or_else(|| KernelError::Failed("thicken: the halved sheet has no history".into()))?;
        inner = Some(match inner {
            None => h,
            Some(before) => h.substituted(0, &before).map_err(|e| KernelError::Failed(e.to_string()))?,
        });
        cut = split;
    }
    let Some(inner) = inner else { return Err(KernelError::Failed("thicken: no spline face to halve".into())) };
    let made = thicken_within(&cut, thickness, symmetric, halvings)?;
    let h = made.history().cloned().and_then(|h| h.substituted(0, &inner).ok());
    Ok(made.with_checked_history(h, &record::counts(&[b])))
}

/// The plane of the iso curve of `face`'s spline surface half way along the parameter with more
/// control points, where that curve is flat (within a millionth of its size).
fn middle_plane(face: &solidcore_record::brep::Face) -> Option<solidcore_record::Plane> {
    use solidcore_record::brep::Surface;
    let (nu, nv) = match &face.surface {
        Surface::Spline { points, .. } => (points.len(), points.first()?.len()),
        Surface::RationalSpline { homogeneous, .. } => (homogeneous.len(), homogeneous.first()?.len()),
        _ => return None,
    };
    let s = solidcraft_kernel_services::brep::eval::SurfaceEval::new(face.parameters()).ok()?;
    let [[u0, u1], [v0, v1]] = face.domain;
    const SAMPLES: usize = 32;
    let pts: Vec<Vec3> = (0..SAMPLES)
        .map(|k| {
            let t = k as f64 / SAMPLES as f64;
            if nu >= nv { s.point([0.5 * (u0 + u1), v0 + t * (v1 - v0)]) } else { s.point([u0 + t * (u1 - u0), 0.5 * (v0 + v1)]) }
        })
        .collect::<Option<_>>()?;
    let centre = pts.iter().fold(Vec3::ZERO, |a, p| a + *p) * (1.0 / SAMPLES as f64);
    // Newell's normal of the closed polygon through the samples.
    let mut n = Vec3::ZERO;
    for (i, p) in pts.iter().enumerate() {
        let q = pts.get((i + 1) % SAMPLES)?;
        n = n + (*p - centre).cross(*q - centre);
    }
    let n = n.normalized()?;
    let size = pts.iter().map(|p| p.dist(centre)).fold(0.0, f64::max);
    if !(size > 0.0) || pts.iter().any(|p| (*p - centre).dot(n).abs() > 1e-6 * size.max(1.0)) {
        return None;
    }
    let x = (*pts.first()? - centre).normalized()?;
    let x = (x - n * x.dot(n)).normalized()?;
    Some(solidcore_record::Plane { origin: centre, x, y: n.cross(x) })
}

fn thicken_once(b: &Body, thickness: f64, symmetric: bool) -> Result<Body> {
    if !(thickness.is_finite() && thickness.abs() > 1e-9) {
        return Err(KernelError::Invalid("thickness must be non-zero".into()));
    }
    let closed = !b.is_surface();
    // One side: SMLib's thicken, or the hollow of a closed sheet.
    let one_side = |s: &Brep, t: f64| if closed { s.thicken_closed(t, false) } else { s.thicken(t, false) };
    let (r, h) = run("thicken", b, Some(thickness.abs()), |s| {
        // 3DCadCraft: a closed sheet's symmetric thicken is built from its two halves first.
        // `thicken_closed(t, true)` shells a copy of the surface moved half way, and on a
        // revolved spline egg that copy comes back too small past a wall of 1 mm with no error
        // (T 3: 11078 mm³, where the halves and Steiner's formula give 12309).
        if closed && symmetric {
            if let (Ok(out), Ok(inn)) = (one_side(s, 0.5 * thickness), one_side(s, -0.5 * thickness)) {
                if let Ok(Some(joined)) = out.boolean(&inn, solidcraft_smlib::BooleanOp::Union) {
                    return Ok(joined);
                }
            }
        }
        let made = if closed { s.thicken_closed(thickness, symmetric) } else { s.thicken(thickness, symmetric) };
        match made {
            // 3DCadCraft: a symmetric thicken moves the surface half way first; that fitted copy
            // can fail where the surface itself holds (an egg's pole: "the largest wall that
            // works is 0"). Then the two halves of the surface itself, joined along it.
            Err(e) if symmetric => {
                let (Ok(out), Ok(inn)) = (one_side(s, 0.5 * thickness), one_side(s, -0.5 * thickness)) else { return Err(e) };
                out.boolean(&inn, solidcraft_smlib::BooleanOp::Union)?.ok_or(e)
            }
            other => other,
        }
    })?;
    let step = if symmetric { thickness.abs() / 2.0 } else { thickness.abs() };
    // The walls first, while the sheet's edges still carry their tags on both copies.
    let h = h.map(with_edge_walls).and_then(|h| with_offsets(&r, b, h, step));
    // Half each way, both skins lie `step` from the sheet and come out as offsets of the same
    // face, so neither has a name of its own (#16784): the one behind keeps the face's.
    let h = if symmetric { h.map(|h| behind_keeps_source(&r, b, h, step)) } else { h };
    Ok(r.with_checked_history(h, &record::counts(&[b])))
}

/// `h`, a symmetric thicken's history (both skins offsets of their source face), with the skin
/// behind each source face (against its normal) recorded as that face, moved (Modified, or Split
/// where it is in pieces), as a one-sided thicken keeps its near skin and an offset solid its
/// moved faces; the skin in front stays its offset. `h` as it was when a skin's side can't be
/// told or a source face lacks a skin on either side.
fn behind_keeps_source(result: &Body, input: &Body, h: History, distance: f64) -> History {
    // Exact geometry only, all from the kernel: a point of the skin face (its closest point to
    // the result's box centre), the source face's closest point to that and its normal there,
    // and which of the two rays from there along the normal reaches the skin, `distance` away.
    let Ok(bounds) = result.exact_bounds() else { return h };
    let centre = (bounds.min + bounds.max) * 0.5;
    let side = |i: usize, face: usize| -> Option<bool> {
        let s = result.closest_to_point(&[i], &[], [centre.x, centre.y, centre.z]).ok()??.to;
        let q = input.closest_to_point(&[face], &[], s).ok()??.to;
        let n = input.face_normal_at(face, Vec3::from(q)).ok()??;
        let nearest = |d: Vec3| -> Option<Option<f64>> {
            let hits = result.face_hits_by_ray(q, [d.x, d.y, d.z]).ok()?;
            Some(hits.iter().filter(|hit| hit.face == i && hit.distance >= distance * 0.5).map(|hit| hit.distance).min_by(f64::total_cmp))
        };
        match (nearest(n)?, nearest(-n)?) {
            (None, Some(_)) => Some(true),
            (Some(_), None) => Some(false),
            // On a closed shell a ray along -n can cross the cavity and hit the far side of the
            // same outer face; the side the skin actually lies on is the hit near `distance`.
            (Some(front), Some(back)) if back <= distance * 1.5 && front > distance * 1.5 => Some(true),
            (Some(front), Some(back)) if front <= distance * 1.5 && back > distance * 1.5 => Some(false),
            _ => None,
        }
    };
    let mut behind: Vec<Option<usize>> = vec![None; h.faces.len()];
    let mut sides: BTreeMap<usize, [usize; 2]> = BTreeMap::new();
    for (i, f) in h.faces.iter().enumerate() {
        let [FaceOrigin::Offset { operand: 0, face }] = f.origins[..] else { continue };
        let Some(back) = side(i, face) else { return h };
        sides.entry(face).or_default()[usize::from(back)] += 1;
        if back {
            behind[i] = Some(face);
        }
    }
    if sides.is_empty() || sides.values().any(|[front, back]| *front == 0 || *back == 0) {
        return h;
    }
    let mut h = h;
    for (f, back) in h.faces.iter_mut().zip(&behind) {
        if let Some(face) = *back {
            let pieces = sides.get(&face).map_or(1, |[_, n]| *n);
            f.origins = vec![FaceOrigin::Face { operand: 0, face }];
            f.change = if pieces > 1 { Change::Split } else { Change::Modified };
        }
    }
    let faces = h.faces.clone();
    for e in &mut h.edges {
        if e.faces.iter().any(|f| behind.get(*f).is_some_and(Option::is_some)) {
            e.origins = record::meeting(&e.faces, &faces);
        }
    }
    h
}

/// [`crate::offset_solid`] through SMLib: the closed solid `b` grown by `distance` along its
/// faces' outward normals (negative: shrunk), the convex edges extended or (`round`) rounded with
/// `distance` as the radius. Each moved face is the face itself, moved (Modified); a round SMLib
/// makes along an edge or at a corner is new.
pub(crate) fn offset_solid(b: &Body, distance: f64, round: bool) -> Result<Body> {
    if !(distance.is_finite() && distance.abs() > 1e-9 && distance.abs() <= 1e6) {
        return Err(KernelError::Invalid("the offset distance must be non-zero and at most 1e6 mm".into()));
    }
    let (r, h) = run("offset", b, None, |s| s.offset_solid(distance, round))?;
    let h = h.map(|mut h| {
        for f in &mut h.faces {
            if f.change == Change::Kept && f.origins.iter().any(|o| matches!(o, FaceOrigin::Face { operand: 0, .. })) {
                f.change = Change::Modified;
            }
        }
        h
    });
    Ok(r.with_checked_history(h, &record::counts(&[b])))
}

/// [`crate::draft`] through SMLib: the faces under the points `at` (flat, parallel to `pull`)
/// tilted by `angle` about their lines on `neutral`, leaning in going along `pull`; the faces
/// around them extended or trimmed to meet them. A tilted face is the face itself (Modified).
/// A face SMLib can't draft (neither flat nor a cone or cylinder about the pull, or a plane not
/// parallel to it) is "not supported yet", naming which.
pub(crate) fn draft(b: &Body, at: &[Vec3], neutral: &solidcore_record::Plane, pull: Vec3, angle: f64) -> Result<Body> {
    // A draft of 0° tilts nothing, and SMLib refuses it only as "invalid argument for SMLib".
    if !angle.is_finite() || angle == 0.0 || angle.abs() >= std::f64::consts::FRAC_PI_2 - 1e-3 {
        return Err(KernelError::Invalid("draft angle must be between −90° and 90°, and not 0°".into()));
    }
    let pull = pull.normalized().ok_or_else(|| KernelError::Invalid("pull direction".into()))?;
    let normal = neutral.normal().normalized().ok_or_else(|| KernelError::Invalid("neutral plane".into()))?;
    if normal.dot(pull).abs() < 1e-9 {
        return Err(KernelError::Failed("the neutral plane is parallel to the pull direction".into()));
    }
    let chosen = faces_under(b, at)?;
    let tol = pick_tolerance(b);
    let pts = points(&face_points("draft", b, &chosen)?);
    let o = neutral.origin;
    let (r, h) = run("draft", b, None, |s| s.draft(&pts, tol, [o.x, o.y, o.z], [normal.x, normal.y, normal.z], [pull.x, pull.y, pull.z], angle))?;
    Ok(moved_faces(r, h, b, &chosen))
}

/// The face of `b` under each point: the face of the nearest triangle, within the picking reach.
fn faces_under(b: &Body, at: &[Vec3]) -> Result<Vec<usize>> {
    let reach = pick_tolerance(b);
    let mesh = b.mesh(&crate::MeshTolerance::chord((b.size() * 1e-3).max(1e-3)))?;
    let mut out: Vec<usize> = Vec::new();
    for p in at {
        let near = mesh
            .triangles
            .iter()
            .zip(&mesh.tri_face)
            .filter_map(|(t, f)| mesh.tri(t).map(|[x, y, z]| (solidcraft_geom::compare::closest_on_triangle(*p, x, y, z).dist(*p), *f as usize)))
            .min_by(|x, y| x.0.total_cmp(&y.0));
        match near {
            Some((d, f)) if d < reach => {
                if !out.contains(&f) {
                    out.push(f);
                }
            }
            _ => return Err(KernelError::Invalid(format!("no face at {p}"))),
        }
    }
    Ok(out)
}

/// A point inside each face `faces` of `b`, on the face itself: SMLib's own
/// (`SmFace::CalculateAnInternalPoint`), as SMLib takes the face nearest each point (#21721).
/// Where the record numbers SMLib's faces, `faces` alone are asked: a face elsewhere on the body
/// that SMLib finds no point inside (a flat-flank thread's) does not refuse the operation.
pub(crate) fn face_points(op: &str, b: &Body, faces: &[usize]) -> Result<Vec<Vec3>> {
    let (sb, order) = smlib_body_ordered(b)?;
    let vecs = |pts: Vec<[f64; 3]>| pts.into_iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect::<Vec<_>>();
    let missing = |f: &usize| KernelError::Failed(format!("{op}: face {f} has no point inside it"));
    let Some(o) = order else {
        // Numbered apart from its record: the SMLib face of each kernel face is the one each point lies on.
        let inside = vecs(sb.face_points().map_err(|e| failed(op, "a point inside each face", e))?);
        let reach = exact_pick_reach(b);
        let mut found = vec![None; faces.len()];
        for p in &inside {
            if found.iter().all(Option::is_some) {
                break;
            }
            if let Some(g) = b.face_within(*p, reach)? {
                for (slot, f) in found.iter_mut().zip(faces) {
                    if *f == g {
                        slot.get_or_insert(*p);
                    }
                }
            }
        }
        return faces.iter().zip(found).map(|(f, p)| p.ok_or_else(|| missing(f))).collect();
    };
    let smlib_faces: Vec<usize> = faces
        .iter()
        .map(|f| if o.faces.is_empty() { Some(*f) } else { o.faces.iter().position(|c| c == f) }.ok_or_else(|| missing(f)))
        .collect::<Result<_>>()?;
    Ok(vecs(sb.face_points_of(&smlib_faces).map_err(|e| failed(op, "a point inside each chosen face", e))?))
}

fn area([a, b, c]: &[Vec3; 3]) -> f64 {
    (*b - *a).cross(*c - *a).len()
}

/// `h` over `[input]` with each result face that lies `distance` (more than half of it) from
/// the input face it is tagged with recorded as that face's offset, the faces left on their
/// input face Split only where several still share it, and every edge of an offset face as
/// where its faces meet. `None` where a face cannot be measured.
fn with_offsets(result: &Body, input: &Body, mut h: History, distance: f64) -> Option<History> {
    let chord = (input.size().max(result.size()) * 1e-3).min(distance / 8.0).max(1e-6);
    let source = input.mesh(&crate::MeshTolerance::chord(chord)).ok()?;
    let made = result.mesh(&crate::MeshTolerance::chord(chord)).ok()?;
    let at = |mesh: &solidcraft_geom::Mesh, face: usize| -> Vec<[Vec3; 3]> {
        mesh.triangles.iter().zip(&mesh.tri_face).filter(|(_, t)| **t as usize == face).filter_map(|(t, _)| mesh.tri(t)).collect()
    };
    let mut offset = vec![false; h.faces.len()];
    for (i, f) in h.faces.iter_mut().enumerate() {
        let [FaceOrigin::Face { operand: 0, face }] = f.origins[..] else { continue };
        let tris = at(&made, i);
        let p = tris.iter().max_by(|x, y| area(x).total_cmp(&area(y))).map(|[a, b, c]| (*a + *b + *c) * (1.0 / 3.0))?;
        let under = at(&source, face);
        let d = under.iter().map(|[a, b, c]| solidcraft_geom::compare::closest_on_triangle(p, *a, *b, *c).dist(p)).fold(f64::INFINITY, f64::min);
        if !d.is_finite() {
            return None;
        }
        if d > distance / 2.0 {
            *f = record::generated(vec![FaceOrigin::Offset { operand: 0, face }]);
            offset[i] = true;
        }
    }
    // Faces still on an input face: Split only where several share it.
    let mut uses: BTreeMap<FaceOrigin, usize> = BTreeMap::new();
    for f in &h.faces {
        if let [o @ FaceOrigin::Face { .. }] = f.origins[..] {
            *uses.entry(o).or_default() += 1;
        }
    }
    for f in &mut h.faces {
        if f.change == Change::Split
            && let [o @ FaceOrigin::Face { .. }] = f.origins[..]
            && uses.get(&o) == Some(&1)
        {
            f.change = Change::Modified;
        }
    }
    let faces = h.faces.clone();
    for e in &mut h.edges {
        if e.faces.iter().any(|f| offset.get(*f).copied().unwrap_or(false)) {
            e.origins = record::meeting(&e.faces, &faces);
        }
    }
    Some(h)
}

/// `h` with each face new to the operation that stands on exactly one input edge (its edges
/// tagged with that edge, a thickened sheet's wall) recorded as made in place of that edge.
fn with_edge_walls(mut h: History) -> History {
    let mut along: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); h.faces.len()];
    for e in &h.edges {
        for o in &e.origins {
            if let EdgeOrigin::Edge { operand: 0, edge } = o {
                for f in &e.faces {
                    if let Some(s) = along.get_mut(*f) {
                        s.insert(*edge);
                    }
                }
            }
        }
    }
    for (f, edges) in h.faces.iter_mut().zip(&along) {
        if f.origins.is_empty()
            && let [edge] = edges.iter().copied().collect::<Vec<_>>()[..]
        {
            *f = record::generated(vec![FaceOrigin::Edge { operand: 0, edge }]);
        }
    }
    h
}
