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
    }
}
