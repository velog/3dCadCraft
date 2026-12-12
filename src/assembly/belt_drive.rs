//! Placing a belt or chain drive in an assembly (spec 6.2-design-calculators
//! §3.8, §4a), GUI-free: each pulley or sprocket is seated on a coordinate
//! system of the assembly at its centre in the drive's plane (an axis Mate,
//! its turn free, and its XY plane on the plane), the belt is grounded in the
//! drive's plane, and a Rotation motion link from the driver's axis Mate to
//! each other pulley's turns it by the drive's ratio (the same way round for
//! a belt or chain, the other way for a back-side idler). Everything is
//! created where the parts already stand, so the first solve moves nothing.

use super::GeomRef;
use super::elements::{self, seat, ucs_seat};
use super::motion::{LinkKind, MotionLink};
use crate::design::belt_model::Drive;
use crate::document::{AssemblyDocument, DocRef, DocumentData, DocumentId, Project};
use crate::kernel::{Transform3, Vector3};
use crate::part::PartDocument;

/// What [`place`] made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Placed {
    /// The pulleys' occurrences, in the drive's order.
    pub pulleys: Vec<u32>,
    /// Their axis Mates.
    pub mates: Vec<u32>,
    /// The belt's occurrence.
    pub belt: Option<u32>,
    /// The motion links (driver → each other pulley).
    pub links: Vec<u32>,
}

fn asm_mut(p: &mut Project, id: DocumentId) -> Result<&mut AssemblyDocument, String> {
    match p.document_mut(id).map(|d| &mut d.data) {
        Some(DocumentData::Assembly(a)) => Ok(a),
        _ => Err("no assembly is open".into()),
    }
}

/// A Rotation link turning `driven`'s axis Mate `ratio` times `driver`'s
/// (the sign flipped when their axes point opposite ways), offset so they
/// keep their present turns. Returns its id.
pub fn rotation_link(
    project: &Project,
    asm: &mut AssemblyDocument,
    driver: u32,
    driven: u32,
    ratio: f64,
) -> Result<u32, String> {
    let c1 = asm.constraint(driver).ok_or("the driver's Mate is gone")?;
    let c2 = asm
        .constraint(driven)
        .ok_or("the driven pulley's Mate is gone")?;
    let d1 = elements::world(project, asm, &c1.a)?.direction();
    let d2 = elements::world(project, asm, &c2.a)?.direction();
    let ratio = if d1.dot(&d2) >= 0.0 { ratio } else { -ratio };
    let v1 = elements::value(project, asm, c1).ok_or("the driver's turn cannot be read")?;
    let v2 = elements::value(project, asm, c2).ok_or("the pulley's turn cannot be read")?;
    let id = asm.motion.next_id();
    asm.motion.links.push(MotionLink {
        id,
        driver,
        driven,
        kind: LinkKind::Rotation,
        ratio,
        offset: v2 - ratio * v1,
        cam: None,
        suppressed: false,
        last: None,
        spec: None,
    });
    Ok(id)
}

/// Places `drive` in assembly `asm_id` of `project` with the drive's plane
/// at `frame` (its XY plane, centres in its coordinates): `parts[i]` is
/// member i's part (`None`: Virtual, only a place), `belt` the belt's part,
/// `names` the base names (pulley, belt). Every pulley is seated on a
/// coordinate system of the assembly made where it stands. On an error the
/// project may be half changed: call it on a copy (rule 5).
pub fn place(
    project: &mut Project,
    asm_id: DocumentId,
    frame: &Transform3,
    drive: &Drive,
    parts: Vec<Option<PartDocument>>,
    belt: Option<PartDocument>,
    names: (&str, &str),
) -> Result<Placed, String> {
    place_on(project, asm_id, frame, drive, parts, belt, names, &[])
}

/// A pulley's picked seat: its shaft's axis (a cylindrical face, an axis or
/// a circular edge) and the drive's plane; `None` takes a coordinate system
/// of the assembly made where the pulley stands.
pub type Seat = (Option<GeomRef>, Option<GeomRef>);

/// [`place`] with the picks: pulley `i` is seated on `seats[i]` where it has
/// one (its axis Mate on the picked shaft, its XY plane held to the picked
/// plane at the offset where it stands), so it follows the shaft when that
/// moves (audit 2026-12-11: pulleys on coordinate systems stayed behind).
#[allow(clippy::too_many_arguments)]
pub fn place_on(
    project: &mut Project,
    asm_id: DocumentId,
    frame: &Transform3,
    drive: &Drive,
    parts: Vec<Option<PartDocument>>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
) -> Result<Placed, String> {
    if parts.len() != drive.members.len() {
        return Err("one part per pulley".into());
    }
    let mut out = Placed {
        pulleys: Vec::new(),
        mates: Vec::new(),
        belt: None,
        links: Vec::new(),
    };
    let mut mate_of = vec![None; parts.len()];
    for (i, part) in parts.into_iter().enumerate() {
        let Some(part) = part else { continue };
        let c = drive.members[i].center;
        let at = frame * Transform3::new(Vector3::new(c[0], c[1], 0.0), Vector3::zeros());
        let base = if drive.members[i].flat {
            "Idler"
        } else {
            names.0
        };
        let name = project.free_name(base);
        let doc = project.add_document(name.clone(), DocumentData::Part(part));
        // The bore is nominal; its fit is a note in the Properties.
        crate::design::fit_note::write(project, doc, drive.members[i].bore);
        let occ = asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, at, false);
        let (pa, ps) = seats.get(i).cloned().unwrap_or((None, None));
        let (ax, st) = match (pa, ps) {
            (Some(a), Some(s)) => (a, s),
            (a, s) => {
                let (ua, us) = ucs_seat(project, asm_id, &at)?;
                (a.unwrap_or(ua), s.unwrap_or(us))
            }
        };
        let q = project.clone();
        let s = seat(&q, asm_mut(project, asm_id)?, occ, ax, st)?;
        out.pulleys.push(occ);
        out.mates.push(s.axis);
        mate_of[i] = Some(s.axis);
    }
    if let Some(part) = belt {
        let name = project.free_name(names.1);
        let doc = project.add_document(name.clone(), DocumentData::Part(part));
        out.belt = Some(asm_mut(project, asm_id)?.place(DocRef::local(doc), &name, *frame, true));
    }
    if let Some(m0) = mate_of[0] {
        for (i, m) in mate_of.iter().enumerate().skip(1) {
            let Some(m) = *m else { continue };
            let q = project.clone();
            let id = rotation_link(&q, asm_mut(project, asm_id)?, m0, m, drive.ratio(i))?;
            out.links.push(id);
        }
    }
    Ok(out)
}

/// A drive already in an assembly, found from one of its pulleys (Edit,
/// spec 6.2-design-calculators §4a).
#[derive(Clone, Debug, PartialEq)]
pub struct OldDrive {
    /// Its pulleys: (member index, occurrence, document).
    pub pulleys: Vec<(usize, u32, DocumentId)>,
    /// The belt's occurrence and document.
    pub belt: Option<(u32, DocumentId)>,
    /// The drive's plane (where the belt stands; else the first pulley's
    /// place less its centre).
    pub frame: Transform3,
    /// Each member's picked seat (by member index): the shaft and plane
    /// it was held to, `None` where it sat on a coordinate system.
    pub seats: Vec<Seat>,
}

fn element_of<'a>(
    project: &'a Project,
    asm: &AssemblyDocument,
    occ: u32,
) -> Option<(DocumentId, &'a crate::design::Element)> {
    let o = asm.find(occ)?;
    let doc = o.component.base().document;
    match &project.document(doc)?.data {
        DocumentData::Part(p) => Some((doc, p.element.as_ref()?)),
        _ => None,
    }
}

/// Whether `g` lies on a part made only to seat elements (the Assembly
/// Features tools part or a carrier).
fn on_seat_part(project: &Project, asm: &AssemblyDocument, g: &GeomRef) -> bool {
    let o = g.occurrence();
    asm.features.as_ref().map(|f| f.occurrence) == Some(o) || elements::is_carrier(project, asm, o)
}

/// The drive pulley `occ` belongs to: every pulley of the same generator
/// (`command`) whose axis Mate is the driver's or one it drives, the belt
/// (the part stored with index = the member count, else the grounded
/// occurrence named `belt_name…` nearest to the first pulley), its plane and
/// the pulleys' picked seats. `centre0` is the first member's centre in the
/// drive's plane (for a drive whose belt is gone).
pub fn old_drive(
    project: &Project,
    asm: &AssemblyDocument,
    occ: u32,
    command: &str,
    members: usize,
    belt_name: &str,
    centre0: [f64; 2],
) -> Option<OldDrive> {
    // The belt (no axis Mate) leads to the nearest pulley of its generator.
    let occ = if elements::axis_mate(asm, occ).is_some() {
        occ
    } else {
        let at = asm.find(occ)?.transform * crate::kernel::Point3::origin();
        asm.occurrences
            .iter()
            .filter(|o| {
                elements::axis_mate(asm, o.id).is_some()
                    && element_of(project, asm, o.id).is_some_and(|(_, e)| e.command == command)
            })
            .min_by(|a, b| {
                let d = |o: &&crate::document::Occurrence| {
                    (o.transform * crate::kernel::Point3::origin() - at).norm()
                };
                d(a).total_cmp(&d(b))
            })?
            .id
    };
    let m = elements::axis_mate(asm, occ)?;
    let driver = asm
        .motion
        .links
        .iter()
        .find(|l| l.driven == m)
        .map_or(m, |l| l.driver);
    let mut mates = vec![driver];
    mates.extend(
        asm.motion
            .links
            .iter()
            .filter(|l| l.driver == driver)
            .map(|l| l.driven),
    );
    let mut pulleys = Vec::new();
    let mut seats = vec![(None, None); members.max(1)];
    for o in &asm.occurrences {
        let Some(om) = elements::axis_mate(asm, o.id) else {
            continue;
        };
        if !mates.contains(&om) {
            continue;
        }
        let Some((doc, e)) = element_of(project, asm, o.id) else {
            continue;
        };
        if e.command != command {
            continue;
        }
        pulleys.push((e.index, o.id, doc));
        let axis = asm.constraint(om).map(|c| c.b.clone());
        let start = asm
            .constraints
            .iter()
            .find(|c| c.a == elements::origin(o.id, super::relation::OriginItem::XyPlane))
            .map(|c| c.b.clone());
        if let (Some(a), Some(s)) = (axis, start)
            && !on_seat_part(project, asm, &a)
            && !on_seat_part(project, asm, &s)
            && let Some(slot) = seats.get_mut(e.index)
        {
            *slot = (Some(a), Some(s));
        }
    }
    pulleys.sort_by_key(|p| p.0);
    let first = asm.find(pulleys.first()?.1)?.transform;
    let at0 = first * crate::kernel::Point3::origin();
    let belt = asm
        .occurrences
        .iter()
        .filter(|o| {
            element_of(project, asm, o.id)
                .is_some_and(|(_, e)| e.command == command && e.index == members)
        })
        .chain(asm.occurrences.iter().filter(|o| {
            o.grounded && o.name.starts_with(belt_name) && element_of(project, asm, o.id).is_none()
        }))
        .min_by(|a, b| {
            let d = |o: &&crate::document::Occurrence| {
                (o.transform * crate::kernel::Point3::origin() - at0).norm()
            };
            d(a).total_cmp(&d(b))
        })
        .map(|o| (o.id, o.component.base().document));
    let frame = match belt.and_then(|(o, _)| asm.find(o)) {
        Some(o) => o.transform,
        None => {
            first
                * Transform3::new(
                    Vector3::new(-centre0[0], -centre0[1], 0.0),
                    Vector3::zeros(),
                )
        }
    };
    Some(OldDrive {
        pulleys,
        belt,
        frame,
        seats,
    })
}

/// Edit of a drive: the old pulleys and belt (their occurrences,
/// relationships, motion links and documents) give way to `drive` placed in
/// the old drive's plane, each pulley on its seat of `seats` (the panel's:
/// the old drive's seats read back, or new picks). On an error the project
/// may be half changed: call it on a copy (rule 5).
#[allow(clippy::too_many_arguments)]
pub fn replace(
    project: &mut Project,
    asm_id: DocumentId,
    old: &OldDrive,
    drive: &Drive,
    parts: Vec<Option<PartDocument>>,
    belt: Option<PartDocument>,
    names: (&str, &str),
    seats: &[Seat],
) -> Result<Placed, String> {
    let gone: Vec<(u32, DocumentId)> = old
        .pulleys
        .iter()
        .map(|p| (p.1, p.2))
        .chain(old.belt)
        .collect();
    let seats_before = match project.document(asm_id).map(|d| &d.data) {
        Some(DocumentData::Assembly(a)) => {
            let occs: Vec<u32> = gone.iter().map(|g| g.0).collect();
            super::elements::seats_of(project, a, &occs)
        }
        _ => Vec::new(),
    };
    {
        let asm = asm_mut(project, asm_id)?;
        for (o, _) in &gone {
            asm.remove(*o);
        }
        let ids: Vec<u32> = asm.constraints.iter().map(|c| c.id).collect();
        asm.motion
            .links
            .retain(|l| ids.contains(&l.driver) && ids.contains(&l.driven));
    }
    for (_, doc) in &gone {
        // A document another assembly still places stays.
        let _ = project.remove_document(*doc);
    }
    let placed = place_on(
        project, asm_id, &old.frame, drive, parts, belt, names, seats,
    )?;
    // The old pulleys' coordinate systems go with them.
    super::elements::drop_unused_seats(project, asm_id, &seats_before)?;
    Ok(placed)
}

/// A drive whose pulleys stand elsewhere than where its belt was made (a
/// shaft moved): its belt's occurrence, its name, and either the belt's new
/// place (the pulleys moved together: the belt goes with them) or how much
/// longer (+) or shorter the belt would have to be for where they stand now
/// (`Err`: the belt cannot run round them any more).
#[derive(Clone, Debug, PartialEq)]
pub struct Drift {
    /// The belt's occurrence.
    pub belt: u32,
    /// Its name in the browser.
    pub name: String,
    /// The generator that made it.
    pub command: String,
    /// The pulleys moved as one: the belt's new place.
    pub place: Option<Transform3>,
    /// The length the belt would need less its own, mm.
    pub change: Result<f64, String>,
}

/// Every belt or chain of `asm` whose pulleys moved since it was made (spec
/// 6.2-design-calculators §4a): read from what the belt stores (its pulleys'
/// centres, radii and sides in its own plane, its length) against where its
/// pulleys stand now.
pub fn drifts(project: &Project, asm: &AssemblyDocument) -> Vec<Drift> {
    use crate::design::belt::{Path, Pulley};
    let mut out = Vec::new();
    for o in &asm.occurrences {
        let Some((_, e)) = element_of(project, asm, o.id) else {
            continue;
        };
        if !crate::design::explain_belts::is_drive(&e.command) {
            continue;
        }
        let Some(n) = e.extra.get("n").map(|n| *n as usize) else {
            continue;
        };
        if e.index != n || n < 2 {
            continue;
        }
        let get = |k: String| e.extra.get(&k).copied();
        let mut stored = Vec::with_capacity(n);
        for i in 0..n {
            let (Some(x), Some(y), Some(r)) = (
                get(format!("x{i}")),
                get(format!("y{i}")),
                get(format!("r{i}")),
            ) else {
                break;
            };
            stored.push(Pulley {
                center: [x, y],
                radius: r,
                back: get(format!("b{i}")).unwrap_or(0.0) > 0.5,
            });
        }
        if stored.len() != n {
            continue;
        }
        let Some(old) = old_drive(project, asm, o.id, &e.command, n, "", stored[0].center) else {
            continue;
        };
        if old.pulleys.len() != n || old.belt.map(|b| b.0) != Some(o.id) {
            continue;
        }
        let inv = o.transform.inverse();
        let now: Vec<crate::kernel::Point3> = old
            .pulleys
            .iter()
            .filter_map(|(_, occ, _)| {
                let t = asm.find(*occ)?.transform;
                Some(inv * (t * crate::kernel::Point3::origin()))
            })
            .collect();
        if now.len() != n {
            continue;
        }
        let size = stored.iter().map(|p| p.radius).fold(1.0, f64::max);
        let tol = 1e-6 * size.max(100.0);
        let still = now.iter().zip(&stored).all(|(c, p)| {
            (c.x - p.center[0]).abs() < tol && (c.y - p.center[1]).abs() < tol && c.z.abs() < tol
        });
        if still {
            continue;
        }
        // Moved as one in the plane (and along its normal)?
        let (a0, b0) = (stored[0].center, stored[1].center);
        let (a1, b1) = ([now[0].x, now[0].y], [now[1].x, now[1].y]);
        let turn = (b1[1] - a1[1]).atan2(b1[0] - a1[0]) - (b0[1] - a0[1]).atan2(b0[0] - a0[0]);
        let (sn, cs) = turn.sin_cos();
        let rot = |p: [f64; 2]| [cs * p[0] - sn * p[1], sn * p[0] + cs * p[1]];
        let ra = rot(a0);
        let t = [a1[0] - ra[0], a1[1] - ra[1]];
        let dz = now[0].z;
        let rigid = now.iter().zip(&stored).all(|(c, p)| {
            let q = rot(p.center);
            (q[0] + t[0] - c.x).abs() < tol
                && (q[1] + t[1] - c.y).abs() < tol
                && (c.z - dz).abs() < tol
        });
        let name = o.name.clone();
        if rigid {
            out.push(Drift {
                belt: o.id,
                name,
                command: e.command.clone(),
                place: Some(
                    o.transform
                        * Transform3::new(Vector3::new(t[0], t[1], dz), Vector3::z() * turn),
                ),
                change: Ok(0.0),
            });
            continue;
        }
        let length = match crate::design::belt::path(&stored) {
            Ok(p) => e.extra.get("length").copied().unwrap_or_else(|| p.length()),
            Err(_) => continue,
        };
        let path = Path {
            pulleys: stored.clone(),
            spans: Vec::new(),
            sweeps: Vec::new(),
        };
        let centres: Vec<[f64; 2]> = now.iter().map(|c| [c.x, c.y]).collect();
        let change = crate::design::belt_layout::length_at(&path, &centres).map(|l| l - length);
        out.push(Drift {
            belt: o.id,
            name,
            command: e.command.clone(),
            place: None,
            change,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::design::belt::v_section;
    use crate::design::belt_model::{DriveKind, Member};
    use crate::kernel::Point3;

    fn member(x: f64, y: f64, size: f64) -> Member {
        Member {
            center: [x, y],
            size,
            flat: false,
            back: false,
            bore: 12.0,
        }
    }

    /// A V-belt drive without picks: two pulleys and a back-side idler on
    /// the assembly's XY plane; the first solve moves nothing, each pulley
    /// stands at its centre, the links carry the datum diameters' ratio
    /// (the idler's the other way round).
    #[test]
    fn a_v_belt_drive_is_seated_and_linked() {
        let s = v_section("SPZ").unwrap();
        let mut idler = member(150.0, 75.0, 50.0);
        idler.flat = true;
        idler.back = true;
        let drive = Drive {
            kind: DriveKind::VBelt {
                section: s,
                belts: 1,
            },
            members: vec![member(0.0, 0.0, 80.0), member(300.0, 0.0, 160.0), idler],
        };
        drive.path().unwrap();
        let mut parts = Vec::new();
        for i in 0..3 {
            let mut p = drive.member_part(i).unwrap();
            p.regenerate().unwrap();
            parts.push(Some(p));
        }
        let mut belt = drive.belt_part().unwrap();
        belt.regenerate().unwrap();
        let mut p = Project::new("Test");
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        let placed = place(
            &mut p,
            a,
            &Transform3::identity(),
            &drive,
            parts,
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
        )
        .unwrap();
        assert_eq!(placed.pulleys.len(), 3);
        assert_eq!(placed.links.len(), 2);
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        let r = asm.motion.links.iter().map(|l| l.ratio).collect::<Vec<_>>();
        assert!((r[0] - 0.5).abs() < 1e-12, "{r:?}");
        assert!((r[1] + 40.0 / drive.pitch_radius(2)).abs() < 1e-9, "{r:?}");
        let s = elements::solve(&p, &asm);
        assert!(s.converged, "residual {}", s.residual);
        let mut asm2 = asm.clone();
        crate::assembly::flexible::apply(&s, &mut asm2);
        for (k, occ) in placed.pulleys.iter().enumerate() {
            let c = asm2.find(*occ).unwrap().transform * Point3::origin();
            let want = drive.members[k].center;
            assert!(
                (c.x - want[0]).abs() < 1e-6 && (c.y - want[1]).abs() < 1e-6 && c.z.abs() < 1e-6,
                "{k}: {c:?}"
            );
        }
        // Turning the driver turns each pulley by r0 / ri the same way, the
        // back-side idler the other way (the belt does not slip).
        check_turns(&p, a, &placed, &drive);
    }

    /// Turns the drive's driver 0.3 rad through the links (as a drag does)
    /// and checks every pulley's turn about its own axis.
    fn check_turns(p: &Project, a: DocumentId, placed: &Placed, drive: &Drive) {
        let t = elements::tests::turns_after(p, a, placed.mates[0], &placed.pulleys);
        assert!((t[0].abs() - 0.3).abs() < 1e-6, "{t:?}");
        let r0 = drive.pitch_radius(0);
        for (i, ti) in t.iter().enumerate().skip(1) {
            let sense = if drive.members[i].back { -1.0 } else { 1.0 };
            let want = sense * t[0] * r0 / drive.pitch_radius(i);
            assert!(
                (ti - want).abs() < 1e-6,
                "pulley {i}: {ti} vs {want} ({t:?})"
            );
        }
    }

    /// Pulleys seated on picked shafts (the walls of a plate's holes and its
    /// top face): the links still drive them by the ratio.
    #[test]
    fn a_drive_on_picked_shafts_turns_by_the_ratio() {
        let s = v_section("SPZ").unwrap();
        let drive = Drive {
            kind: DriveKind::VBelt {
                section: s,
                belts: 1,
            },
            members: vec![member(0.0, 0.0, 80.0), member(150.0, 0.0, 160.0)],
        };
        let mut parts = Vec::new();
        for i in 0..2 {
            let mut q = drive.member_part(i).unwrap();
            q.regenerate().unwrap();
            parts.push(Some(q));
        }
        let mut belt = drive.belt_part().unwrap();
        belt.regenerate().unwrap();
        let mut p = Project::new("Test");
        let plate = elements::tests::holed_plate(150.0);
        let names: Vec<String> = plate
            .body
            .faces()
            .filter_map(|(_, f)| f.name.clone())
            .collect();
        let pd = p.add_document("Plate", DocumentData::Part(plate));
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        let po = asm_mut(&mut p, a).unwrap().place(
            DocRef::local(pd),
            "Plate",
            Transform3::identity(),
            true,
        );
        let face = |name: &str, hint: [f64; 3]| GeomRef::Face {
            occurrence: po,
            sub: Vec::new(),
            name: name.to_owned(),
            hint,
        };
        let asm0 = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        let find = |want: &dyn Fn(&crate::assembly::relation::Geom) -> bool, hint: [f64; 3]| {
            names
                .iter()
                .find(|n| elements::world(&p, &asm0, &face(n, hint)).is_ok_and(|g| want(&g)))
                .cloned()
                .unwrap_or_else(|| panic!("no face near {hint:?}"))
        };
        use crate::assembly::relation::Geom;
        let top = find(
            &|g| matches!(g, Geom::Plane { n, p } if n.z > 0.99 && p.z.abs() < 1e-6),
            [-40.0, 0.0, 0.0],
        );
        let wall = |x: f64| {
            let n = find(
                &|g| matches!(g, Geom::Cylinder { p, .. } if (p.x - x).abs() < 1e-6 && p.y.abs() < 1e-6),
                [x + 10.0, 0.0, -5.0],
            );
            face(&n, [x + 10.0, 0.0, -5.0])
        };
        let seats = vec![
            (Some(wall(0.0)), Some(face(&top, [-40.0, 0.0, 0.0]))),
            (Some(wall(150.0)), Some(face(&top, [-40.0, 0.0, 0.0]))),
        ];
        let placed = place_on(
            &mut p,
            a,
            &Transform3::identity(),
            &drive,
            parts,
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
            &seats,
        )
        .unwrap();
        assert_eq!(placed.links.len(), 1);
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        let s = elements::solve(&p, &asm);
        assert!(s.converged && s.sick.is_empty(), "{:?}", s.sick);
        check_turns(&p, a, &placed, &drive);
    }

    /// Edit: a drive found from its second pulley is rebuilt with other
    /// sizes in its own plane (moved off the origin), the old parts and
    /// links gone, the new ones linked and solved without moving.
    #[test]
    fn a_drive_is_found_and_replaced() {
        let s = v_section("SPZ").unwrap();
        let drive = |d2: f64| Drive {
            kind: DriveKind::VBelt {
                section: s,
                belts: 1,
            },
            members: vec![member(0.0, 0.0, 80.0), member(300.0, 0.0, d2)],
        };
        let parts = |dr: &Drive| -> (Vec<Option<PartDocument>>, PartDocument) {
            let mut v = Vec::new();
            for i in 0..dr.members.len() {
                let mut p = dr.member_part(i).unwrap();
                p.element = Some(crate::design::Element {
                    command: "design.v_belts".into(),
                    index: i,
                    ..Default::default()
                });
                p.regenerate().unwrap();
                v.push(Some(p));
            }
            let mut b = dr.belt_part().unwrap();
            b.regenerate().unwrap();
            (v, b)
        };
        let mut p = Project::new("Test");
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        let frame = Transform3::new(Vector3::new(10.0, 20.0, 30.0), Vector3::new(0.0, 0.0, 0.3));
        let d1 = drive(160.0);
        let (v, b) = parts(&d1);
        let names = ("V-Belt Pulley", "V-Belt");
        let placed = place(&mut p, a, &frame, &d1, v, Some(b), names).unwrap();
        let docs_before = p.documents().len();
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        let old = old_drive(
            &p,
            &asm,
            placed.pulleys[1],
            "design.v_belts",
            2,
            "V-Belt",
            [0.0, 0.0],
        )
        .unwrap();
        assert_eq!(old.pulleys.len(), 2);
        assert_eq!(old.belt.map(|b| b.0), placed.belt);
        assert!((old.frame.translation.vector - frame.translation.vector).norm() < 1e-9);
        let occs_before = asm.occurrences.len();
        let d2 = drive(240.0);
        let (v, b) = parts(&d2);
        let again = replace(&mut p, a, &old, &d2, v, Some(b), names, &old.seats).unwrap();
        assert_eq!(p.documents().len(), docs_before);
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        assert_eq!(asm.motion.links.len(), 1);
        assert!(
            (asm.motion.links[0].ratio - 80.0 / 240.0).abs() < 0.05,
            "{:?}",
            asm.motion.links[0].ratio
        );
        // Ids are reused (max + 1): the old ones gone means as many as before.
        assert_eq!(asm.occurrences.len(), occs_before);
        let s = elements::solve(&p, &asm);
        assert!(s.converged, "residual {}", s.residual);
        let mut asm2 = asm.clone();
        crate::assembly::flexible::apply(&s, &mut asm2);
        let c = asm2.find(again.pulleys[1]).unwrap().transform * Point3::origin();
        let want = frame * Point3::new(300.0, 0.0, 0.0);
        assert!((c - want).norm() < 1e-6, "{c:?} vs {want:?}");
        // Rebuilt on new seats, the old coordinate systems go.
        let ucs_count = |p: &Project| {
            let Some(DocumentData::Assembly(a)) = p.document(a).map(|d| &d.data) else {
                panic!("no assembly");
            };
            let tools = a.features.as_ref().map(|f| f.occurrence).unwrap();
            let doc = a.find(tools).unwrap().component.document;
            match p.document(doc).map(|d| &d.data) {
                Some(DocumentData::Part(q)) => q
                    .features
                    .iter()
                    .filter(|f| matches!(f, crate::part::Feature::Work(_)))
                    .count(),
                _ => panic!("no tools part"),
            }
        };
        let before = ucs_count(&p);
        let old = old_drive(
            &p,
            &asm,
            again.pulleys[1],
            "design.v_belts",
            2,
            "V-Belt",
            [0.0, 0.0],
        )
        .unwrap();
        let (v, b) = parts(&d2);
        replace(&mut p, a, &old, &d2, v, Some(b), names, &[]).unwrap();
        assert_eq!(ucs_count(&p), before);
    }

    /// A drive laid out by the pulley list (`design::belt_layout`): its
    /// members' parts and its belt, each stamped as the generator does
    /// (the belt with the centres it was made for).
    fn laid_out(
        rows: &[crate::design::belt_layout::Row],
    ) -> (Drive, Vec<Option<PartDocument>>, PartDocument) {
        use crate::design::belt_layout as layout;
        let kind = DriveKind::VBelt {
            section: v_section("SPZ").unwrap(),
            belts: 1,
        };
        let mut drive = layout::drive(kind, rows);
        if let Some(i) = layout::mover(rows) {
            let l = drive.path().unwrap().length();
            layout::meet_length(&mut drive, rows, i, l + 3.0).unwrap();
        }
        let path = drive.path().unwrap();
        let n = drive.members.len();
        let mut parts = Vec::new();
        for i in 0..n {
            let mut q = drive.member_part(i).unwrap();
            q.element = Some(crate::design::Element {
                command: "design.v_belts".into(),
                index: i,
                ..Default::default()
            });
            q.regenerate().unwrap();
            parts.push(Some(q));
        }
        let mut belt = drive.belt_part().unwrap();
        let mut extra = std::collections::BTreeMap::new();
        extra.insert("n".to_owned(), n as f64);
        extra.insert("length".to_owned(), path.length());
        // In the members' order (the path may run the list the other way).
        for (i, p) in drive.pulleys().iter().enumerate() {
            extra.insert(format!("x{i}"), p.center[0]);
            extra.insert(format!("y{i}"), p.center[1]);
            extra.insert(format!("r{i}"), p.radius);
            extra.insert(format!("b{i}"), f64::from(u8::from(p.back)));
        }
        belt.element = Some(crate::design::Element {
            command: "design.v_belts".into(),
            index: n,
            extra,
            ..Default::default()
        });
        belt.regenerate().unwrap();
        (drive, parts, belt)
    }

    /// Four members from the list (three pulleys and a tensioner on an arm
    /// on the belt's back) are seated and linked; turning the driver turns
    /// each by its ratio, the back idler the other way; flipped inside the
    /// loop, the idler turns the driver's way.
    #[test]
    fn n_pulleys_a_flipped_wrap_and_a_tensioner_turn() {
        use crate::design::belt_layout as layout;
        let kind = DriveKind::VBelt {
            section: v_section("SPZ").unwrap(),
            belts: 1,
        };
        for flipped in [false, true] {
            let mut rows = layout::default_rows(300.0);
            rows[1].place = layout::Place::Coordinates;
            let (j, r) = layout::new_pulley(kind, &rows);
            rows.insert(j, r);
            let (k, mut t) = layout::new_idler(kind, &rows);
            t.place = layout::Place::Rotation;
            rows.insert(k, t);
            if flipped {
                layout::flip(kind, &mut rows, k);
            }
            let (drive, parts, belt) = laid_out(&rows);
            assert_eq!(drive.members.len(), 4);
            assert_eq!(drive.members[k].back, !flipped);
            let mut p = Project::new("Test");
            let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
            let placed = place(
                &mut p,
                a,
                &Transform3::identity(),
                &drive,
                parts,
                Some(belt),
                ("V-Belt Pulley", "V-Belt"),
            )
            .unwrap();
            assert_eq!(placed.links.len(), 3);
            let asm = match p.document(a).map(|d| &d.data) {
                Some(DocumentData::Assembly(a)) => a.clone(),
                _ => panic!("no assembly"),
            };
            let s = elements::solve(&p, &asm);
            assert!(s.converged, "residual {}", s.residual);
            check_turns(&p, a, &placed, &drive);
            // A placed drive has not drifted.
            assert!(drifts(&p, &asm).is_empty(), "flipped {flipped}");
        }
    }

    /// Pulleys moved together take the belt with them; a pulley moved on
    /// its own leaves the belt where it was and says how much longer it
    /// would have to be.
    #[test]
    fn a_moved_shaft_is_followed_or_said() {
        use crate::design::belt_layout as layout;
        let rows = layout::default_rows(300.0);
        let (drive, parts, belt) = laid_out(&rows);
        let mut p = Project::new("Test");
        let a = p.add_document("Drive", DocumentData::Assembly(AssemblyDocument::default()));
        let placed = place(
            &mut p,
            a,
            &Transform3::identity(),
            &drive,
            parts,
            Some(belt),
            ("V-Belt Pulley", "V-Belt"),
        )
        .unwrap();
        let b = placed.belt.unwrap();
        let asm = match p.document(a).map(|d| &d.data) {
            Some(DocumentData::Assembly(a)) => a.clone(),
            _ => panic!("no assembly"),
        };
        assert!(drifts(&p, &asm).is_empty());
        // Both pulleys 25 mm along Y, turned 0.2 rad about pulley 1.
        let mv = Transform3::new(Vector3::new(0.0, 25.0, 0.0), Vector3::z() * 0.2);
        let mut together = asm.clone();
        for o in &placed.pulleys {
            let t = together.find(*o).unwrap().transform;
            together.find_mut(*o).unwrap().transform = mv * t;
        }
        let d = drifts(&p, &together);
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].belt, b);
        let place = d[0].place.unwrap();
        assert!((place.translation.vector - Vector3::new(0.0, 25.0, 0.0)).norm() < 1e-6);
        assert!((place.rotation.angle() - 0.2).abs() < 1e-9);
        // Pulley 2 alone 40 mm further out: the belt stays.
        let mut apart = asm.clone();
        let o = placed.pulleys[1];
        let t = apart.find(o).unwrap().transform;
        apart.find_mut(o).unwrap().transform =
            Transform3::new(Vector3::new(40.0, 0.0, 0.0), Vector3::zeros()) * t;
        let d = drifts(&p, &apart);
        assert_eq!(d.len(), 1);
        assert!(d[0].place.is_none());
        let change = d[0].change.clone().unwrap();
        assert!((change - 80.0).abs() < 1.0, "{change}");
    }
}
