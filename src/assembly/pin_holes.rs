//! The holes a pin generator cuts into the parts it joins (spec
//! 6.2-design-calculators §3.10, Inventor's Clevis / Secure / Radial Pin
//! generators make the pin's hole in the parts). Like Bolted Connection
//! (owner 2026-11-07: the holes go into the parts' own files, where a drawing
//! sees them) each part the pin passes through gets one Hole feature of its
//! own: on the face the pin enters by when that face is square to the pin,
//! else on a hidden Fixed work plane square to the pin at the entry.
//!
//! What a pin passes through is read along its axis from the parts'
//! triangles ([`super::bolted::crossings`], [`super::bolted::intervals`]): a part the axis
//! meets no material of (a pin put into an existing hole) is not cut. A
//! part's hole runs from its first entry; Through All when the pin leaves
//! the part's last stretch of material, else blind (a pin ending inside the
//! part: a drilled point; a pin leaving a wall that the part has more of
//! further on, a hub's wall: a flat bottom a little past the wall, into the
//! space beyond it). The hole is the pin's nominal diameter; its fit is a
//! note ([`crate::design::fit_note`]), as the gears' bores are.
//!
//! The record ([`PinHoles`] in `AssemblyDocument::pin_holes`) lists each
//! hole by the part it is in, so Delete of the pin and Edit (holes made
//! again) find them. A part placed twice gets each hole once (a hole at the
//! same place of the same part is not cut twice).

use std::rc::Rc;

use serde::{Deserialize, Serialize};

use super::bolted::{crossings, intervals};
use super::relation::GeomRef;
use super::tree::{self, Linked};
use crate::document::{DocRef, DocumentData, DocumentId, Project};
use crate::kernel::{FaceId, Point3, Real, Transform3, Vector3};
use crate::part::PartDocument;

/// One hole a pin made: the part it is in, its Hole feature and the hidden
/// work plane its sketch stands on (when not on a face).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinHole {
    /// The part (in the top file's terms; a linked file's part too).
    pub component: DocRef,
    /// The Hole feature's id.
    pub hole: String,
    /// The hidden work plane's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<String>,
}

/// The holes of one placed pin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PinHoles {
    /// The pin's occurrence.
    pub pin: u32,
    /// The fit the holes are noted with (`H7`, `H11`…).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub fit: String,
    /// The holes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub holes: Vec<PinHole>,
}

/// How deep a cut goes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Depth {
    /// Through the whole part.
    ThroughAll,
    /// Blind; `point`: a drilled point (the pin ends in the material), else
    /// a flat bottom (in the air past a wall).
    Blind {
        /// From the entry (mm).
        depth: Real,
        /// A drilled point.
        point: bool,
    },
}

/// One part's cut along the pin (part coordinates).
#[derive(Clone, Debug, PartialEq)]
pub struct Cut {
    /// The part.
    pub component: DocRef,
    /// The occurrence path from the top assembly.
    pub path: Vec<u32>,
    /// Where the hole starts (on the pin's axis).
    pub origin: Point3,
    /// The pin's direction (unit, into the material).
    pub dir: Vector3,
    /// How deep.
    pub depth: Depth,
    /// The face the axis enters the part by (when it enters at or after the
    /// start plane).
    pub entry: Option<FaceId>,
}

/// Material stretches shorter than this are not cut (mm).
const EPS: Real = 1e-3;

/// Whether the segment `o + t·d`, `t` in `[0, len]`, meets box `b` grown by
/// `pad` (slab test).
fn segment_meets(b: (Point3, Point3), o: Point3, d: Vector3, len: Real, pad: Real) -> bool {
    let (mut lo, mut hi) = (0.0_f64, len);
    for k in 0..3 {
        let (a, z) = (b.0[k] - pad, b.1[k] + pad);
        if d[k].abs() < 1e-12 {
            if o[k] < a || o[k] > z {
                return false;
            }
            continue;
        }
        let (t1, t2) = ((a - o[k]) / d[k], (z - o[k]) / d[k]);
        lo = lo.max(t1.min(t2));
        hi = hi.min(t1.max(t2));
        if lo > hi {
            return false;
        }
    }
    true
}

/// The cuts a pin from `at` along `dir` (assembly coordinates, unit), `len`
/// long and Ø`d`, makes in the parts of assembly `asm_id`: every shown part
/// at any depth (linked files, subassemblies) except the occurrences
/// `skip` (top-level ids: the pin itself, fasteners, other pins).
#[allow(clippy::too_many_arguments)]
pub fn cuts(
    project: &Project,
    linked: &Linked,
    asm_id: DocumentId,
    at: Point3,
    dir: Vector3,
    len: Real,
    d: Real,
    skip: &[u32],
) -> Result<Vec<Cut>, String> {
    let Some(DocumentData::Assembly(a)) = project.document(asm_id).map(|x| &x.data) else {
        return Err("not an assembly".into());
    };
    let dir = dir.try_normalize(1e-12).ok_or("the pin has no direction")?;
    if len.is_nan() || len <= EPS {
        return Err("the pin has no length".into());
    }
    let mut out: Vec<Cut> = Vec::new();
    for leaf in tree::leaves(project, linked, DocRef::local(asm_id), a) {
        if leaf.path.first().is_some_and(|t| skip.contains(t)) {
            continue;
        }
        let Some(part) = tree::part_of(project, linked, leaf.component) else {
            continue;
        };
        let inv = leaf.world.inverse();
        let (o, u) = (inv * at, inv * dir);
        match part.body.bounding_box() {
            Some(b) if segment_meets(b, o, u, len, d) => {}
            _ => continue,
        }
        let mesh = super::PickMesh::of(part);
        let all = intervals(0, crossings(mesh.triangles(), &o, &u));
        let inside: Vec<_> = all
            .iter()
            .filter(|p| p.to > EPS && p.from < len - EPS && p.to - p.from > EPS)
            .copied()
            .collect();
        let (Some(first), Some(last)) = (inside.first(), inside.last()) else {
            continue;
        };
        let start = first.from.max(0.0);
        let next = all.iter().find(|p| p.from > last.to + EPS);
        let depth = if last.to > len + EPS {
            // The pin ends inside the part: a drilled blind hole.
            Depth::Blind {
                depth: len - start,
                point: true,
            }
        } else if let Some(n) = next {
            // More of the part beyond (a hub's far wall): past this wall
            // into the space before it, never as far as it.
            Depth::Blind {
                depth: last.to - start + d.min((n.from - last.to) / 2.0),
                point: false,
            }
        } else {
            Depth::ThroughAll
        };
        let origin = o + u * start;
        // A part placed twice along the pin: one hole.
        if out
            .iter()
            .any(|c| c.component == leaf.component.base() && (c.origin - origin).norm() < 1e-6)
        {
            continue;
        }
        out.push(Cut {
            component: leaf.component.base(),
            path: leaf.path.clone(),
            origin,
            dir: u,
            depth,
            entry: (first.from >= -EPS).then_some(first.entry),
        });
    }
    Ok(out)
}

fn perpendicular(d: &Vector3) -> Vector3 {
    let t = if d.x.abs() < 0.9 {
        Vector3::x()
    } else {
        Vector3::y()
    };
    (t - d * d.dot(&t)).normalize()
}

/// The Hole of a cut, Ø`d`.
pub fn hole_spec(d: Real, depth: Depth) -> crate::part::hole::HoleSpec {
    use crate::part::hole::{DrillPoint, HoleSpec, Termination};
    let mut s = HoleSpec::simple(d, 1.0);
    match depth {
        Depth::ThroughAll => {
            s.termination = Termination::ThroughAll;
            s.drill_point = DrillPoint::Flat;
        }
        Depth::Blind { depth, point } => {
            s.depth = depth;
            if !point {
                s.drill_point = DrillPoint::Flat;
            }
        }
    }
    s
}

/// Writes cut `c` (Ø`d`) into `part` as one Hole feature: on the entry face
/// `face` when its plane is square to the pin, else on a hidden Fixed work
/// plane at the entry. On failure the part is as it was.
pub fn drill(
    part: &mut PartDocument,
    c: &Cut,
    d: Real,
    face: Option<&str>,
) -> Result<PinHole, String> {
    use crate::part::hole::{HoleCenter, HoleFeature};
    use crate::part::work::{WorkDef, WorkFeature, WorkPlaneDef};
    let before = part.clone();
    let spec = hole_spec(d, c.depth);
    let res = (|| -> Result<PinHole, String> {
        // On the face (associative) when it is square to the pin.
        if let Some(face) = face {
            let mut q = part.clone();
            if let Ok((i, ids)) = q.create_hole_sketch(face, &[c.origin]) {
                let n = q.sketches[i].sketch.plane.normal.into_inner();
                if n.dot(&c.dir) < -1.0 + 1e-9 {
                    let mut def = HoleFeature::new(spec.clone());
                    def.sketch = q.sketches[i].id.clone();
                    def.centers = ids.into_iter().map(HoleCenter::Point).collect();
                    if let Ok(id) = q.add_hole(def) {
                        if q.feature_health.contains_key(&id) {
                            return Err(q.feature_health[&id].clone());
                        }
                        *part = q;
                        return Ok(PinHole {
                            component: c.component,
                            hole: id,
                            plane: None,
                        });
                    }
                }
            }
        }
        // A plane of its own square to the pin; the hole drills against its
        // normal.
        let x = perpendicular(&c.dir);
        let mut w = WorkFeature::new(WorkDef::Plane(WorkPlaneDef::Fixed {
            origin: [c.origin.x, c.origin.y, c.origin.z],
            normal: [-c.dir.x, -c.dir.y, -c.dir.z],
            x_axis: [x.x, x.y, x.z],
        }));
        w.visible = false;
        let plane = part.add_work(w).map_err(|e| e.to_string())?;
        let opts = crate::part::SketchOptions {
            auto_project_origin: false,
            auto_reference_edges: false,
            ..Default::default()
        };
        let placement = crate::part::SketchPlacement {
            plane: crate::part::PlaneRef::Work(plane.clone()),
            ..Default::default()
        };
        let i = part
            .create_sketch(placement, &opts)
            .map_err(|e| e.to_string())?;
        let ps = &mut part.sketches[i];
        let at = ps.sketch.plane.project(&c.origin);
        let pid = ps.sketch.add_center_point(at);
        let mut def = HoleFeature::new(spec.clone());
        def.sketch = part.sketches[i].id.clone();
        def.centers = vec![HoleCenter::Point(pid)];
        let id = part.add_hole(def).map_err(|e| e.to_string())?;
        if let Some(e) = part.feature_health.get(&id) {
            return Err(e.clone());
        }
        Ok(PinHole {
            component: c.component,
            hole: id,
            plane: Some(plane),
        })
    })();
    if res.is_err() {
        *part = before;
    }
    res
}

/// Removes hole `h` (its Hole feature, its sketch and its work plane) from
/// `part`.
pub fn undrill(part: &mut PartDocument, h: &PinHole) -> Result<(), String> {
    super::bolted::undrill(part, &h.hole)?;
    if let Some(p) = &h.plane
        && let Some(k) = part.features.iter().position(|f| f.id() == p)
    {
        part.delete_features(
            k,
            crate::part::history::DeleteOptions {
                consumed_sketches: true,
                dependents: false,
            },
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Changes part `r` with `f`: a part of `project`, or of a linked file (the
/// change goes into `project.linked_edits` and into `linked`, so later
/// reads see it).
fn with_part_mut<R>(
    project: &mut Project,
    linked: &mut Linked,
    r: DocRef,
    f: impl FnOnce(&mut PartDocument) -> Result<R, String>,
) -> Result<R, String> {
    let Some(lib) = r.library else {
        return match project.document_mut(r.document).map(|d| &mut d.data) {
            Some(DocumentData::Part(p)) => f(p),
            _ => Err("a part the pin passes through is missing".into()),
        };
    };
    let mut file = match project.linked_edits.get(&lib) {
        Some(p) => (**p).clone(),
        None => linked
            .get(lib)
            .cloned()
            .ok_or("a linked part file is not loaded")?,
    };
    let out = match file.document_mut(r.document).map(|d| &mut d.data) {
        Some(DocumentData::Part(p)) => f(p)?,
        _ => return Err("a part the pin passes through is missing from its file".into()),
    };
    linked.insert(lib, Rc::new(file.clone()));
    project.linked_edits.insert(lib, std::sync::Arc::new(file));
    Ok(out)
}

/// The face named in `part` that `id` is (the entry face's name).
fn face_name(part: &PartDocument, id: FaceId) -> Option<String> {
    part.body.face(id).and_then(|f| f.name.clone())
}

/// What [`make`] needs.
#[derive(Clone, Debug)]
pub struct Making {
    /// The pin's occurrence (placed already).
    pub pin: u32,
    /// Where it starts and its direction into the material (assembly
    /// coordinates).
    pub at: Point3,
    /// Unit direction.
    pub dir: Vector3,
    /// Its length from `at`.
    pub length: Real,
    /// Its diameter (the holes').
    pub d: Real,
    /// The fit noted.
    pub fit: String,
    /// Occurrences never cut (fasteners, other pins).
    pub skip: Vec<u32>,
}

/// The ids no pin may cut: bolted fasteners and the pins with holes.
pub fn never_cut(asm: &crate::document::AssemblyDocument) -> Vec<u32> {
    asm.bolts
        .iter()
        .flat_map(|b| b.fasteners.iter().map(|f| f.occurrence))
        .chain(asm.pin_holes.iter().map(|p| p.pin))
        .collect()
}

/// Cuts the holes of pin `m.pin` into the parts it passes through (after
/// [`remove`] of its old ones, for Edit) and records them. Returns the
/// `linked` the change leaves (linked parts drilled: also in
/// `project.linked_edits`) and the first hole's wall as a reference the pin
/// can be mated to (`None`: nothing cut). All or nothing (rule 5).
pub fn make(
    project: &mut Project,
    linked: &Linked,
    asm_id: DocumentId,
    m: &Making,
) -> Result<(Linked, Option<GeomRef>), String> {
    let mut trial = project.clone();
    let mut lk = linked.clone();
    remove_in(&mut trial, &mut lk, asm_id, m.pin)?;
    let mut skip = m.skip.clone();
    skip.push(m.pin);
    let cuts = cuts(&trial, &lk, asm_id, m.at, m.dir, m.length, m.d, &skip)?;
    let mut holes = Vec::new();
    let mut wall = None;
    for c in &cuts {
        let h = with_part_mut(&mut trial, &mut lk, c.component, |p| {
            let face = c.entry.and_then(|f| face_name(p, f));
            drill(p, c, m.d, face.as_deref())
        })
        .map_err(|e| format!("the hole in a part: {e}"))?;
        if wall.is_none() {
            let side = perpendicular(&c.dir);
            let q = c.origin + c.dir * 1e-3 + side * (m.d / 2.0);
            let (top, sub) = c.path.split_first().ok_or("an empty occurrence path")?;
            wall = Some(GeomRef::Face {
                occurrence: *top,
                sub: sub.to_vec(),
                name: format!("{}:Bore:1", h.hole),
                hint: [q.x, q.y, q.z],
            });
        }
        holes.push(h);
    }
    let Some(DocumentData::Assembly(a)) = trial.document_mut(asm_id).map(|x| &mut x.data) else {
        return Err("not an assembly".into());
    };
    if !holes.is_empty() {
        a.pin_holes.push(PinHoles {
            pin: m.pin,
            fit: m.fit.clone(),
            holes,
        });
    }
    *project = trial;
    Ok((lk, wall))
}

/// Removes the holes pin `pin` made (Delete of the pin, Edit before its
/// holes are cut again) and its record. Returns the `linked` the change
/// leaves. Nothing to do for a pin without holes.
pub fn remove(
    project: &mut Project,
    linked: &Linked,
    asm_id: DocumentId,
    pin: u32,
) -> Result<Linked, String> {
    let mut trial = project.clone();
    let mut lk = linked.clone();
    remove_in(&mut trial, &mut lk, asm_id, pin)?;
    *project = trial;
    Ok(lk)
}

fn remove_in(
    project: &mut Project,
    linked: &mut Linked,
    asm_id: DocumentId,
    pin: u32,
) -> Result<(), String> {
    let Some(DocumentData::Assembly(a)) = project.document_mut(asm_id).map(|x| &mut x.data) else {
        return Err("not an assembly".into());
    };
    let Some(k) = a.pin_holes.iter().position(|p| p.pin == pin) else {
        return Ok(());
    };
    let rec = a.pin_holes.remove(k);
    for h in rec.holes.iter().rev() {
        // A part since deleted from the file has nothing to undo.
        let gone = h.component.library.is_none()
            && !matches!(
                project.document(h.component.document).map(|d| &d.data),
                Some(DocumentData::Part(_))
            );
        if gone {
            continue;
        }
        with_part_mut(project, linked, h.component, |p| undrill(p, h))?;
    }
    Ok(())
}

/// Places a new pin: `part` as a document of the design file, its
/// occurrence at [`frame`] of `m.at` / `m.dir` (`m.pin` is ignored), its
/// holes cut when `cut`, then seated — its Z axis Mated to the first hole it
/// cut (else to `axis`, the picked hole or circle), its XY plane on `start`;
/// what is missing a coordinate system of the assembly. Returns the
/// occurrence and the `linked` the change leaves. All or nothing.
#[allow(clippy::too_many_arguments)]
pub fn place(
    project: &mut Project,
    linked: &Linked,
    asm_id: DocumentId,
    part: PartDocument,
    name: &str,
    m: &Making,
    cut: bool,
    axis: Option<GeomRef>,
    start: Option<GeomRef>,
) -> Result<(u32, Linked), String> {
    let mut trial = project.clone();
    let frame = frame(m.at, m.dir);
    let name = trial.free_name(name);
    let doc = trial.add_document(name.clone(), DocumentData::Part(part));
    let Some(DocumentData::Assembly(a)) = trial.document_mut(asm_id).map(|x| &mut x.data) else {
        return Err("not an assembly".into());
    };
    let occ = a.place(DocRef::local(doc), &name, frame, false);
    let (lk, wall) = if cut {
        make(
            &mut trial,
            linked,
            asm_id,
            &Making {
                pin: occ,
                ..m.clone()
            },
        )?
    } else {
        (linked.clone(), None)
    };
    crate::design::fit_note::write_as(&mut trial, doc, m.d, &m.fit, PIN_HOLE_FIT);
    let axis = wall.or(axis);
    with(lk.clone(), || -> Result<(), String> {
        let (ax, st) = match (axis, start) {
            (Some(a), Some(s)) => (a, s),
            (a, s) => {
                let (ua, us) = super::elements::ucs_seat(&mut trial, asm_id, &frame)?;
                (a.unwrap_or(ua), s.unwrap_or(us))
            }
        };
        let q = trial.clone();
        let Some(DocumentData::Assembly(a)) = trial.document_mut(asm_id).map(|x| &mut x.data)
        else {
            return Err("not an assembly".into());
        };
        super::elements::seat(&q, a, occ, ax, st).map(|_| ())
    })?;
    *project = trial;
    Ok((occ, lk))
}

/// The custom property a pin's hole fit is noted in.
pub const PIN_HOLE_FIT: &str = "Pin Hole Fit";

/// The record of pin `pin`, if it cut holes.
pub fn of(asm: &crate::document::AssemblyDocument, pin: u32) -> Option<&PinHoles> {
    asm.pin_holes.iter().find(|p| p.pin == pin)
}

/// Runs `f` with `linked` as the elements' linked files (seat and solve read
/// them).
pub fn with<R>(linked: Linked, f: impl FnOnce() -> R) -> R {
    super::elements::with_linked(Rc::new(linked), f)
}

/// The pin's place from where it starts and its direction: its Z along the
/// direction (into the material), its origin at the start.
pub fn frame(at: Point3, dir: Vector3) -> Transform3 {
    super::create::frame_on(at, dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::AssemblyDocument;

    fn plate(t: Real) -> PartDocument {
        let mut p = PartDocument::with_box("Box1", [60.0, 40.0, t]).expect("box");
        p.regenerate().expect("built");
        p
    }

    fn volume(p: &PartDocument) -> Real {
        p.exact_bodies
            .0
            .iter()
            .filter_map(|b| b.volume_at(1e-3))
            .sum()
    }

    /// A clevis pin down through a fork plate, a rod and the fork's other
    /// plate (one part placed twice): one Through All hole in the fork's
    /// part, one in the rod; the volumes drop by the holes; remove puts all
    /// back.
    #[test]
    fn a_pin_cuts_through_the_plates_it_joins() {
        let mut p = Project::new("Pins");
        let fork = p.add_document("Fork", DocumentData::Part(plate(8.0)));
        let rod = p.add_document("Rod", DocumentData::Part(plate(12.0)));
        let asm = p.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        let place = |z: Real| Transform3::translation(0.0, 0.0, z);
        let (top, mid, low) = {
            let Some(DocumentData::Assembly(a)) = p.document_mut(asm).map(|d| &mut d.data) else {
                panic!("no assembly")
            };
            (
                a.place(DocRef::local(fork), "Fork:1", place(20.0), true),
                a.place(DocRef::local(rod), "Rod:1", place(8.0), true),
                a.place(DocRef::local(fork), "Fork:2", place(-5.0), true),
            )
        };
        let _ = (top, mid, low);
        let v0 = volume(match &p.document(fork).unwrap().data {
            DocumentData::Part(x) => x,
            _ => panic!(),
        });
        let at = Point3::new(30.0, 20.0, 28.0);
        let c = cuts(&p, &Linked::new(), asm, at, -Vector3::z(), 33.0, 10.0, &[]).unwrap();
        // Fork:1 and the rod (Fork:2 is the same part at the same x, y: its
        // hole is Fork:1's).
        assert_eq!(c.len(), 2, "{c:?}");
        assert!(c.iter().all(|c| c.depth == Depth::ThroughAll), "{c:?}");
        let m = Making {
            pin: 999,
            at,
            dir: -Vector3::z(),
            length: 33.0,
            d: 10.0,
            fit: "H11".into(),
            skip: Vec::new(),
        };
        let (_, wall) = make(&mut p, &Linked::new(), asm, &m).unwrap();
        assert!(matches!(wall, Some(GeomRef::Face { ref name, .. }) if name.ends_with(":Bore:1")));
        let part = |d| match &p.document(d).unwrap().data {
            DocumentData::Part(x) => x.clone(),
            _ => panic!(),
        };
        let hole = std::f64::consts::PI * 25.0 * 8.0;
        assert!((v0 - volume(&part(fork)) - hole).abs() < 0.01 * hole);
        assert!(part(fork).feature_health.is_empty());
        let mut q = p.clone();
        remove(&mut q, &Linked::new(), asm, 999).unwrap();
        assert!(
            (volume(match &q.document(fork).unwrap().data {
                DocumentData::Part(x) => x,
                _ => panic!(),
            }) - v0)
                .abs()
                < 1e-6 * v0
        );
        let Some(DocumentData::Assembly(a)) = q.document(asm).map(|d| &d.data) else {
            panic!()
        };
        assert!(a.pin_holes.is_empty());
    }

    /// A radial pin through a hub's wall into its shaft: the hub gets a flat
    /// blind hole just past its wall (its far wall untouched), the shaft a
    /// drilled blind hole on a work plane (its entry is round); an inclined
    /// pin goes on work planes everywhere.
    #[test]
    fn a_radial_pin_stops_in_the_shaft() {
        use crate::design::shaft::{self, Section, ShaftDesign};
        let mut p = Project::new("Pins");
        let mut sh = shaft::part(&ShaftDesign {
            sections: vec![Section::cylinder(30.0, 60.0)],
            ..ShaftDesign::default()
        })
        .unwrap();
        sh.regenerate().unwrap();
        let mut hub = shaft::part(&ShaftDesign {
            sections: vec![Section::cylinder(50.0, 30.0)],
            ..ShaftDesign::default()
        })
        .unwrap();
        // A Ø30 bore through the hub.
        let mut def = crate::part::hole::HoleFeature::new(hole_spec(30.0, Depth::ThroughAll));
        hub.regenerate().unwrap();
        let top = hub
            .body
            .faces()
            .find_map(|(id, _)| {
                let n = face_name(&hub, id)?;
                let g = crate::assembly::relation::resolve_in(
                    &hub,
                    &GeomRef::Face {
                        occurrence: 1,
                        sub: vec![],
                        name: n.clone(),
                        hint: [0.0; 3],
                    },
                )
                .ok()?;
                matches!(g, crate::assembly::relation::Geom::Plane { p, .. } if p.z > 29.0)
                    .then_some(n)
            })
            .unwrap();
        let (i, ids) = hub
            .create_hole_sketch(&top, &[Point3::new(0.0, 0.0, 30.0)])
            .unwrap();
        def.sketch = hub.sketches[i].id.clone();
        def.centers = ids
            .into_iter()
            .map(crate::part::hole::HoleCenter::Point)
            .collect();
        hub.add_hole(def).unwrap();
        let s = p.add_document("Shaft", DocumentData::Part(sh));
        let h = p.add_document("Hub", DocumentData::Part(hub));
        let asm = p.add_document("Asm", DocumentData::Assembly(AssemblyDocument::default()));
        {
            let Some(DocumentData::Assembly(a)) = p.document_mut(asm).map(|d| &mut d.data) else {
                panic!()
            };
            a.place(DocRef::local(s), "Shaft", Transform3::identity(), true);
            a.place(
                DocRef::local(h),
                "Hub",
                Transform3::translation(0.0, 0.0, 15.0),
                true,
            );
        }
        // From the hub's outside (x = 25) towards the axis, 10 + 8 deep.
        let at = Point3::new(25.0, 0.0, 30.0);
        let c = cuts(&p, &Linked::new(), asm, at, -Vector3::x(), 18.0, 6.0, &[]).unwrap();
        assert_eq!(c.len(), 2, "{c:?}");
        let by = |doc| c.iter().find(|c| c.component.document == doc).unwrap();
        match by(h).depth {
            Depth::Blind { depth, point } => {
                assert!(!point && depth > 10.0 && depth < 25.0, "{depth}")
            }
            d => panic!("{d:?}"),
        }
        match by(s).depth {
            Depth::Blind { depth, point } => {
                assert!(point && (depth - 8.0).abs() < 1e-3, "{depth}")
            }
            d => panic!("{d:?}"),
        }
        let m = Making {
            pin: 77,
            at,
            dir: -Vector3::x(),
            length: 18.0,
            d: 6.0,
            fit: "H7".into(),
            skip: Vec::new(),
        };
        make(&mut p, &Linked::new(), asm, &m).unwrap();
        let Some(DocumentData::Assembly(a)) = p.document(asm).map(|d| &d.data) else {
            panic!()
        };
        let rec = of(a, 77).unwrap();
        assert_eq!(rec.holes.len(), 2);
        // The shaft's entry is round: a work plane.
        assert!(
            rec.holes
                .iter()
                .find(|x| x.component.document == s)
                .unwrap()
                .plane
                .is_some()
        );
        for doc in [s, h] {
            let DocumentData::Part(x) = &p.document(doc).unwrap().data else {
                panic!()
            };
            assert!(x.feature_health.is_empty(), "{:?}", x.feature_health);
        }
    }
}
